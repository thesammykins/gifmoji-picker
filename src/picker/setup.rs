use super::*;
use crate::settings::Setup;
use Step::*;

unsafe extern "C" {
    fn install_input() -> bool;
    fn input_active() -> bool;
}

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
    Choose,
    Blocked,
    Trial,
    Inserted,
    Defaults,
    Done,
}

pub(super) fn initial(state: Setup) -> Screen {
    match state {
        Setup::Welcome => Screen::Setup(Welcome),
        Setup::Input => Screen::Setup(Choose),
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
        if matches!(step, Paste | Trial) {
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
            Screen::Setup(Choose) => Inline,
            Screen::Setup(Blocked | Trial) => Choose,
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
    fn install(&mut self, tx: &mut Tx) {
        if !unsafe { install_input() } {
            self.message = "Couldn’t install Shrug Input from this app";
            return;
        }
        if !self.settings.inline {
            self.toggle_inline(tx);
            if !self.settings.inline {
                return;
            }
        }
        if self.change(|v| v.setup = Setup::Input) {
            self.step(Choose, tx)
        }
    }
    pub(super) fn check(&mut self, tx: &mut Tx) {
        self.step(
            if unsafe { input_active() } {
                Trial
            } else {
                Blocked
            },
            tx,
        )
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
        Inline => "Type where you’re writing",
        Choose => "Choose Shrug Input",
        Blocked => "Shrug Input isn’t active",
        Trial => "Try inline completion",
        Inserted => "Inline completion works",
        Defaults => "Make it yours",
        Done => "Ready when you are",
    };
    let mut panel = col()
        .w_full()
        .h_full()
        .padding(16.)
        .gap(8.)
        .fill(t.card)
        .child(head)
        .child(
            text(title)
                .font(rune::TextStyle::new(21., 600.))
                .color(t.text),
        );
    let mut left = link("Picker only").on_press(|s: &mut Picker, tx: &mut Tx| {
        if s.settings.inline {
            s.toggle_inline(tx);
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
        Paste | Trial => {
            let paste = matches!(step, Paste);
            let prompt = if paste {
                "Use ⌘V in any app. Try it in this field first.".into()
            } else {
                format!("Type {}shrug and press Return.", s.settings.trigger)
            };
            panel = panel.child(body(&prompt)).child(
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
                            if paste && s.field.text == s.guide.copied {
                                s.step(Pasted, tx)
                            } else if !paste
                                && s.catalog
                                    .search("shrug", 5)
                                    .iter()
                                    .any(|r| r.value == s.field.text)
                            {
                                s.step(Inserted, tx)
                            }
                        }),
                ),
            );
            left = if paste {
                link("Try again").on_press(go(Welcome))
            } else {
                link("It didn’t work").on_press(go(Blocked))
            };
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
                    "With Shrug Input selected, type {}shrug and press Return to insert a reaction.",
                    s.settings.trigger
                )))
                .child(body(
                    "macOS sends keystrokes to the active input source. Shrug matches shortcodes on this Mac.",
                ));
            primary("Install Shrug Input").on_press(Picker::install)
        }
        Choose => {
            panel = panel
                .child(body("In Keyboard settings, go to Text Input → Edit. Add Shrug Input and select it in the input menu."))
                .child(body("If it’s missing, sign out and back in. Setup will resume here."));
            left = link("Check now").on_press(Picker::check);
            primary("Open Keyboard settings").on_press(|s: &mut Picker, tx: &mut Tx| {
                if std::process::Command::new("/usr/bin/open")
                    .arg("x-apple.systempreferences:com.apple.Keyboard-Settings.extension")
                    .spawn()
                    .is_ok()
                {
                    s.step(Blocked, tx);
                    s.handle.hide()
                } else {
                    s.message = "Open System Settings → Keyboard"
                }
            })
        }
        Blocked => {
            panel = panel
                .child(body("Select Shrug Input in the input menu, then check again. You can keep using the picker without it."))
                .child(link("Show setup again").on_press(go(Choose)));
            primary("Check again").on_press(Picker::check)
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
