use super::*;
use crate::settings::{Gender, GifPosition, Theme};
use rune::{LoginItemStatus, Spring, Transition};

const HANDS: [&str; 6] = ["👋", "👋🏻", "👋🏼", "👋🏽", "👋🏾", "👋🏿"];

pub(super) fn chord(e: &KeyEvent) -> Option<String> {
    if !(e.mods.ctrl || e.mods.logo || e.mods.alt || e.mods.shift) {
        return None;
    }
    let key = match &e.key {
        Key::Command(c) => c.to_string(),
        Key::Text(k) if k == " " => "space".into(),
        Key::Text(k) => k.clone(),
        Key::Backspace => "backspace".into(),
        Key::Delete => "delete".into(),
        _ => return None,
    };
    Some(crate::settings::chord(
        &key,
        e.mods.ctrl,
        e.mods.logo,
        e.mods.alt,
        e.mods.shift,
    ))
}

impl Picker {
    pub(super) fn emoji_defaults(&mut self, tx: &mut Tx) {
        tx.motion(Spring::new(0.19, 0.));
        self.message = "";
        self.screen = Screen::EmojiDefaults;
        self.field = TextEdit::new(&format!("{}shrug", self.settings.trigger));
    }

    pub(super) fn toggle_login(&mut self) {
        let enabled = matches!(self.login, LoginItemStatus::Enabled);
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let result = rune::set_login_item(!enabled);
            h.update(move |s, _| match result {
                Ok(state) => s.login = state,
                Err(_) => s.message = "Couldn’t change login item",
            });
        });
    }
    pub(super) fn preferences(&mut self, tx: &mut Tx) {
        tx.instant();
        #[cfg(target_os = "macos")]
        {
            self.guide.practice = false;
            self.guide.from_setup = false;
            self.copying = None;
        }
        self.pending = None;
        self.gif_due = None;
        self.field = TextEdit::new("");
        self.recording = None;
        self.message = "";
        self.screen = Screen::Settings;
    }
    pub(super) fn change(&mut self, f: impl FnOnce(&mut Settings)) -> bool {
        let mut next = self.settings.clone();
        f(&mut next);
        if next.save().is_err() {
            self.message = "Couldn’t save settings";
            return false;
        }
        if next.catalog_changed(&self.settings) {
            self.catalog = Catalog::new(&next);
        }
        self.settings = next;
        #[cfg(target_os = "macos")]
        mac::configure(self);
        self.message = "";
        true
    }
    pub(super) fn record(&mut self, e: &KeyEvent, binding: Binding) {
        if e.key == Key::Escape {
            self.recording = None;
            self.message = "";
            return;
        }
        let Some(chord) = chord(e) else {
            self.message = "Use a key with a modifier";
            return;
        };
        if binding == Binding::Forget {
            if chord == self.settings.hotkey {
                self.message = "Already used to open the picker";
            } else if !crate::settings::valid_forget_chord(&chord) {
                self.message = "Unsupported shortcut";
            } else if self.change(|s| s.forget_hotkey = chord) {
                self.recording = None;
            }
            return;
        }
        if chord == self.settings.forget_hotkey {
            self.message = "Already used to forget a favourite";
            return;
        }
        if !e.mods.ctrl && !e.mods.logo && !e.mods.alt {
            self.message = "Hold a modifier with the key";
            return;
        }
        self.recording = None;
        let Ok(shortcut) = chord.parse::<rune::Shortcut>() else {
            self.message = "Unsupported shortcut";
            return;
        };
        if self.settings.hotkey.parse().ok().as_ref() == Some(&shortcut) && self.shortcut.is_some()
        {
            self.message = "";
            return;
        }
        let Ok(id) = self.handle.register_shortcut(shortcut, Picker::hotkey) else {
            self.message = "Shortcut unavailable";
            return;
        };
        let old = if self.change(|s| s.hotkey = chord) {
            self.shortcut.replace(id)
        } else {
            Some(id)
        };
        if let Some(id) = old {
            let _ = self.handle.unregister_shortcut(id);
        }
    }
    fn trigger(&mut self, tx: &mut Tx) {
        let trigger = self.field.text.clone();
        if self.change(|s| s.trigger = trigger) {
            self.back(tx)
        } else {
            self.message = "Use one punctuation mark or repeat it twice"
        }
    }
    fn add(&mut self, tx: &mut Tx) {
        let name = self
            .field
            .text
            .trim()
            .trim_start_matches(&self.settings.trigger)
            .to_owned();
        let value = self.expansion.text.clone();
        if name.is_empty() || value.trim().is_empty() {
            self.message = "Enter a shortcut and expansion";
            return;
        }
        if self.settings.shortcuts.contains_key(&name) {
            self.message = "Shortcut already exists";
            return;
        }
        if self.change(|s| {
            s.shortcuts.insert(name, value);
        }) {
            self.screen = Screen::Shortcuts { removed: None };
            self.field = TextEdit::new("");
            self.expansion = TextEdit::new("");
            tx.focus("field", false)
        }
    }
    fn credential(&mut self, remove: bool) {
        self.screen = Screen::Klipy;
        let key = (!remove).then(|| self.field.text.clone());
        if key.as_ref().is_some_and(|k| k.trim().is_empty()) {
            self.message = "Enter a key first";
            return;
        }
        self.field = TextEdit::new("");
        self.message = "Updating key…";
        let h = self.handle.clone();
        std::thread::spawn(move || {
            let message = match klipy::store(key.as_deref()) {
                Err(_) => "Key store unavailable",
                Ok(()) if remove => "Key removed",
                Ok(()) => "Key saved",
            };
            h.update(move |s, _| {
                if matches!(s.screen, Screen::Klipy) {
                    s.message = message
                }
            });
        });
    }
}

fn hotkey(chord: &str) -> String {
    chord
        .split('+')
        .map(|part| match part {
            "ctrl" if cfg!(target_os = "macos") => "⌃".into(),
            "alt" if cfg!(target_os = "macos") => "⌥".into(),
            "super" if cfg!(target_os = "macos") => "⌘".into(),
            "shift" if cfg!(target_os = "macos") => "⇧".into(),
            "backspace" if cfg!(target_os = "macos") => "⌫".into(),
            "delete" if cfg!(target_os = "macos") => "⌦".into(),
            "super" if cfg!(windows) => "Win".into(),
            other => {
                let mut key = other.to_owned();
                if let Some(first) = key.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                key
            }
        })
        .collect::<Vec<String>>()
        .join(if cfg!(target_os = "macos") { " " } else { "+" })
}

pub(super) fn view(s: &Picker, t: &tok::Theme, accent: Color) -> El {
    let button = |label: &str| {
        row()
            .key(label.to_owned())
            .role("button")
            .label(label)
            .focusable(true)
            .h(36.)
            .px(8.)
            .radius(8.)
            .hover_fill(t.hover)
            .center_y()
            .child(
                text(label)
                    .color(
                        if label.starts_with("Remove") || label.starts_with("Reset") {
                            Color::srgb(0xd44444)
                        } else {
                            accent
                        },
                    )
                    .font(type_::BODY),
            )
    };
    let line = |label: &str| {
        row()
            .key(label.to_owned())
            .role("button")
            .label(label)
            .focusable(true)
            .min_h(41.)
            .radius(9.)
            .hover_fill(t.hover)
            .px(8.)
            .gap(6.)
            .center_y()
            .child(text(label).font(type_::BODY).color(t.text))
            .child(spacer())
    };
    let nav = |label: &str, value: &str| {
        line(label)
            .label(format!("{label} {value}"))
            .child(text(value).font(type_::BODY).color(t.text_secondary))
            .child(
                text("›")
                    .font(rune::TextStyle::new(20., 400.))
                    .color(t.text_secondary),
            )
    };
    let switch = |label: &str, on: bool| {
        line(label).role("switch").checked(on).child(
            row()
                .size(37., 22.)
                .radius(11.)
                .padding(2.)
                .fill(if on {
                    Color::srgb(0x218451)
                } else {
                    t.text.alpha(0.24)
                })
                .motion(Spring::new(0.19, 0.))
                .child(
                    el().size(18., 18.)
                        .radius(9.)
                        .fill(Color::WHITE)
                        .offset(if on { 15. } else { 0. }, 0.)
                        .motion(Spring::new(0.19, 0.)),
                ),
        )
    };
    let cap = |value: &str| {
        row().px(7.).py(4.).radius(6.).fill(t.control_track).child(
            text(value)
                .font(type_::BODY)
                .color(t.text)
                .wrap_anywhere()
                .shrink(),
        )
    };
    let segments = || {
        row()
            .gap(2.)
            .padding(3.)
            .radius(10.)
            .fill(t.control_track)
            .h(38.)
    };
    let field = |label: &str| {
        text_input(&s.field, type_::BODY.lh(26.))
            .key("field")
            .single_line()
            .label(label)
            .placeholder(label, t.text_secondary)
            .color(t.text)
            .grow(1.)
            .on_edit(|s: &mut Picker| &mut s.field)
    };
    let choice = |label: &str, selected: bool, size| {
        row()
            .key(label.to_owned())
            .role("button")
            .label(label)
            .focusable(true)
            .grow(1.)
            .h(32.)
            .radius(7.)
            .center_y()
            .checked(selected)
            .hover_fill(if selected { t.indicator } else { t.hover })
            .fill(if selected {
                t.indicator
            } else {
                Color::TRANSPARENT
            })
            .child(spacer())
            .child(
                text(label)
                    .font(rune::TextStyle::new(size, 500.))
                    .color(t.text),
            )
            .child(spacer())
    };
    let title = match s.screen {
        Screen::Settings => "Settings",
        Screen::Keyboard => "Keyboard",
        Screen::EmojiDefaults | Screen::ConfirmReset => "Emoji defaults",
        Screen::Shortcuts { .. } => "Shortcuts",
        Screen::Klipy | Screen::ConfirmKeyRemoval => "GIF search",
        _ => unreachable!(),
    };
    let heading = text(title)
        .font(rune::TextStyle::new(17., 600.))
        .color(t.text);
    let header = row().h(42.).center_y().gap(8.);
    let header = if matches!(s.screen, Screen::Settings) {
        header
            .child(el().w(1.))
            .child(heading)
            .child(spacer())
            .child(button("Done").on_press(Picker::back))
    } else {
        header
            .child(button("‹ Back").on_press(Picker::back))
            .child(heading)
    };
    let mut panel = surface(t).padding(12.).child(header);
    let mut body = col()
        .key(title)
        .grow(1.)
        .gap(3.)
        .transition(Transition::asymmetric(
            Transition::opacity().combined(Transition::offset(9., 0.)),
            Transition::identity(),
        ))
        .motion(Spring::new(0.19, 0.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    match s.screen {
        Screen::Settings => {
            let inline = switch("Inline suggestions", s.settings.inline);
            #[cfg(target_os = "macos")]
            let inline = if s.settings.inline && !mac::trusted() {
                nav("Inline suggestions", "Allow access")
            } else {
                inline
            };
            let login = match s.login {
                LoginItemStatus::RequiresApproval => nav("Open at login", "Needs approval"),
                _ => switch("Open at login", matches!(s.login, LoginItemStatus::Enabled)),
            };
            let mut themes = segments();
            for (label, theme) in [
                ("System", Theme::System),
                ("Light", Theme::Light),
                ("Dark", Theme::Dark),
            ] {
                themes = themes.child(choice(label, s.settings.theme == theme, 13.).on_press(
                    move |s: &mut Picker| {
                        s.change(|v| v.theme = theme);
                    },
                ));
            }
            let gender = match s.settings.gender {
                Gender::Neutral => "Neutral",
                Gender::Female => "Female",
                Gender::Male => "Male",
            };
            let chord = hotkey(&s.settings.hotkey);
            body = body
                .child(login.on_press(Picker::toggle_login))
                .child(inline.on_press(Picker::toggle_inline))
                .child(
                    line("Keyboard")
                        .label(format!("Keyboard, {}, {chord}", s.settings.trigger))
                        .child(cap(&s.settings.trigger))
                        .child(cap(&chord).shrink())
                        .on_press(|s: &mut Picker, tx: &mut Tx| {
                            s.message = "";
                            s.field = TextEdit::new(&s.settings.trigger);
                            s.screen = Screen::Keyboard;
                            tx.focus("field", false);
                        }),
                )
                .child(themes)
                .child(
                    nav(
                        "Emoji defaults",
                        &format!("{}  {gender}", HANDS[s.settings.skin_tone]),
                    )
                    .on_press(Picker::emoji_defaults),
                )
                .child(
                    nav(
                        "GIF search",
                        if s.settings.mixed_gifs {
                            "With emoji"
                        } else {
                            "On request"
                        },
                    )
                    .on_press(|s: &mut Picker, tx: &mut Tx| {
                        s.message = "";
                        s.screen = Screen::Klipy;
                        tx.focus("field", false);
                    }),
                )
                .child(
                    nav("Shortcuts", &s.settings.shortcuts.len().to_string()).on_press(
                        |s: &mut Picker, tx: &mut Tx| {
                            s.message = "";
                            s.expansion = TextEdit::new("");
                            s.screen = Screen::Shortcuts { removed: None };
                            tx.focus("field", false);
                        },
                    ),
                )
                .child(
                    nav("Excluded apps", &s.settings.excluded_apps.len().to_string()).on_press(
                        |s: &mut Picker| {
                            s.message = "";
                            s.screen = Screen::Exclusions { removed: None };
                        },
                    ),
                );
            #[cfg(target_os = "macos")]
            {
                body = body.child(
                    button("Run setup")
                        .on_press(|s: &mut Picker, tx: &mut Tx| s.step(setup::Step::Welcome, tx)),
                );
            }
        }
        Screen::Keyboard => {
            for (label, binding, key) in [
                ("Open picker", Binding::Open, &s.settings.hotkey),
                (
                    "Forget favourite",
                    Binding::Forget,
                    &s.settings.forget_hotkey,
                ),
            ] {
                let active = s.recording == Some(binding);
                let name = if active {
                    "Press shortcut…".to_owned()
                } else {
                    hotkey(key)
                };
                body = body.child(
                    line(label)
                        .label(format!("{label}, {name}"))
                        .child(cap(&name).shrink())
                        .on_press(move |s: &mut Picker| {
                            s.message = "";
                            s.recording = (!active).then_some(binding);
                        }),
                );
            }
            body = body.child(
                row()
                    .px(8.)
                    .h(42.)
                    .gap(16.)
                    .center_y()
                    .child(text("Trigger").color(t.text))
                    .child(field("Trigger").on_submit(Picker::trigger))
                    .child(button("Save").on_press(Picker::trigger)),
            );
        }
        Screen::EmojiDefaults | Screen::ConfirmReset => {
            let mut genders = segments();
            for (label, gender) in [
                ("Neutral", Gender::Neutral),
                ("Female", Gender::Female),
                ("Male", Gender::Male),
            ] {
                genders = genders.child(choice(label, s.settings.gender == gender, 14.).on_press(
                    move |s: &mut Picker| {
                        s.change(|v| v.gender = gender);
                    },
                ));
            }
            let mut tones = segments();
            for (i, hand) in HANDS.iter().enumerate() {
                tones = tones.child(choice(hand, s.settings.skin_tone == i, 21.).on_press(
                    move |s: &mut Picker| {
                        s.change(|v| v.skin_tone = i);
                    },
                ));
            }
            let term = s
                .field
                .text
                .strip_prefix(&s.settings.trigger)
                .unwrap_or(&s.field.text);
            let value = s
                .catalog
                .search(if term.is_empty() { "shrug" } else { term }, 1)
                .into_iter()
                .next()
                .map(|r| r.value)
                .unwrap_or_default();
            body = body
                .child(
                    row().min_h(68.).center().child(
                        text(value)
                            .wrap_anywhere()
                            .shrink()
                            .font(rune::TextStyle::new(44., 400.))
                            .color(t.text),
                    ),
                )
                .child(tones)
                .child(genders);
            let example = row()
                .h(40.)
                .center_y()
                .px(8.)
                .radius(7.)
                .fill(t.bg)
                .child(field("Try a shortcut"));
            body = body.child(example);
            if matches!(s.screen, Screen::ConfirmReset) {
                body = body.child(
                    row()
                        .center_y()
                        .child(text("Reset all favourites?").color(t.text).shrink())
                        .child(spacer())
                        .child(button("Cancel").on_press(Picker::back))
                        .child(button("Reset").on_press(|s: &mut Picker, tx: &mut Tx| {
                            if history::reset().is_ok() {
                                s.back(tx);
                            } else {
                                s.message = "Couldn’t reset favourites";
                            }
                        })),
                );
            } else if history::has_history() {
                body = body.child(
                    button("Reset learned favourites…")
                        .on_press(|s: &mut Picker| s.screen = Screen::ConfirmReset),
                );
            } else {
                body = body.child(
                    row()
                        .h(36.)
                        .px(8.)
                        .center_y()
                        .child(text("No learned favourites").color(t.text)),
                );
            }
        }
        Screen::Shortcuts { .. } => {
            body = body.child(
                row()
                    .px(8.)
                    .h(42.)
                    .gap(8.)
                    .center_y()
                    .child(field("Shortcut"))
                    .child(
                        text_input(&s.expansion, type_::BODY.lh(26.))
                            .key("expansion")
                            .label("Expansion")
                            .single_line()
                            .placeholder("Expansion", t.text_secondary)
                            .color(t.text)
                            .grow(1.)
                            .on_edit(|s: &mut Picker| &mut s.expansion)
                            .on_submit(Picker::add),
                    )
                    .child(button("Add").on_press(Picker::add)),
            );
            for (name, value) in &s.settings.shortcuts {
                let name = name.clone();
                body = body.child(
                    row()
                        .min_h(38.)
                        .px(8.)
                        .center_y()
                        .child(
                            text(format!("{}{name}   {value}", s.settings.trigger))
                                .color(t.text)
                                .wrap_anywhere()
                                .shrink(),
                        )
                        .child(spacer())
                        .child(button("Remove").key(format!("remove-{name}")).on_press(
                            move |s: &mut Picker| {
                                let previous = s.settings.shortcuts[&name].clone();
                                if s.change(|v| {
                                    v.shortcuts.remove(&name);
                                }) {
                                    s.screen = Screen::Shortcuts {
                                        removed: Some((name.clone(), previous)),
                                    };
                                }
                            },
                        )),
                );
            }
        }
        Screen::Klipy | Screen::ConfirmKeyRemoval => {
            let mixed = s.settings.mixed_gifs;
            let position = if mixed {
                s.settings.mixed_position
            } else {
                s.settings.gif_position
            };
            let mut positions = segments();
            for (label, option) in [
                ("After best match", GifPosition::AfterBestMatch),
                if mixed {
                    ("Below three", GifPosition::AfterThree)
                } else {
                    ("Last", GifPosition::Last)
                },
            ] {
                positions = positions.child(choice(label, position == option, 14.).on_press(
                    move |s: &mut Picker| {
                        s.change(|v| {
                            if mixed {
                                v.mixed_position = option
                            } else {
                                v.gif_position = option
                            }
                        });
                    },
                ));
            }
            body = body
                .child(
                    switch("Search KLIPY with emoji", mixed).on_press(|s: &mut Picker| {
                        s.change(|v| v.mixed_gifs = !v.mixed_gifs);
                    }),
                )
                .child(positions)
                .child(
                    row()
                        .h(42.)
                        .px(8.)
                        .center_y()
                        .child(
                            field("API key")
                                .secure()
                                .on_submit(|s: &mut Picker, _: &mut Tx| s.credential(false)),
                        )
                        .child(button("Save").on_press(|s: &mut Picker| s.credential(false))),
                );
            if matches!(s.screen, Screen::ConfirmKeyRemoval) {
                body = body.child(
                    row()
                        .center_y()
                        .px(8.)
                        .child(text("Remove key?").color(t.text))
                        .child(spacer())
                        .child(button("Cancel").on_press(Picker::back))
                        .child(button("Remove").on_press(|s: &mut Picker| s.credential(true))),
                );
            } else {
                body = body.child(
                    button("Remove saved key")
                        .on_press(|s: &mut Picker| s.screen = Screen::ConfirmKeyRemoval),
                );
            }
        }
        _ => unreachable!(),
    }
    panel = panel.child(body);
    if let Screen::Shortcuts {
        removed: Some(pair),
    } = &s.screen
    {
        let (name, value) = pair.clone();
        panel = panel.child(button("Undo removal").on_press(move |s: &mut Picker| {
            if s.change(|v| {
                v.shortcuts.insert(name.clone(), value.clone());
            }) {
                s.screen = Screen::Shortcuts { removed: None };
            }
        }));
    }
    if !s.message.is_empty() {
        panel = panel.child(text(s.message).font(type_::LABEL).color(t.text))
    }
    panel
}
