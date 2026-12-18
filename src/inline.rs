use crate::{
    reactions::{Catalog, Reaction, history},
    settings::Settings,
};
use ibus_engine::ibus::{
    xkeysym::{KeyCode, Keysym},
    *,
};
use zbus::{ObjectServer, fdo, object_server::SignalEmitter};

struct Factory;
impl IBusFactory<Engine> for Factory {
    fn create_engine(&mut self, name: String) -> Result<Engine, String> {
        if name != "shrug" {
            return Err(name);
        }
        let settings = Settings::load().map_err(|e| e.to_string())?;
        history::reload();
        Ok(Engine {
            catalog: Catalog::new(&settings),
            settings,
            pending: String::new(),
            matches: vec![],
            selected: 0,
            held: None,
        })
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let _bus = IBus::new(
            get_ibus_addr()?,
            Factory,
            "org.freedesktop.IBus.Shrug".into(),
        )
        .await?;
        std::future::pending().await
    })
}

struct Engine {
    catalog: Catalog,
    settings: Settings,
    pending: String,
    matches: Vec<Reaction>,
    selected: usize,
    held: Option<Keysym>,
}

impl Engine {
    fn clear(&mut self) {
        self.held = None;
        self.pending.clear();
        self.matches.clear();
        self.selected = 0;
    }
    async fn display(&self, se: &SignalEmitter<'_>) -> fdo::Result<()> {
        Self::update_preedit_text(
            se,
            self.pending.clone(),
            self.pending.len() as u32,
            !self.pending.is_empty(),
            IBusPreeditFocusMode::Commit,
        )
        .await?;
        let labels = self
            .matches
            .iter()
            .map(|r| format!("{}   {}", r.value, r.name))
            .collect();
        let mut table = LookupTable::new(labels, 5, true, true).unwrap();
        table.set_cursor_pos(self.selected as i64);
        Self::update_lookup_table(se, &table, !self.matches.is_empty()).await?;
        Ok(())
    }
    async fn finish(&mut self, se: &SignalEmitter<'_>, index: Option<usize>) -> fdo::Result<()> {
        let selected = index
            .and_then(|i| self.matches.get(i))
            .map(|r| r.value.clone());
        let value = selected.as_ref().unwrap_or(&self.pending).clone();
        self.clear();
        self.display(se).await?;
        if !value.is_empty() {
            Self::commit_text(se, value).await?;
            if let Some(value) = selected {
                history::record(&value);
            }
        }
        Ok(())
    }
}

impl IBusEngine for Engine {
    async fn process_key_event(
        &mut self,
        se: SignalEmitter<'_>,
        _: &ObjectServer,
        key: Keysym,
        _: KeyCode,
        state: IBusModifierState,
    ) -> fdo::Result<bool> {
        if self.held == Some(key) {
            if state.release() {
                self.held = None;
            }
            return Ok(true);
        }
        if state.release()
            || matches!(
                key,
                Keysym::Shift_L
                    | Keysym::Shift_R
                    | Keysym::Control_L
                    | Keysym::Control_R
                    | Keysym::Alt_L
                    | Keysym::Alt_R
                    | Keysym::Super_L
                    | Keysym::Super_R
            )
        {
            return Ok(false);
        }
        let modified = state.control() || state.mod1() || state.mod4() || state.super_();
        let ch = key.key_char();
        if self.pending.is_empty() {
            if modified
                || !self.settings.inline
                || ch != self.settings.trigger.chars().next()
                || !self.settings.permits_foreground()
            {
                return Ok(false);
            }
            self.pending.push(ch.unwrap());
            self.display(&se).await?;
            return Ok(true);
        }
        let n = self.matches.len();
        if n > 0 && (modified || state.shift()) {
            let name = match key {
                Keysym::BackSpace => "backspace".into(),
                Keysym::Delete => "delete".into(),
                Keysym::space => "space".into(),
                _ => ch.map(|c| c.to_string()).unwrap_or_default(),
            };
            if crate::settings::chord(
                &name,
                state.control(),
                state.mod4() || state.super_(),
                state.mod1(),
                state.shift(),
            ) == self.settings.forget_hotkey
            {
                self.held = Some(key);
                match history::forget(&self.matches[self.selected].value) {
                    Ok(true) => {
                        let term = &self.pending[self.settings.trigger.len()..];
                        self.matches = self.catalog.search(term, 5);
                        self.selected = self.selected.min(self.matches.len().saturating_sub(1));
                        self.display(&se).await?;
                    }
                    Ok(false) => (),
                    Err(err) => eprintln!("Couldn’t forget favourite: {err}"),
                }
                return Ok(true);
            }
        }
        if modified {
            self.finish(&se, None).await?;
            return Ok(false);
        }
        match key {
            Keysym::Down if n > 0 => self.selected = (self.selected + 1) % n,
            Keysym::Up if n > 0 => self.selected = (self.selected + n - 1) % n,
            Keysym::Return | Keysym::KP_Enter if n > 0 => {
                self.finish(&se, Some(self.selected)).await?;
                return Ok(true);
            }
            Keysym::Escape => {
                self.finish(&se, None).await?;
                return Ok(true);
            }
            _ => {
                if key == Keysym::BackSpace {
                    self.pending.pop();
                } else if let Some(c) = ch.filter(|&c| {
                    if self.pending.len() < self.settings.trigger.len() {
                        return self.settings.trigger.ends_with(c);
                    }
                    self.pending.len() < 64
                        && (c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
                }) {
                    self.pending.push(c)
                } else {
                    self.finish(&se, None).await?;
                    return Ok(false);
                }
                self.selected = 0;
                self.matches.clear();
                if let Some(term) = self
                    .pending
                    .strip_prefix(&self.settings.trigger)
                    .filter(|t| !t.is_empty() || self.settings.trigger.len() == 2)
                {
                    self.matches = self.catalog.search(term, 5);
                    if self.matches.is_empty() {
                        self.finish(&se, None).await?;
                        return Ok(true);
                    }
                }
            }
        }
        self.display(&se).await?;
        Ok(true)
    }
    async fn candidate_clicked(
        &mut self,
        se: SignalEmitter<'_>,
        _: &ObjectServer,
        index: u32,
        _: u32,
        _: u32,
    ) -> fdo::Result<()> {
        self.finish(&se, Some(index as usize)).await
    }
    async fn reset(&mut self, se: SignalEmitter<'_>, _: &ObjectServer) -> fdo::Result<()> {
        self.clear();
        self.display(&se).await
    }
    async fn focus_in(&mut self, _: SignalEmitter<'_>, _: &ObjectServer) -> fdo::Result<()> {
        history::reload();
        if let Ok(updated) = Settings::load() {
            if updated.catalog_changed(&self.settings) {
                self.catalog = Catalog::new(&updated);
            }
            self.settings = updated;
        }
        Ok(())
    }
    async fn focus_out(&mut self, se: SignalEmitter<'_>, server: &ObjectServer) -> fdo::Result<()> {
        self.reset(se, server).await
    }
    async fn disable(&mut self, se: SignalEmitter<'_>, server: &ObjectServer) -> fdo::Result<()> {
        self.reset(se, server).await
    }
}
