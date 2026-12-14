use super::*;
use crate::settings::Setup;
use Step::*;

#[derive(Default)]
pub(super) struct Guide {
    pub practice: bool,
    pub copied: String,
    pub from_setup: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Step {
    Welcome,
    Paste,
    Pasted,
    Inline,
    Blocked,
    Trial,
    Inserted,
    Defaults,
    Done,
}

pub(super) fn initial(state: Setup) -> Screen {
    match state {
        Setup::Welcome => Screen::Setup(Welcome),
        Setup::Finished => Screen::Search,
    }
}

impl Picker {
    pub(super) fn step(&mut self, step: Step, tx: &mut Tx) {
        tx.instant();
        self.message = "";
        self.guide.practice = false;
        self.guide.from_setup = false;
        self.screen = Screen::Setup(step);
        self.field = TextEdit::new("");
        if matches!(step, Paste) {
            tx.focus("example", false)
        }
    }
    pub(super) fn setup_back(&mut self, tx: &mut Tx) -> bool {
        let to = match self.screen {
            Screen::Klipy | Screen::EmojiDefaults if self.guide.from_setup => Defaults,
            Screen::Setup(Welcome | Done) => {
                self.finish(tx);
                return true;
            }
            Screen::Setup(Paste | Pasted | Defaults) => Welcome,
            Screen::Setup(Inline) => Defaults,
            Screen::Setup(Blocked | Trial) => Inline,
            Screen::Setup(Inserted) => Trial,
            _ => return false,
        };
        self.step(to, tx);
        true
    }
    fn finish(&mut self, tx: &mut Tx) {
        if self.change(|v| v.setup = Setup::Finished) {
            self.step(Done, tx);
            self.show(tx, None)
        }
    }
    fn allow(&mut self, tx: &mut Tx) {
        if !self.settings.inline {
            self.switch_inline(tx);
            if !self.settings.inline {
                return;
            }
        }
        // macOS can quit the app during the handoff to System Settings.
        if self.change(|v| v.setup = Setup::Finished) {
            self.check(tx);
            if !mac::trusted() {
                mac::request();
            }
        }
    }
    pub(super) fn check(&mut self, tx: &mut Tx) {
        mac::configure(self);
        self.step(if mac::trusted() { Trial } else { Blocked }, tx)
    }
}

fn button(label: &str, color: Color) -> El {
    row()
        .h(36.)
        .px(9.)
        .center_y()
        .key(label.to_owned())
        .role("button")
        .label(label)
        .focusable(true)
        .child(text(label).font(type_::BODY).color(color))
}
pub(super) fn practice_bar(accent: Color) -> El {
    row()
        .center_y()
        .child(button("‹ Back", accent).on_press(|s: &mut Picker, tx: &mut Tx| s.step(Welcome, tx)))
        .child(spacer())
        .child(text("↑ ↓ to choose   ↵ to copy").color(accent))
        .child(spacer())
        .child(button("Skip", accent).on_press(|s: &mut Picker, tx: &mut Tx| s.step(Defaults, tx)))
}

pub(super) fn view(s: &Picker, step: Step, t: &tok::Theme, accent: Color) -> El {
    let link = |label: &str| button(label, accent);
    let primary = |label: &str| button(label, Color::WHITE).radius(8.).fill(accent);
    let go = |next: Step| move |s: &mut Picker, tx: &mut Tx| s.step(next, tx);
    let body = |copy: &str| {
        text(copy)
            .font(type_::BODY.lh(21.))
            .wrap()
            .w_full()
            .color(t.text)
    };
    let mut head = row().h(44.).center_y();
    if matches!(step, Welcome | Done) {
        if let Some(cache) = &s.cache {
            let icon = cache.load(include_bytes!("../../assets/small.png").to_vec());
            head = head.child(
                el().size(44., 44.)
                    .pixels_fit(icon.pixels(), SurfaceFit::Fill),
            );
        }
    } else {
        head = head.child(link("‹ Back").on_press(Picker::back))
    }
    if !matches!(step, Done) {
        head = head
            .child(spacer())
            .child(link("Skip setup").on_press(Picker::finish))
    }
    let title = match step {
        Welcome => "Meet Shrug",
        Paste => "Paste it here",
        Pasted => "That’s it.",
        Inline => "Inline suggestions",
        Blocked => "Allow inline suggestions",
        Trial => "Try inline completion",
        Inserted => "Inline completion works",
        Defaults => "Make it yours",
        Done => "Ready when you are",
    };
    let mut panel = surface(t).padding(16.).gap(8.).child(head).child(
        text(title)
            .font(rune::TextStyle::new(21., 600.))
            .color(t.text),
    );
    let mut left = link("Picker only").on_press(|s: &mut Picker, tx: &mut Tx| {
        if s.settings.inline {
            s.switch_inline(tx);
        }
        if !s.settings.inline {
            s.step(Defaults, tx)
        }
    });
    let right = match step {
        Welcome => {
            panel = panel
                .child(body(
                    "Click the face in your menu bar or press the shortcut to open the picker.",
                ))
                .child(
                    text(
                        s.settings
                            .hotkey
                            .replace("ctrl", "⌃ Control")
                            .replace("shift", "⇧ Shift")
                            .replace("space", "Space")
                            .replace('+', "   "),
                    )
                    .font(rune::TextStyle::new(16., 500.))
                    .color(t.text),
                );
            left = link("Set preferences").on_press(go(Defaults));
            primary("Try it").on_press(|s: &mut Picker, tx: &mut Tx| s.show(tx, None))
        }
        Paste => {
            panel = panel
                .child(body("Use ⌘V in any app. Try it in this field first."))
                .child(
                    row().h(42.).center_y().px(8.).radius(8.).fill(t.bg).child(
                        text_input(&s.field, type_::BODY.lh(26.))
                            .single_line()
                            .grow(1.)
                            .key("example")
                            .label("Try a reaction")
                            .color(t.text)
                            .placeholder("Your reaction", t.text_secondary)
                            .on_edit(|s: &mut Picker| &mut s.field)
                            .on_input_change(move |s: &mut Picker, tx: &mut Tx| {
                                if s.field.text == s.guide.copied {
                                    s.step(Pasted, tx)
                                }
                            }),
                    ),
                );
            left = link("Try again").on_press(go(Welcome));
            link("Skip").on_press(go(Defaults))
        }
        Pasted => {
            panel = panel
                .child(
                    text(&s.guide.copied)
                        .font(rune::TextStyle::new(28., 500.))
                        .truncate_fade()
                        .color(t.text),
                )
                .child(body(
                    "Want to type a shortcode directly in your app instead?",
                ));
            primary("Set up inline").on_press(go(Inline))
        }
        Inline => {
            panel = panel
                .child(body(&format!(
                    "Type {}shrug in your app and press Return to insert a reaction.",
                    s.settings.trigger
                )))
                .child(body(
                    "Shrug uses Accessibility to read a short stretch of text before the cursor and replace the shortcut on this Mac.",
                ));
            primary(if mac::trusted() {
                "Try it"
            } else {
                "Allow access"
            })
            .on_press(Picker::allow)
        }
        Blocked => {
            let pane = mac::pane();
            let instruction = if pane == "System & App Protection Override" {
                "Add Shrug with +, then choose the apps where you want suggestions."
            } else {
                "Turn on Shrug, then return here to check access."
            };
            panel = panel
                .child(body(&format!(
                    "In Privacy & Security, open {pane}. {instruction}"
                )))
                .child(link("Open System Settings").on_press(Picker::allow));
            primary("Check access").on_press(Picker::check)
        }
        Trial if !mac::textedit() => {
            panel = panel.child(body(&format!("In an app you allowed, type {}shrug and choose a reaction. Shrug will come back after you insert it.", s.settings.trigger)))
                .child(link("Open System Settings").on_press(|_: &mut Picker| mac::request()));
            left = link("Skip").on_press(go(Defaults));
            primary("Try it").on_press(|s: &mut Picker| s.handle.hide())
        }
        Trial => {
            panel = panel.child(body(&format!(
                "In a new TextEdit document, type {}shrug and press Return. Shrug will come back when you insert a reaction.",
                s.settings.trigger
            )));
            left = link("Skip").on_press(go(Defaults));
            primary("Open TextEdit").on_press(|s: &mut Picker| {
                if std::process::Command::new("/usr/bin/open")
                    .args(["-a", "TextEdit"])
                    .spawn()
                    .is_ok()
                {
                    s.handle.hide()
                } else {
                    s.message = "Open TextEdit to try it"
                }
            })
        }
        Inserted => {
            left = spacer();
            primary("Continue").on_press(go(Defaults))
        }
        Defaults => {
            let login = matches!(s.login, rune::LoginItemStatus::Enabled);
            let skip = ["slack", "discord"]
                .iter()
                .all(|id| s.settings.excluded_apps.iter().any(|n| identity(n) == *id));
            panel = panel
                .child(
                    link("Emoji defaults  ›").on_press(|s: &mut Picker, tx: &mut Tx| {
                        s.guide.from_setup = true;
                        s.emoji_defaults(tx)
                    }),
                )
                .child(
                    link(if login {
                        "✓  Open at login"
                    } else {
                        "○  Open at login"
                    })
                    .on_press(Picker::toggle_login),
                )
                .child(
                    link(if skip {
                        "✓  Skip Discord and Slack"
                    } else {
                        "○  Skip Discord and Slack"
                    })
                    .on_press(move |s: &mut Picker| {
                        s.change(|v| {
                            v.excluded_apps
                                .retain(|n| !matches!(identity(n).as_str(), "discord" | "slack"));
                            if !skip {
                                v.excluded_apps.extend(["Discord".into(), "Slack".into()]);
                            }
                        });
                    }),
                )
                .child(
                    link("GIF search with KLIPY  ›").on_press(|s: &mut Picker, tx: &mut Tx| {
                        s.guide.from_setup = true;
                        s.screen = Screen::Klipy;
                        tx.focus("field", false)
                    }),
                );
            left = link("Set up inline").on_press(go(Inline));
            primary("Finish").on_press(|s: &mut Picker, tx: &mut Tx| {
                if s.change(|v| v.setup = Setup::Finished) {
                    s.step(Done, tx)
                }
            })
        }
        Done => {
            panel = panel.child(body(&format!(
                "Type {}settings to change preferences or run setup again.",
                s.settings.trigger
            )));
            left = link("Run setup again").on_press(go(Welcome));
            primary("Open picker").on_press(Picker::finish)
        }
    };
    panel = panel.child(spacer());
    if !s.message.is_empty() {
        panel = panel.child(body(s.message))
    }
    panel.child(row().center_y().child(left).child(spacer()).child(right))
}
