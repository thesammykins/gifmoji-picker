use crate::settings::{Gender, Settings};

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

struct Entry {
    reaction: Reaction,
    key: String,
    aliases: Vec<(&'static str, String)>,
    keywords: String,
}

pub struct Catalog(Vec<Entry>);

fn variant(emoji: &'static emojis::Emoji, gender: Gender) -> &'static emojis::Emoji {
    if gender == Gender::Neutral || emoji.group() != emojis::Group::PeopleAndBody {
        return emoji;
    }
    let female = gender == Gender::Female;
    let value = emoji.as_str();
    let candidate = match value {
        "🧒" => if female { "👧" } else { "👦" }.into(),
        "🧓" => if female { "👵" } else { "👴" }.into(),
        "🫅" => if female { "👸" } else { "🤴" }.into(),
        "🫄" => if female { "🤰" } else { "🫃" }.into(),
        _ if value.starts_with('🧑') && !value.contains('🤝') => {
            value.replacen('🧑', if female { "👩" } else { "👨" }, 1)
        }
        _ => {
            let base = value.trim_end_matches("\u{200d}➡️");
            let symbol = if female { "♀️" } else { "♂️" };
            format!("{base}\u{200d}{symbol}{}", &value[base.len()..])
        }
    };
    emojis::get(&candidate).unwrap_or(emoji)
}

impl Catalog {
    pub fn new(settings: &Settings) -> Self {
        let mut entries = Vec::new();
        let mut add = |name: &str, value: &str, aliases, keywords: &str| {
            entries.push(Entry {
                reaction: Reaction {
                    name: name.into(),
                    value: value.into(),
                },
                key: fold(name),
                aliases,
                keywords: fold(keywords),
            });
        };
        for (name, value) in &settings.shortcuts {
            add(name, value, vec![], "");
        }
        for emoji in emojis::iter() {
            let chosen = variant(emoji, settings.gender);
            let chosen = chosen
                .skin_tones()
                .and_then(|mut tones| tones.nth(settings.skin_tone))
                .unwrap_or(chosen);
            let aliases = emoji.shortcodes().skip(1).map(|a| (a, fold(a))).collect();
            add(
                emoji.shortcode().unwrap_or(emoji.name()),
                chosen.as_str(),
                aliases,
                emoji.name(),
            );
        }
        for &(name, value) in FACES {
            add(name, value, vec![], "");
        }
        Self(entries)
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Reaction> {
        if query.is_empty() {
            return self
                .0
                .iter()
                .take(limit)
                .map(|e| e.reaction.clone())
                .collect();
        }
        let term = fold(query);
        let mut exact = vec![];
        let mut prefix = vec![];
        let mut other = vec![];
        for entry in &self.0 {
            let (bucket, name) = if entry.key == term || entry.reaction.value == query {
                (&mut exact, entry.reaction.name.as_str())
            } else if let Some((alias, _)) = entry.aliases.iter().find(|(_, key)| *key == term) {
                (&mut exact, *alias)
            } else if prefix.len() >= limit {
                continue;
            } else if entry.key.starts_with(&term) {
                (&mut prefix, entry.reaction.name.as_str())
            } else if let Some((alias, _)) =
                entry.aliases.iter().find(|(_, key)| key.starts_with(&term))
            {
                (&mut prefix, *alias)
            } else if other.len() < limit
                && (entry.key.contains(&term) || entry.keywords.contains(&term))
            {
                (&mut other, entry.reaction.name.as_str())
            } else {
                continue;
            };
            bucket.push((name, &entry.reaction.value));
        }
        exact
            .into_iter()
            .chain(prefix)
            .chain(other)
            .take(limit)
            .map(|(name, value)| Reaction {
                name: name.into(),
                value: value.clone(),
            })
            .collect()
    }
}
