use crate::settings::{Gender, Settings};
use std::collections::HashMap;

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
    s.replace(['-', '_', ' ', ':', '’', '\'', ',', '.', '\u{fe0f}'], "")
}

struct Entry {
    reaction: Reaction,
    key: String,
    aliases: Vec<String>,
    keywords: Vec<String>,
}

pub struct Catalog {
    entries: Vec<Entry>,
    pairs: HashMap<[u8; 2], Vec<usize>>,
}

fn readable(name: &str) -> String {
    match name {
        "thumbsup" => "thumbs up".into(),
        "tableflip" => "table flip".into(),
        _ => name.replace(['_', '-'], " "),
    }
}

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
        let mut keywords: HashMap<_, _> = include_str!("../assets/emoji-keywords.tsv")
            .lines()
            .filter_map(|line| {
                let (glyph, words) = line.split_once('\t')?;
                Some((
                    emojis::get(glyph)?.as_str(),
                    words.split('\t').map(fold).collect::<Vec<_>>(),
                ))
            })
            .collect();
        let mut entries = Vec::new();
        let mut add = |name: String, value: &str, aliases, keywords| {
            entries.push(Entry {
                key: fold(&name),
                reaction: Reaction {
                    name,
                    value: value.into(),
                },
                aliases,
                keywords,
            });
        };
        for (name, value) in &settings.shortcuts {
            add(name.clone(), value, vec![], vec![]);
        }
        for emoji in emojis::iter() {
            let chosen = variant(emoji, settings.gender);
            let chosen = chosen
                .skin_tones()
                .and_then(|mut tones| tones.nth(settings.skin_tone))
                .unwrap_or(chosen);
            let mut aliases: Vec<_> = emoji.shortcodes().map(fold).collect();
            if emoji.as_str() == "🤙" {
                aliases.push("hangloose".into());
            }
            add(
                emoji.name().into(),
                chosen.as_str(),
                aliases,
                keywords.remove(emoji.as_str()).unwrap_or_default(),
            );
        }
        for &(name, value) in FACES {
            add(readable(name), value, vec![], vec![]);
        }
        // Keep postings in catalog order so filtering never changes tie breaks.
        let mut pairs = HashMap::<_, Vec<usize>>::new();
        for (i, entry) in entries.iter().enumerate() {
            let value = fold(&entry.reaction.value);
            for key in [&entry.key, &value]
                .into_iter()
                .chain(&entry.aliases)
                .chain(&entry.keywords)
            {
                for pair in key.as_bytes().array_windows::<2>() {
                    let ids = pairs.entry(*pair).or_default();
                    if ids.last() != Some(&i) {
                        ids.push(i);
                    }
                }
            }
        }
        Self { entries, pairs }
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Reaction> {
        if query.is_empty() {
            return self
                .entries
                .iter()
                .take(limit)
                .map(|e| e.reaction.clone())
                .collect();
        }
        // A pasted glyph already expresses the desired gender and skin tone.
        if let Some(emoji) = emojis::get(query) {
            return vec![Reaction {
                name: emoji.name().into(),
                value: emoji.as_str().into(),
            }];
        }
        let term = fold(query);
        // Every match contains every adjacent byte pair. Start with the rarest.
        let candidates = term
            .as_bytes()
            .array_windows::<2>()
            .map(|pair| self.pairs.get(pair).map(Vec::as_slice).unwrap_or_default())
            .min_by_key(|ids| ids.len());
        match candidates {
            Some(ids) => Self::rank(ids.iter().map(|&i| &self.entries[i]), query, term, limit),
            None => Self::rank(self.entries.iter(), query, term, limit),
        }
    }

    fn rank<'a>(
        entries: impl Iterator<Item = &'a Entry>,
        query: &str,
        term: String,
        limit: usize,
    ) -> Vec<Reaction> {
        let mut exact = vec![];
        let mut prefix = vec![];
        let mut keyword = vec![];
        let mut other = vec![];
        let mut related = vec![];
        for entry in entries {
            let bucket = if entry.key == term
                || entry.reaction.value == query
                || entry.aliases.contains(&term)
            {
                &mut exact
            } else if prefix.len() >= limit {
                continue;
            } else if entry.key.starts_with(&term)
                || entry.aliases.iter().any(|key| key.starts_with(&term))
            {
                &mut prefix
            } else if entry.keywords.contains(&term) {
                &mut keyword
            } else if other.len() < limit
                && (entry.key.contains(&term)
                    || entry.aliases.iter().any(|key| key.contains(&term)))
            {
                &mut other
            } else if related.len() < limit
                && entry.keywords.iter().any(|word| word.starts_with(&term))
            {
                &mut related
            } else {
                continue;
            };
            bucket.push(&entry.reaction);
        }
        exact
            .into_iter()
            .chain(prefix)
            .chain(keyword)
            .chain(other)
            .chain(related)
            .take(limit)
            .cloned()
            .collect()
    }
}
