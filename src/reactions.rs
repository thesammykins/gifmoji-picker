use crate::settings::Settings;

const FACES: &[(&str, &str)] = &[
    ("shrug", r"¯\_(ツ)_/¯"),
    ("shrug-ascii", r"\_(' ' )_/"),
    ("wave", "(•◡•)ノ"),
    ("wave-ascii", "o/"),
    ("thumbsup", "(•̀ᴗ•́)و"),
    ("smile", ":-)"),
    ("smile-happy", "(＾▽＾)"),
    ("heart", "<3"),
    ("wink", ";)"),
    ("cry", ";_;"),
    ("laugh", ":D"),
    ("tableflip", "(╯°□°)╯︵ ┻━┻"),
    ("unflip", "┬─┬ ノ( ゜-゜ノ)"),
    ("lenny", "( ͡° ͜ʖ ͡°)"),
    ("disapprove", "ಠ_ಠ"),
    ("hug", "(づ｡◕‿‿◕｡)づ"),
    ("happy", "^_^"),
    ("sad", ":("),
    ("surprise", ":O"),
    ("tongue", ":P"),
    ("cool", "B-)"),
    ("confused", ":/"),
    ("dead", "x_x"),
    ("cat", ":3"),
    ("grin", "XD"),
    ("cheer", r"\o/"),
    ("bear", "ʕ•ᴥ•ʔ"),
    ("blush", "(⁄ ⁄•⁄ω⁄•⁄ ⁄)"),
    ("dance", "♪┏(・o･)┛♪"),
    ("angry", "(ง'̀-'́)ง"),
    ("joy", "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧"),
    ("arrow", "→"),
    ("left-arrow", "←"),
    ("check", "✓"),
    ("star", "★"),
    ("infinity", "∞"),
    ("degree", "°"),
    ("plus-minus", "±"),
    ("copyright", "©"),
    ("trademark", "™"),
    ("not-equal", "≠"),
    ("pi", "π"),
];

#[derive(Clone)]
pub struct Reaction {
    pub name: String,
    pub value: String,
}

fn fold(s: &str) -> String {
    let s = s.to_lowercase();
    if s.starts_with('-') {
        return s;
    }
    s.replace(['-', '_', ' '], "")
}

pub fn search(query: &str, settings: &Settings) -> Vec<Reaction> {
    let term = fold(query);
    let mut found = Vec::new();
    let mut add = |name: &str, value: &str, keywords: &str| {
        let key = fold(name);
        let rank = if key == term || query == value {
            0
        } else if key.starts_with(&term) {
            1
        } else if key.contains(&term) || fold(keywords).contains(&term) {
            2
        } else {
            return;
        };
        found.push((
            rank,
            Reaction {
                name: name.into(),
                value: value.into(),
            },
        ));
    };
    for (name, value) in &settings.shortcuts {
        add(name, value, "")
    }
    for emoji in emojis::iter() {
        let alias = emoji
            .shortcodes()
            .find(|a| fold(a).starts_with(&term))
            .or_else(|| emoji.shortcode())
            .unwrap_or(emoji.name());
        let chosen = emoji
            .skin_tones()
            .and_then(|mut tones| tones.nth(settings.skin_tone))
            .unwrap_or(emoji);
        add(alias, chosen.as_str(), emoji.name());
    }
    for &(name, value) in FACES {
        add(name, value, "")
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, reaction)| reaction).collect()
}
