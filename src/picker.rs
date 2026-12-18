use crate::{
    klipy,
    reactions::{Catalog, Reaction, history},
    settings::{Settings, identity},
};
use rune::{
    App, AppHandle, AppSpec, Color, Cx, El, Image, ImageCache, Key, KeyEvent, SurfaceFit, TextEdit,
    Tx, Waker, col, el, row, spacer, text, text_input,
    tok::{self, type_},
};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod mac;
mod preferences;
#[cfg(target_os = "macos")]
mod setup;
mod tray;

const PAGE: usize = 5;
#[derive(Clone, Copy, PartialEq)]
enum Binding {
    Open,
    Forget,
}

enum Screen {
    #[cfg(target_os = "macos")]
    Setup(setup::Step),
    Search,
    Settings,
    Keyboard,
    EmojiDefaults,
    ConfirmReset,
    Shortcuts {
        removed: Option<(String, String)>,
    },
    Klipy,
    ConfirmKeyRemoval,
    Exclusions {
        removed: Option<String>,
    },
    Add {
        filter: TextEdit,
        apps: Vec<String>,
    },
}

enum GifUpdate {
    Titles(Result<Vec<Reaction>, &'static str>),
    Preview(usize, Option<Vec<u8>>),
}

enum Preview {
    Placeholder,
    Decoding(Image),
    Ready(Image),
}

struct Picker {
    #[cfg(target_os = "macos")]
    guide: setup::Guide,
    screen: Screen,
    placement: Option<rune::WindowPlacement>,
    tray: Option<rune::Tray>,
    shortcut: Option<rune::ShortcutId>,
    login: rune::LoginItemStatus,
    recording: Option<Binding>,
    field: TextEdit,
    expansion: TextEdit,
    catalog: Catalog,
    settings: Settings,
    handle: AppHandle<Self>,
    query: TextEdit,
    rows: Vec<Reaction>,
    gif_start: usize,
    gif_due: Option<Instant>,
    previews: Vec<Preview>,
    selected: usize,
    message: &'static str,
    pending: Option<Receiver<GifUpdate>>,
    #[cfg(target_os = "macos")]
    copying: Option<Receiver<(String, Option<Vec<u8>>)>>,
    wake: Waker,
    cache: Option<ImageCache>,
}

impl Picker {
    fn settings_result(&self) -> bool {
        matches!(
            self.term().to_ascii_lowercase().as_str(),
            "settings" | "⚙" | "⚙️"
        )
    }

    fn term(&self) -> &str {
        self.query
            .text
            .strip_prefix(&self.settings.trigger)
            .unwrap_or(&self.query.text)
    }
    fn gifs(&self) -> Option<&str> {
        self.term().strip_prefix("gif ").map(str::trim)
    }
    fn gif_action(&self) -> Option<usize> {
        #[cfg(target_os = "macos")]
        if self.guide.practice {
            return None;
        }
        if self.gifs().is_some()
            || self.term().trim().is_empty()
            || self.settings_result()
            || !self.previews.is_empty()
            || (!self.rows.is_empty() && (self.gif_due.is_some() || self.pending.is_some()))
        {
            return None;
        }
        Some(self.settings.gif_position.index(self.rows.len()))
    }
    fn result_index(&self, index: usize) -> Option<usize> {
        match self.gif_action() {
            Some(pos) if index == pos => None,
            Some(pos) if index > pos => Some(index - 1),
            _ => Some(index),
        }
    }
    fn count(&self) -> usize {
        self.rows.len() + usize::from(self.gif_action().is_some())
    }
    fn query_changed(&mut self, tx: &mut Tx) {
        self.refresh();
        if self.settings.mixed_gifs
            && self.gif_action().is_some()
            && self.term().chars().any(char::is_alphanumeric)
        {
            let delay = Duration::from_millis(200);
            self.gif_due = Some(Instant::now() + delay);
            tx.wake_after(delay);
        }
    }
    fn refresh(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.copying = None;
        }
        self.pending = None;
        self.gif_due = None;
        self.selected = 0;
        self.previews.clear();
        self.rows.clear();
        if self.gifs().is_some() {
            self.message = "Search KLIPY";
            return;
        }
        self.rows = self.catalog.search(self.term(), usize::MAX);
        if self.settings_result() {
            self.rows.retain(|r| r.name != "gear");
            self.rows.insert(
                0,
                Reaction {
                    name: "gear".into(),
                    value: "⚙️".into(),
                },
            );
            self.rows.insert(
                0,
                Reaction {
                    name: "Settings".into(),
                    value: "⚙︎".into(),
                },
            );
        }
        self.message = if self.count() == 0 { "No matches" } else { "" };
    }
    fn start_gifs(&mut self, tx: &mut Tx) {
        tx.instant();
        let prefix = &self.query.text[..self.query.text.len() - self.term().len()];
        self.query = TextEdit::new(&format!("{prefix}gif {}", self.term()));
        self.refresh();
        tx.focus("query", false);
        self.search_gifs();
    }
    fn submit(&mut self, tx: &mut Tx, _link_only: bool) {
        if self.selected == 0 && self.settings_result() {
            self.preferences(tx);
            return;
        }
        let Some(index) = self.result_index(self.selected) else {
            return self.start_gifs(tx);
        };
        if self.gifs().is_some() && matches!(self.message, klipy::MISSING | klipy::REJECTED) {
            self.preferences(tx);
            self.screen = Screen::Klipy;
            tx.focus("field", false);
            return;
        }
        #[cfg(target_os = "macos")]
        if (self.gif_start..self.gif_start + self.previews.len()).contains(&index)
            && let Some(item) = self.rows.get(index)
        {
            if !_link_only {
                if self.copying.is_some() {
                    return;
                }
                let url = item.value.clone();
                let (sender, receiver) = mpsc::channel();
                self.copying = Some(receiver);
                self.message = "Copying GIF…";
                let wake = self.wake.clone();
                std::thread::spawn(move || {
                    let data = klipy::download_gif(&url);
                    if sender.send((url, data)).is_ok() {
                        wake()
                    }
                });
                return;
            }
            self.copying = None;
        }
        if let Some(item) = self.rows.get(index) {
            let copied = item.value.clone();
            let value = item.value.clone();
            self.gif_due = None;
            self.pending = None;
            tx.copy_then(value, move |s: &mut Self, result, _tx| {
                if result.is_ok() {
                    #[cfg(target_os = "macos")]
                    if matches!(s.screen, Screen::Search) && s.guide.practice {
                        s.guide.copied = copied;
                        s.step(setup::Step::Paste, _tx);
                        return;
                    }
                    s.handle.hide();
                    history::record(&copied);
                } else {
                    s.message = "Couldn’t copy selection"
                }
            });
        } else {
            self.search_gifs();
        }
    }
    fn search_gifs(&mut self) {
        let query = self.gifs().unwrap_or_else(|| self.term()).trim().to_owned();
        if self.pending.is_none() && !query.is_empty() {
            let (sender, receiver) = mpsc::channel();
            self.pending = Some(receiver);
            if self.gifs().is_some() {
                self.message = "Searching KLIPY…";
            }
            let wake = self.wake.clone();
            std::thread::spawn(move || {
                let (titles, previews) = match klipy::search(&query) {
                    Ok(results) => {
                        let (titles, urls): (Vec<_>, Vec<_>) = results.into_iter().unzip();
                        (Ok(titles), urls)
                    }
                    Err(message) => (Err(message), vec![]),
                };
                if sender.send(GifUpdate::Titles(titles)).is_err() {
                    return;
                }
                if previews.is_empty() {
                    drop(sender);
                    wake();
                    return;
                }
                wake();
                for (i, url) in previews.into_iter().enumerate() {
                    let sender = sender.clone();
                    let wake = wake.clone();
                    std::thread::spawn(move || {
                        let bytes = url.and_then(|u| klipy::preview(u.as_str()));
                        if sender.send(GifUpdate::Preview(i, bytes)).is_ok() {
                            wake();
                        }
                    });
                }
            });
        }
    }
    fn poll(&mut self, _: f64, tx: &mut Tx) -> bool {
        if let Some(due) = self.gif_due {
            let remaining = due.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.gif_due = None;
                self.search_gifs();
            } else {
                tx.wake_after(remaining);
            }
        }
        #[cfg(target_os = "macos")]
        if let Some((url, data)) = self.copying.as_ref().and_then(|r| r.try_recv().ok()) {
            self.copying = None;
            if mac::copy_gif(&url, data.as_deref().unwrap_or_default()) {
                self.handle.hide();
            } else {
                self.message = "Couldn’t copy selection";
            }
            return true;
        }
        let mut changed = false;
        while let Some(receiver) = &self.pending {
            let update = match receiver.try_recv() {
                Ok(update) => update,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    break;
                }
            };
            changed = true;
            match update {
                GifUpdate::Titles(result)
                    if self.gifs().is_none()
                        && !matches!(&result, Ok(rows) if !rows.is_empty()) =>
                {
                    self.pending = None;
                    if let Some(action) = self.gif_action()
                        && !self.rows.is_empty()
                        && self.selected >= action
                    {
                        self.selected += 1;
                    }
                }
                GifUpdate::Titles(Err(message)) => self.message = message,
                GifUpdate::Titles(Ok(rows)) => {
                    self.message = if rows.is_empty() {
                        "No matches"
                    } else {
                        "Powered by KLIPY"
                    };
                    self.previews
                        .resize_with(rows.len(), || Preview::Placeholder);
                    self.gif_start = self.settings.mixed_position.index(self.rows.len());
                    if !self.rows.is_empty() && self.selected >= self.gif_start {
                        self.selected += rows.len();
                    }
                    self.rows.splice(self.gif_start..self.gif_start, rows);
                }
                GifUpdate::Preview(i, Some(bytes)) => {
                    self.previews[i] = Preview::Decoding(self.cache.as_ref().unwrap().load(bytes));
                }
                GifUpdate::Preview(_, None) => {}
            }
        }
        // The image cache wakes the app after decoding, even after the last download.
        for preview in &mut self.previews {
            if let Preview::Decoding(image) = preview
                && image.is_ready()
            {
                *preview = if image.error().is_some() {
                    Preview::Placeholder
                } else {
                    tx.animated();
                    Preview::Ready(image.clone())
                };
                changed = true;
            }
        }
        changed
    }
    fn capture(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(binding) = self.recording {
            if !tx.key_repeat() {
                self.record(event, binding);
            }
            return true;
        }
        if !matches!(self.screen, Screen::Search)
            || self.count() == 0
            || !preferences::chord(event).is_some_and(|key| key == self.settings.forget_hotkey)
        {
            return false;
        }
        #[cfg(target_os = "macos")]
        if self.copying.is_some() || self.guide.practice {
            return true;
        }
        if !tx.key_repeat()
            && let Some(index) = self.result_index(self.selected)
        {
            let selected = self.selected;
            match history::forget(&self.rows[index].value) {
                Ok(true) => {
                    self.query_changed(tx);
                    self.selected = selected.min(self.count().saturating_sub(1));
                }
                Ok(false) => (),
                Err(_) => self.message = "Couldn’t forget favourite",
            }
        }
        true
    }
    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.is_command(',') {
            self.preferences(tx);
            return true;
        }
        if !matches!(self.screen, Screen::Search) {
            if event.key != Key::Escape {
                return false;
            }
            self.back(tx);
            return true;
        }
        let n = self.count();
        #[cfg(target_os = "macos")]
        if self.copying.is_some() && matches!(event.key, Key::Down | Key::Up) {
            return true;
        }
        match event.key {
            Key::Down if n > 0 => self.selected = (self.selected + 1) % n,
            Key::Up if n > 0 => self.selected = (self.selected + n - 1) % n,
            Key::Escape if self.gifs().is_some() => {
                self.query = TextEdit::new(&self.query.text.replacen("gif ", "", 1));
                self.refresh();
                self.selected = self.gif_action().unwrap_or(0);
            }
            Key::Escape => {
                self.gif_due = None;
                self.pending = None;
                self.handle.hide();
            }
            Key::Enter => self.submit(tx, event.mods.shift),
            _ => return false,
        }
        if matches!(event.key, Key::Down | Key::Up) {
            tx.scroll_into_view(format!("item-{}", self.selected));
        }
        tx.instant();
        true
    }

    fn back(&mut self, tx: &mut Tx) {
        tx.motion(rune::Spring::new(0.19, 0.));
        if matches!(self.screen, Screen::ConfirmReset) {
            self.screen = Screen::EmojiDefaults;
            self.message = "";
            return;
        }
        if matches!(self.screen, Screen::ConfirmKeyRemoval) {
            self.screen = Screen::Klipy;
            return;
        }
        #[cfg(target_os = "macos")]
        if self.setup_back(tx) {
            return;
        }
        self.message = "";
        self.field = TextEdit::new("");
        self.recording = None;
        if matches!(self.screen, Screen::Add { .. }) {
            self.screen = Screen::Exclusions { removed: None };
        } else if matches!(self.screen, Screen::Settings) {
            tx.instant();
            self.screen = Screen::Search;
            self.refresh();
            tx.focus("query", false);
        } else {
            self.screen = Screen::Settings;
        }
    }

    fn change_app(&mut self, name: &str, add: bool, tx: &mut Tx) {
        tx.instant();
        if self.settings.set_excluded(name, add).is_err() {
            self.message = "Couldn’t save excluded apps";
            return;
        }
        #[cfg(target_os = "macos")]
        mac::configure(self);
        self.message = "";
        self.screen = Screen::Exclusions {
            removed: (!add).then(|| name.to_owned()),
        };
    }

    fn choose_app(&mut self, tx: &mut Tx) {
        tx.instant();
        let mut apps: Vec<_> = x_win::get_open_windows()
            .unwrap_or_default()
            .into_iter()
            .filter(|w| w.info.process_id != std::process::id())
            .map(|w| {
                if cfg!(windows) || w.info.name.is_empty() {
                    w.info.exec_name
                } else {
                    w.info.name
                }
            })
            .filter(|n| self.can_add(n))
            .collect();
        apps.sort_by_cached_key(|n| identity(n));
        apps.dedup_by(|a, b| identity(a) == identity(b));
        self.screen = Screen::Add {
            filter: TextEdit::new(""),
            apps,
        };
        self.message = "";
        tx.focus("find", false);
    }

    fn can_add(&self, name: &str) -> bool {
        let id = identity(name);
        !id.is_empty()
            && id != "shrug"
            && !self
                .settings
                .excluded_apps
                .iter()
                .any(|app| identity(app) == id)
    }

    fn choices(&self) -> Vec<String> {
        let Screen::Add { filter, apps } = &self.screen else {
            return self.settings.excluded_apps.clone();
        };
        let term = identity(&filter.text);
        let mut names: Vec<_> = apps
            .iter()
            .filter(|n| identity(n).contains(&term))
            .cloned()
            .collect();
        if names.is_empty() && self.can_add(&filter.text) {
            names.push(filter.text.trim().to_owned());
        }
        names
    }
}

fn exclusions(s: &Picker, t: &tok::Theme, accent: Color) -> El {
    let adding = matches!(s.screen, Screen::Add { .. });
    let button = |key: &str, label: &str| {
        row()
            .key(key.to_string())
            .role("button")
            .label(label)
            .focusable(true)
            .h(36.)
            .px(8.)
            .radius(8.)
            .hover_fill(t.hover)
            .center_y()
            .child(text(label).font(type_::BODY).color(if label == "Remove" {
                Color::srgb(0xd44444)
            } else {
                accent
            }))
    };
    let mut header = row()
        .center_y()
        .h(44.)
        .child(button("back", if adding { "Cancel" } else { "‹ Back" }).on_press(Picker::back))
        .child(
            text(if adding { "Add app" } else { "Excluded apps" })
                .font(rune::TextStyle::new(17., 600.))
                .color(t.text),
        )
        .child(spacer());
    if !adding {
        header = header.child(button("add", "+ Add app").on_press(Picker::choose_app))
    }
    let mut panel = surface(t).padding(10.).child(header);
    if let Screen::Add { filter, .. } = &s.screen {
        panel = panel.child(
            row().h(38.).center_y().px(8.).child(
                text_input(filter, type_::BODY.lh(24.))
                    .single_line()
                    .key("find")
                    .label("Find an app")
                    .placeholder("Find an app", t.text_secondary)
                    .color(t.text)
                    .grow(1.)
                    .on_edit(|s: &mut Picker| match &mut s.screen {
                        Screen::Add { filter, .. } => filter,
                        _ => unreachable!(),
                    })
                    .on_submit(|s: &mut Picker, tx| {
                        if let Some(name) = s.choices().first() {
                            s.change_app(name, true, tx)
                        }
                    }),
            ),
        );
    }
    let names = s.choices();
    let mut list = col().key("apps").grow(1.).scroll(rune::ScrollSpec {
        stick_bottom: false,
    });
    if names.is_empty() {
        list = list.child(
            row().px(8.).h(42.).center_y().child(
                text(if adding {
                    "No matching apps"
                } else {
                    "No excluded apps"
                })
                .color(t.text_secondary),
            ),
        )
    }
    for (i, name) in names.into_iter().enumerate() {
        let action = if adding { "Add" } else { "Remove" };
        list = list.child(
            row()
                .min_h(42.)
                .center_y()
                .px(8.)
                .child(
                    text(&name)
                        .font(type_::BODY)
                        .color(t.text)
                        .wrap_anywhere()
                        .shrink(),
                )
                .child(spacer())
                .child(
                    button(&format!("app-{i}"), action)
                        .label(format!("{action} {name}"))
                        .on_press(move |s: &mut Picker, tx: &mut Tx| {
                            s.change_app(&name, adding, tx)
                        }),
                ),
        );
    }
    panel = panel.child(list);
    if let Screen::Exclusions {
        removed: Some(name),
    } = &s.screen
    {
        let name = name.clone();
        panel = panel.child(
            button("undo", "Undo removal")
                .on_press(move |s: &mut Picker, tx: &mut Tx| s.change_app(&name, true, tx)),
        );
    }
    if !s.message.is_empty() {
        panel = panel.child(text(s.message).color(t.text))
    }
    panel
}

fn surface(t: &tok::Theme) -> El {
    let panel = col().w_full().h_full();
    #[cfg(target_os = "macos")]
    return panel
        .window_drag()
        .radius(22.)
        .continuous_corners()
        .fill(t.card.alpha(0.94));
    #[cfg(not(target_os = "macos"))]
    panel.fill(t.card)
}

fn view(s: &Picker, cx: &mut Cx<Picker>) -> El {
    let content = picker_content(s, cx);
    #[cfg(target_os = "macos")]
    return col()
        .w_full()
        .h_full()
        .radius(22.)
        .continuous_corners()
        .system_material(rune::SystemMaterial::Glass)
        .child(content);
    #[cfg(not(target_os = "macos"))]
    content
}

fn picker_content(s: &Picker, cx: &mut Cx<Picker>) -> El {
    use crate::settings::Theme;
    let dark = match s.settings.theme {
        Theme::System => cx.system_dark(),
        Theme::Light => false,
        Theme::Dark => true,
    };
    let t = tok::theme(dark);
    #[cfg(target_os = "macos")]
    if let Screen::Setup(step) = s.screen {
        return setup::view(s, step, &t, tok::accent(0, dark));
    }
    let window = cx.window_size();
    if !matches!(s.screen, Screen::Search) {
        let panel = if matches!(s.screen, Screen::Exclusions { .. } | Screen::Add { .. }) {
            exclusions(s, &t, tok::accent(0, dark))
        } else {
            preferences::view(s, &t, tok::accent(0, dark))
        };
        return panel.on_layout_tx(move |s: &mut Picker, _, tx| {
            resize(
                s,
                window,
                window.0,
                if cfg!(target_os = "macos") {
                    458.
                } else {
                    420.
                },
                tx,
            );
        });
    }
    let scale = cx.system_text_scale().max(1.);
    let body = rune::TextStyle::new(15. * scale, 400.).lh(21. * scale);
    let panel = surface(&t).padding(8.).gap(2.);
    #[cfg(target_os = "macos")]
    let panel = panel.child(
        row()
            .h(8.)
            .center_y()
            .child(spacer())
            .child(
                el().size(34., 4.)
                    .radius(2.)
                    .fill(t.text_secondary.alpha(0.4)),
            )
            .child(spacer()),
    );
    let mut panel = panel.child(
        row()
            .h(42. * scale)
            .center_y()
            .px(10.)
            .child(
                text_input(&s.query, body.lh(26. * scale))
                    .key("query")
                    .label("Search reactions")
                    .single_line()
                    .grow(1.)
                    .color(t.text)
                    .placeholder("Search reactions", t.text_secondary)
                    .on_edit(|s: &mut Picker| &mut s.query)
                    .on_input_change(Picker::query_changed)
                    .on_input_key(Picker::key)
                    .on_submit(|s: &mut Picker, tx| s.submit(tx, false)),
            )
            .child(
                row()
                    .key("settings")
                    .role("button")
                    .label("Settings")
                    .focusable(true)
                    .center_y()
                    .h(34.)
                    .px(6.)
                    .child(
                        text("⚙︎")
                            .font(rune::TextStyle::new(21., 400.))
                            .color(t.text_secondary),
                    )
                    .on_press(Picker::preferences),
            ),
    );
    let mut results = col().w_full().gap(2.);
    let start = (s.selected / PAGE * PAGE).min(s.count().saturating_sub(PAGE));
    for i in (start..s.count()).take(PAGE) {
        let item = s.result_index(i).map(|index| &s.rows[index]);
        let label = match item {
            Some(item) => item.name.clone(),
            None => format!("Search KLIPY for “{}”", s.term()),
        };
        let active = i == s.selected;
        let fg = if active { Color::WHITE } else { t.text };
        let mut line = row()
            .key(format!("item-{i}"))
            .role("button")
            .label(&label)
            .min_h(44. * scale)
            .py(2.)
            .w_full()
            .center_y()
            .px(10.)
            .gap(10.)
            .radius(if cfg!(target_os = "macos") { 14. } else { 8. })
            .fill(if active {
                Color::srgb(0x095dbb)
            } else {
                Color::TRANSPARENT
            })
            .on_press(move |s: &mut Picker, tx: &mut Tx| {
                #[cfg(target_os = "macos")]
                if s.copying.is_some() {
                    return;
                }
                s.selected = i;
                s.submit(tx, false)
            });
        let Some(item) = item else {
            line = line
                .child(text(label).font(body).wrap_anywhere().shrink().color(fg))
                .child(spacer());
            if active {
                line = line.child(text("↵").color(fg));
            }
            results = results.child(line);
            continue;
        };
        let preview = i.checked_sub(s.gif_start).and_then(|n| s.previews.get(n));
        let gif = preview.is_some();
        let command = i == 0 && s.settings_result();
        let emoji = command || emojis::get(&item.value).is_some();
        if let Some(image) = preview {
            let slot = el().size(64., 40.).radius(5.);
            line = line.child(match image {
                Preview::Ready(image) => {
                    let thumbnail = slot
                        .key(format!("preview-{i}"))
                        .pixels_fit(image.pixels(), SurfaceFit::Fill);
                    if cx.system_reduced_motion() {
                        thumbnail.transition(rune::Transition::none())
                    } else {
                        thumbnail
                            .transition(rune::Transition::scale(0.92))
                            .transition_motion(
                                rune::Curve::tween(0.18, rune::Easing::cubic(0.2, 0.75, 0.3, 1.)),
                                rune::Anim::INSTANT,
                            )
                    }
                }
                _ => slot
                    .transition(rune::Transition::none())
                    .fill(t.text.alpha(0.08)),
            });
        }
        if emoji {
            line = line.child(
                text(&item.value)
                    .font(rune::TextStyle::new(22. * scale, 400.))
                    .color(fg),
            )
        }
        line = line
            .child(text(label).font(body).wrap_anywhere().shrink().color(fg))
            .child(spacer());
        if !emoji && !gif {
            line = line.child(
                text(&item.value)
                    .font(body)
                    .wrap_anywhere()
                    .shrink()
                    .color(fg),
            )
        }
        if active {
            line = line.child(text("↵").color(fg))
        }
        results = results.child(line);
    }
    let results = results
        .key("rows")
        .on_layout_tx(move |s: &mut Picker, [_, _, _, height], tx| {
            let width = (364. * scale).ceil().max(window.0);
            let page = (44. * scale + 2.) * PAGE as f32;
            let height = (height.max(page) + 42. * scale + 74.).ceil();
            resize(s, window, width, height, tx);
        });
    fn resize(s: &Picker, window: (f32, f32), width: f32, height: f32, tx: &mut Tx) {
        if let Some(p) = &s.placement
            && let Some(((left, top), (w, h))) = p.logical_work_area()
        {
            let (x, y) = p.logical_position();
            let width = width.min(w - 16.);
            let height = height.min(h - 48.);
            if (width, height) == window {
                return;
            }
            let right = left as f32 + w - width - 8.;
            let bottom = top as f32 + h - height - 40.;
            if x as f32 <= right && y as f32 <= bottom {
                tx.resize_window_instant((width, height));
                return;
            }
            tx.instant();
            tx.set_window_frame([(x as f32).min(right), (y as f32).min(bottom), width, height]);
        } else {
            let size = (width.min(720.), height.min(620.));
            if size != window {
                tx.resize_window_instant(size);
            }
        }
    }
    panel = panel.child(
        col()
            .key("results")
            .grow(1.)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .child(results),
    );
    #[cfg(target_os = "macos")]
    if s.guide.practice {
        return panel.child(setup::practice_bar(tok::accent(0, dark)));
    }
    if s.term().is_empty() {
        panel = panel.child(
            row()
                .key("gif")
                .role("button")
                .h(32.)
                .center_y()
                .px(10.)
                .child(text("Search KLIPY").truncate_fade().color(t.text_secondary))
                .on_press(Picker::start_gifs),
        );
    }
    if matches!(s.message, klipy::MISSING | klipy::REJECTED) {
        panel = panel.child(
            row()
                .key("add-key")
                .role("button")
                .h(40.)
                .px(10.)
                .center_y()
                .child(
                    text(s.message)
                        .font(type_::BODY)
                        .color(tok::accent(0, dark)),
                )
                .on_press(|s: &mut Picker, tx: &mut Tx| s.submit(tx, false)),
        );
    } else if !s.message.is_empty() {
        panel = panel.child(
            row()
                .h(28.)
                .px(10.)
                .center_y()
                .child(text(s.message).font(type_::LABEL).color(t.text_secondary)),
        )
    }
    panel
}

pub fn run(settings: Settings) {
    let app = App::new(AppSpec {
        min_size: Some((310., 330.)),
        setup: Some(|s: &mut Picker, w| {
            s.cache = Some(ImageCache::new(w.clone()));
            s.wake = w
        }),
        poll: Some(Picker::poll),
        on_key: Some(Picker::key),
        ..AppSpec::without_init("Shrug", (364., 346.), view)
    })
    .on_key_capture(Picker::capture)
    .on_placement(|s, placement, _| {
        s.placement = Some(placement);
        false
    });
    #[cfg(target_os = "macos")]
    let app = app
        .window_options(
            rune::WindowOptions::launcher_panel()
                .visible(true)
                .macos(|m| m.corner_radius(22.).shadow(true)),
        )
        .on_focus(|s, focused, _| {
            if !focused && matches!(s.screen, Screen::Search) {
                s.copying = None;
                s.gif_due = None;
                s.pending = None;
                s.handle.hide();
            }
        });
    let handle = app.handle();
    let ready = handle.clone();
    app.init(move || {
        let mut query = TextEdit::new("");
        query.focused = true;
        history::reload();
        let catalog = Catalog::new(&settings);
        let mut s = Picker {
            placement: None,
            #[cfg(target_os = "macos")]
            guide: setup::Guide::default(),
            #[cfg(target_os = "macos")]
            screen: setup::initial(settings.setup),
            #[cfg(not(target_os = "macos"))]
            screen: Screen::Search,
            tray: None,
            shortcut: None,
            login: rune::login_item_status(),
            field: TextEdit::new(""),
            expansion: TextEdit::new(""),
            recording: None,
            catalog,
            settings,
            handle,
            query,
            rows: vec![],
            gif_start: 0,
            gif_due: None,
            previews: vec![],
            selected: 0,
            message: "",
            pending: None,
            #[cfg(target_os = "macos")]
            copying: None,
            wake: std::sync::Arc::new(|| {}),
            cache: None,
        };
        s.refresh();
        s
    })
    .keep_running()
    .on_ready(move |_: &rune::WindowHandle| {
        ready.update(|s, _| {
            #[cfg(target_os = "macos")]
            mac::configure(s);
            if s.tray.is_none() {
                s.tray = tray::create(s.handle.clone(), s.settings.inline);
                #[cfg(target_os = "macos")]
                s.handle.set_dock_icon(s.tray.is_none());
            }
            if s.shortcut.is_none() {
                s.shortcut = s
                    .settings
                    .hotkey
                    .parse()
                    .and_then(|key| s.handle.register_shortcut(key, Picker::hotkey))
                    .ok();
                if s.shortcut.is_none() {
                    s.message = "Shortcut unavailable";
                }
            }
        });
    })
    .run();
}
