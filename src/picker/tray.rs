use super::*;
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

fn menu(inline: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::action("open", "Open picker"),
        TrayItem::action("settings", "Settings…"),
        TrayItem::action(
            "pause",
            if inline {
                "Pause suggestions"
            } else {
                "Resume suggestions"
            },
        ),
        TrayItem::Separator,
        TrayItem::action("quit", "Quit Shrug"),
    ]
}

pub(super) fn create(handle: AppHandle<Picker>, inline: bool) -> Option<Tray> {
    let icon = TrayIcon::from_png(if cfg!(target_os = "macos") {
        include_bytes!("../../assets/tray.png")
    } else {
        include_bytes!("../../assets/small.png")
    })
    .unwrap()
    .template(cfg!(target_os = "macos"));
    let spec = TraySpec::new("com.thesammykins.shrug", "Shrug", icon)
        .tooltip("Shrug")
        .menu(menu(inline));
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => handle.update(move |s, tx| s.show(tx, token)),
        TrayEvent::Menu(id) => match id.as_str() {
            "open" => handle.update(|s, tx| s.show(tx, None)),
            "settings" => handle.update(|s, tx| {
                s.preferences(tx);
                s.handle.open()
            }),
            "pause" => handle.update(|s, tx| {
                if s.settings.inline {
                    s.switch_inline(tx)
                } else {
                    s.toggle_inline(tx)
                }
            }),
            "quit" => handle.quit(),
            _ => (),
        },
        _ => (),
    })
    .inspect_err(|e| eprintln!("Tray unavailable: {e:?}"))
    .ok()
}

impl Picker {
    pub(super) fn toggle_inline(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "macos")]
        if !mac::trusted() {
            self.step(setup::Step::Inline, tx);
            self.handle.open();
            return;
        }
        self.switch_inline(tx)
    }
    pub(super) fn switch_inline(&mut self, tx: &mut Tx) {
        tx.motion(rune::Spring::new(0.19, 0.));
        if self.change(|v| v.inline = !v.inline)
            && let Some(tray) = &self.tray
        {
            tray.set_menu(menu(self.settings.inline));
        }
    }
    pub(super) fn hotkey(&mut self, tx: &mut Tx) {
        if self.settings.permits_foreground() {
            let token = tx.activation_token().map(str::to_owned);
            self.show(tx, token)
        }
    }
    pub(super) fn show(&mut self, tx: &mut Tx, token: Option<String>) {
        tx.instant();
        #[cfg(target_os = "macos")]
        {
            mac::dismiss();
            if matches!(self.screen, Screen::Setup(setup::Step::Blocked)) {
                self.check(tx);
                self.handle.open();
                return;
            }
            self.guide.practice = matches!(self.screen, Screen::Setup(setup::Step::Welcome));
            self.guide.from_setup = false;
        }
        self.screen = Screen::Search;
        self.recording = false;
        self.field = TextEdit::new("");
        self.query = TextEdit::new("");
        #[cfg(target_os = "macos")]
        if self.guide.practice {
            self.query = TextEdit::new(&format!("{}shrug", self.settings.trigger));
        }
        self.query.focused = true;
        #[cfg(target_os = "linux")]
        history::reload();
        self.refresh();
        if let Some(token) = token {
            self.handle.activate(token)
        } else {
            self.handle.open()
        }
        tx.focus("query", false);
    }
}
