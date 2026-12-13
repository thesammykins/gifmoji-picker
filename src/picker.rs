use crate::{
    klipy,
    reactions::{self, Reaction},
    settings::Settings,
};
use rune::{
    App, AppHandle, AppSpec, Color, Cx, El, Image, ImageCache, Key, KeyEvent, SurfaceFit, TextEdit,
    Tx, Waker, col, el, row, spacer, text, text_input,
    tok::{self, type_},
};
use std::sync::mpsc::{self, Receiver};

const PAGE: usize = 5;
struct Picker {
    settings: Settings,
    handle: AppHandle<Self>,
    query: TextEdit,
    rows: Vec<Reaction>,
    previews: Vec<Option<Image>>,
    selected: usize,
    message: &'static str,
    pending: Option<Receiver<klipy::Results>>,
    wake: Waker,
    cache: Option<ImageCache>,
}

impl Picker {
    fn term(&self) -> &str {
        self.query
            .text
            .strip_prefix(&self.settings.trigger)
            .unwrap_or(&self.query.text)
    }
    fn gifs(&self) -> Option<&str> {
        self.term().strip_prefix("gif ").map(str::trim)
    }
    fn refresh(&mut self) {
        self.pending = None;
        self.selected = 0;
        self.previews.clear();
        self.rows.clear();
        if self.gifs().is_some() {
            self.message = "Search KLIPY";
            return;
        }
        self.rows = reactions::search(self.term(), &self.settings);
        self.message = if self.rows.is_empty() {
            "No matches"
        } else {
            ""
        };
    }
    fn submit(&mut self, tx: &mut Tx) {
        if let Some(item) = self.rows.get(self.selected) {
            tx.copy_then(item.value.clone(), |s: &mut Self, result, _| {
                if result.is_ok() {
                    s.handle.hide()
                } else {
                    s.message = "Couldn’t copy selection"
                }
            });
        } else if self.pending.is_none()
            && let Some(query) = self.gifs().filter(|q| !q.is_empty()).map(str::to_owned)
        {
            let (sender, receiver) = mpsc::channel();
            self.pending = Some(receiver);
            self.message = "Searching KLIPY…";
            let wake = self.wake.clone();
            std::thread::spawn(move || {
                if sender.send(klipy::search(&query)).is_ok() {
                    wake()
                }
            });
        }
    }
    fn poll(&mut self, _: f64, _: &mut Tx) -> bool {
        let Some(result) = self.pending.as_ref().and_then(|r| r.try_recv().ok()) else {
            return false;
        };
        self.pending = None;
        match result {
            Err(message) => self.message = message,
            Ok(rows) => {
                self.message = if rows.is_empty() {
                    "No matches"
                } else {
                    "Powered by KLIPY"
                };
                for (row, preview) in rows {
                    self.rows.push(row);
                    self.previews
                        .push(preview.map(|p| self.cache.as_ref().unwrap().load(p)));
                }
            }
        }
        true
    }
    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let n = self.rows.len();
        match event.key {
            Key::Down if n > 0 => self.selected = (self.selected + 1) % n,
            Key::Up if n > 0 => self.selected = (self.selected + n - 1) % n,
            Key::Escape => self.handle.hide(),
            Key::Enter => self.submit(tx),
            _ => return false,
        }
        true
    }
}

fn view(s: &Picker, cx: &mut Cx<Picker>) -> El {
    let dark = cx.system_dark();
    let t = tok::theme(dark);
    let mut panel = col()
        .w_full()
        .h_full()
        .padding(8.)
        .gap(2.)
        .fill(t.card)
        .child(
            row().h(42.).center_y().px(10.).child(
                text_input(&s.query, type_::BODY.lh(26.))
                    .key("query")
                    .label("Search reactions")
                    .single_line()
                    .grow(1.)
                    .color(t.text)
                    .placeholder("Search reactions", t.text_secondary)
                    .on_edit(|s: &mut Picker| &mut s.query)
                    .on_input_change(|s: &mut Picker, _| s.refresh())
                    .on_input_key(Picker::key)
                    .on_submit(Picker::submit),
            ),
        );
    for (i, item) in s
        .rows
        .iter()
        .enumerate()
        .skip(s.selected / PAGE * PAGE)
        .take(PAGE)
    {
        let active = i == s.selected;
        let fg = if active { Color::WHITE } else { t.text };
        let mut line = row()
            .key(format!("item-{i}"))
            .role("button")
            .label(&item.name)
            .h(44.)
            .w_full()
            .center_y()
            .px(10.)
            .gap(10.)
            .radius(8.)
            .fill(if active {
                tok::accent(0, dark)
            } else {
                Color::TRANSPARENT
            })
            .on_press(move |s: &mut Picker, tx: &mut Tx| {
                s.selected = i;
                s.submit(tx)
            });
        let gif = s.gifs().is_some();
        let emoji = emojis::get(&item.value).is_some();
        if let Some(Some(image)) = s.previews.get(i) {
            line = line.child(
                el().size(64., 40.)
                    .radius(5.)
                    .pixels_fit(image.pixels(), SurfaceFit::Fill),
            )
        }
        if emoji {
            line = line.child(
                text(&item.value)
                    .font(rune::TextStyle::new(22., 400.))
                    .color(fg),
            )
        }
        let name = if gif {
            item.name.clone()
        } else {
            format!("{}{}", s.settings.trigger, item.name)
        };
        line = line
            .child(text(name).font(type_::BODY).truncate_fade().color(fg))
            .child(spacer());
        if !emoji && !gif {
            line = line.child(
                text(item.value.lines().next().unwrap_or(""))
                    .font(type_::BODY)
                    .truncate_fade()
                    .color(fg),
            )
        }
        if active {
            line = line.child(text("↵").color(fg))
        }
        panel = panel.child(line);
    }
    panel = panel.child(spacer());
    if s.gifs().is_none() {
        panel = panel.child(
            row()
                .key("gif")
                .role("button")
                .h(32.)
                .center_y()
                .px(10.)
                .child(
                    text(if s.term().is_empty() {
                        "Search KLIPY".into()
                    } else {
                        format!("Search KLIPY for “{}”", s.term())
                    })
                    .truncate_fade()
                    .color(t.text_secondary),
                )
                .on_press(|s: &mut Picker, tx: &mut Tx| {
                    s.query = TextEdit::new(&format!("{}gif {}", s.settings.trigger, s.term()));
                    s.refresh();
                    tx.focus("query", true);
                    s.submit(tx)
                }),
        );
    }
    if !s.message.is_empty() {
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
    let hotkey = settings.hotkey.clone();
    let app = App::new(AppSpec {
        min_size: Some((310., 330.)),
        setup: Some(|s: &mut Picker, w| {
            s.cache = Some(ImageCache::new(w.clone()));
            s.wake = w
        }),
        poll: Some(Picker::poll),
        on_key: Some(Picker::key),
        ..AppSpec::without_init("Shrug", (364., 330.), view)
    });
    let handle = app.handle();
    app.init(move || {
        let mut query = TextEdit::new("");
        query.focused = true;
        let mut s = Picker {
            settings,
            handle,
            query,
            rows: vec![],
            previews: vec![],
            selected: 0,
            message: "",
            pending: None,
            wake: std::sync::Arc::new(|| {}),
            cache: None,
        };
        s.refresh();
        s
    })
    .global_shortcut(&hotkey, |s, tx| {
        if !s.settings.permits_foreground() {
            return;
        }
        s.query = TextEdit::new("");
        s.query.focused = true;
        s.refresh();
        if let Some(token) = tx.activation_token() {
            s.handle.activate(token)
        } else {
            s.handle.open()
        }
        tx.focus("query", false);
    })
    .run();
}
