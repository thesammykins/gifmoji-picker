use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub excluded_apps: Vec<String>,
    pub hotkey: String,
    pub trigger: String,
    pub skin_tone: usize,
    pub shortcuts: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "ctrl+shift+space".into(),
            excluded_apps: [
                "Discord",
                "DiscordCanary",
                "DiscordPTB",
                "com.discordapp.Discord",
                "com.hnc.Discord",
            ]
            .map(String::from)
            .into(),
            trigger: ":".into(),
            skin_tone: 0,
            shortcuts: BTreeMap::new(),
        }
    }
}

pub fn path() -> io::Result<PathBuf> {
    Ok(ProjectDirs::from("", "", "Shrug")
        .ok_or_else(|| io::Error::other("No config directory"))?
        .config_dir()
        .join("settings.json"))
}

impl Settings {
    pub fn load() -> io::Result<Self> {
        let file = path()?;
        if !file.try_exists()? {
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(&file, serde_json::to_vec_pretty(&Self::default())?)?;
        }
        let s: Self = serde_json::from_slice(&fs::read(file)?)?;
        if s.skin_tone > 5
            || !(1..=2).contains(&s.trigger.len())
            || !s
                .trigger
                .bytes()
                .all(|c| c.is_ascii_punctuation() && c == s.trigger.as_bytes()[0])
            || s.excluded_apps.iter().any(|v| v.trim().is_empty())
            || s.shortcuts
                .iter()
                .any(|(n, v)| n.is_empty() || v.is_empty())
        {
            return Err(io::Error::other(
                "Invalid trigger, skin tone, exclusion or shortcut",
            ));
        }
        Ok(s)
    }

    pub fn permits_foreground(&self) -> bool {
        let Ok(win) = active_win_pos_rs::get_active_window() else {
            return false;
        };
        let app = win.app_name.trim();
        let exe = win
            .process_path
            .file_name()
            .and_then(|p| p.to_str())
            .unwrap_or("");
        fn normalize(name: &str) -> String {
            let lower = name.trim().to_lowercase();
            lower
                .strip_suffix(".exe")
                .or_else(|| lower.strip_suffix(".app"))
                .unwrap_or(&lower)
                .replace(' ', "")
        }
        let names = [normalize(app), normalize(exe)];
        names.iter().any(|n| !n.is_empty())
            && !names.iter().any(|n| n == "shrug")
            && !self
                .excluded_apps
                .iter()
                .any(|n| names.contains(&normalize(n)))
    }
}
