use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

const OLD_DEFAULTS: [&str; 5] = [
    "Discord",
    "DiscordCanary",
    "DiscordPTB",
    "com.discordapp.Discord",
    "com.hnc.Discord",
];

pub fn identity(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    let id = lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".app"))
        .unwrap_or(&lower)
        .replace(' ', "");
    match id.as_str() {
        "discordcanary" | "discordptb" | "com.discordapp.discord" | "com.hnc.discord" => {
            "discord".into()
        }
        "com.slack.slack" | "com.tinyspeck.slackmacgap" => "slack".into(),
        _ => id,
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Gender {
    Neutral,
    Female,
    Male,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GifPosition {
    AfterBestMatch,
    AfterThree,
    Last,
}

impl GifPosition {
    pub fn index(self, matches: usize) -> usize {
        match self {
            Self::AfterBestMatch => matches.min(1),
            Self::AfterThree => matches.min(3),
            Self::Last => matches,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[cfg(target_os = "macos")]
    pub setup: Setup,
    pub theme: Theme,
    pub inline: bool,
    pub excluded_apps: Vec<String>,
    pub hotkey: String,
    pub forget_hotkey: String,
    pub trigger: String,
    pub gif_position: GifPosition,
    pub mixed_gifs: bool,
    pub mixed_position: GifPosition,
    pub gender: Gender,
    pub skin_tone: usize,
    pub shortcuts: BTreeMap<String, String>,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Setup {
    Welcome,
    #[serde(alias = "Input")]
    Finished,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            setup: Setup::Welcome,
            theme: Theme::System,
            inline: true,
            hotkey: "ctrl+shift+space".into(),
            forget_hotkey: "shift+backspace".into(),
            excluded_apps: vec!["Discord".into(), "Slack".into()],
            trigger: ":".into(),
            gif_position: GifPosition::AfterBestMatch,
            mixed_gifs: false,
            mixed_position: GifPosition::AfterThree,
            gender: Gender::Neutral,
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

pub fn chord(key: &str, ctrl: bool, logo: bool, alt: bool, shift: bool) -> String {
    let mut result = String::new();
    for (held, label) in [
        (ctrl, "ctrl+"),
        (logo, "super+"),
        (alt, "alt+"),
        (shift, "shift+"),
    ] {
        if held {
            result.push_str(label);
        }
    }
    result.push_str(&key.to_ascii_lowercase());
    result
}

pub fn valid_forget_chord(value: &str) -> bool {
    let Some((mods, key)) = value.rsplit_once('+') else {
        return false;
    };
    let held = |name| mods.split('+').any(|m| m == name);
    (matches!(key, "backspace" | "delete")
        || (mods != "shift"
            && (key == "space" || key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric())))
        && chord(key, held("ctrl"), held("super"), held("alt"), held("shift")) == value
}

impl Settings {
    pub fn catalog_changed(&self, previous: &Self) -> bool {
        self.gender != previous.gender
            || self.skin_tone != previous.skin_tone
            || self.shortcuts != previous.shortcuts
    }

    pub fn save(&self) -> io::Result<()> {
        self.validate()?;
        let file = path()?;
        let dir = file.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(tmp.as_file_mut(), self)?;
        tmp.persist(file)?;
        Ok(())
    }

    pub fn set_excluded(&mut self, name: &str, exclude: bool) -> io::Result<()> {
        let mut current = Self::load()?;
        let id = identity(name);
        if id.is_empty() || id == "shrug" {
            return Err(io::Error::other("Invalid app"));
        }
        current.excluded_apps.retain(|n| identity(n) != id);
        if exclude {
            current.excluded_apps.push(name.trim().to_owned());
        }
        current.save()?;
        self.excluded_apps = current.excluded_apps;
        Ok(())
    }

    pub fn load() -> io::Result<Self> {
        let file = path()?;
        if !file.try_exists()? {
            let s = Self::default();
            s.save()?;
            return Ok(s);
        }
        let mut s: Self = serde_json::from_slice(&fs::read(file)?)?;
        s.validate()?;
        if s.excluded_apps == OLD_DEFAULTS {
            s.excluded_apps = Self::default().excluded_apps;
            s.save()?;
        }
        let mut seen = std::collections::HashSet::new();
        s.excluded_apps.retain(|n| seen.insert(identity(n)));
        Ok(s)
    }

    fn validate(&self) -> io::Result<()> {
        let s = self;
        if !valid_forget_chord(&s.forget_hotkey) || s.hotkey == s.forget_hotkey {
            return Err(io::Error::other("Invalid or conflicting forget shortcut"));
        }
        if s.gif_position == GifPosition::AfterThree || s.mixed_position == GifPosition::Last {
            return Err(io::Error::other("Invalid GIF position"));
        }
        if s.skin_tone > 5
            || !(1..=2).contains(&s.trigger.len())
            || !s
                .trigger
                .bytes()
                .all(|c| c.is_ascii_punctuation() && c == s.trigger.as_bytes()[0])
            || s.excluded_apps.iter().any(|v| identity(v).is_empty())
            || s.shortcuts
                .iter()
                .any(|(n, v)| n.is_empty() || v.is_empty())
        {
            return Err(io::Error::other(
                "Invalid trigger, skin tone, exclusion or shortcut",
            ));
        }
        Ok(())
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
        self.permits(app, exe)
    }

    pub fn permits(&self, app: &str, exe: &str) -> bool {
        let names = [identity(app), identity(exe)];
        names.iter().any(|n| !n.is_empty())
            && !names.iter().any(|n| n == "shrug")
            && !self
                .excluded_apps
                .iter()
                .any(|n| names.contains(&identity(n)))
    }
}
