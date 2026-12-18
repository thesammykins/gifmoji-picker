use crate::settings::{Gender, Settings};
use std::collections::{BTreeMap, HashMap};

pub mod history;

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
    face: bool,
    key: String,
    aliases: Vec<String>,
    shortcode_count: usize,
    keywords: Vec<String>,
}

pub struct Catalog {
    entries: Vec<Entry>,
    pairs: HashMap<[u8; 2], Vec<usize>>,
    tones: BTreeMap<String, Vec<&'static emojis::Emoji>>,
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
        let mut alternate = HashMap::new();
        for line in include_str!("../assets/emoji-aliases.tsv").lines() {
            if let Some((glyph, names)) = line.split_once('\t') {
                alternate.insert(glyph, names);
            }
        }
        let mut tones = BTreeMap::<_, Vec<_>>::new();
        let mut entries = Vec::new();
        let mut add = |name: String, value: &str, aliases, shortcode_count, keywords, face| {
            entries.push(Entry {
                key: fold(&name),
                face,
                reaction: Reaction {
                    name,
                    value: value.into(),
                },
                aliases,
                shortcode_count,
                keywords,
            });
        };
        for (name, value) in &settings.shortcuts {
            add(name.clone(), value, vec![], 0, vec![], false);
        }
        for emoji in emojis::iter() {
            let chosen = variant(emoji, settings.gender);
            let chosen = chosen
                .skin_tones()
                .and_then(|mut tones| tones.nth(settings.skin_tone))
                .unwrap_or(chosen);
            let mut aliases: Vec<_> = emoji.shortcodes().map(fold).collect();
            let shortcode_count = aliases.len();
            if let Some(names) = alternate.get(emoji.as_str()) {
                aliases.extend(names.split('\t').map(fold));
            }
            if emoji.as_str() == "🤙" {
                aliases.push("hangloose".into());
                aliases.push("shaka".into());
            }
            // Explicit variants should not fill the ordinary result list with five copies.
            if let Some(variants) = emoji.skin_tones() {
                for (i, toned) in variants.enumerate().skip(1) {
                    let mut names = vec![fold(toned.name())];
                    if let Some(extra) = alternate.get(toned.as_str()) {
                        names.extend(extra.split('\t').map(fold));
                    }
                    if i <= 5 {
                        names.extend(aliases.iter().map(|alias| format!("{alias}tone{i}")));
                        if let Some((_, tone)) = toned.name().rsplit_once(": ") {
                            let tone = fold(tone);
                            names.extend(aliases.iter().map(|alias| format!("{alias}{tone}")));
                        }
                    }
                    // Different shortcode lists can assign the same name to different glyphs.
                    names.sort_unstable();
                    names.dedup();
                    for name in names {
                        tones.entry(name).or_default().push(toned);
                    }
                }
            }
            add(
                emoji.name().into(),
                chosen.as_str(),
                aliases,
                shortcode_count,
                keywords.remove(emoji.as_str()).unwrap_or_default(),
                false,
            );
        }
        for &(name, value) in FACES {
            add(readable(name), value, vec![], 0, vec![], true);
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
        Self {
            entries,
            pairs,
            tones,
        }
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Reaction> {
        if query.is_empty() {
            let mut rows = history::favourites(limit);
            let favourites = rows.len();
            for entry in &self.entries {
                if rows.len() == limit {
                    break;
                }
                if !rows[..favourites]
                    .iter()
                    .any(|r| r.value == entry.reaction.value)
                {
                    rows.push(entry.reaction.clone());
                }
            }
            return rows;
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
        let mut results = match candidates {
            Some(ids) => Self::rank(ids.iter().map(|&i| &self.entries[i]), query, &term, limit),
            None => Self::rank(self.entries.iter(), query, &term, limit),
        };
        if results.is_empty() && !term.is_empty() {
            let variants = self
                .tones
                .range(term.clone()..)
                .take_while(|(name, _)| name.starts_with(&term))
                .flat_map(|(_, choices)| choices);
            for emoji in variants {
                if results.len() == limit {
                    break;
                }
                if !results.iter().any(|r| r.value == emoji.as_str()) {
                    results.push(Reaction {
                        name: emoji.name().into(),
                        value: emoji.as_str().into(),
                    });
                }
            }
        }
        results
    }

    fn rank<'a>(
        entries: impl Iterator<Item = &'a Entry>,
        query: &str,
        term: &str,
        limit: usize,
    ) -> Vec<Reaction> {
        // Inline only displays four or five rows. Rank the same shortlist everywhere.
        const SHORTLIST: usize = 10;
        let scan = limit.max(SHORTLIST);
        let mut exact = vec![];
        let mut alternate = vec![];
        let mut prefix = vec![];
        let mut keyword = vec![];
        let mut other = vec![];
        let mut related = vec![];
        for entry in entries {
            let bucket = if entry.key == term || entry.reaction.value == query {
                &mut exact
            } else if let Some(index) = entry.aliases.iter().position(|alias| alias == term) {
                // An imported alias must not take over an existing shortcode.
                if index < entry.shortcode_count {
                    &mut exact
                } else {
                    &mut alternate
                }
            } else if prefix.len() >= scan {
                continue;
            } else if entry.key.starts_with(term)
                || entry.aliases.iter().any(|key| key.starts_with(term))
            {
                &mut prefix
            } else if entry.keywords.iter().any(|word| word == term) {
                &mut keyword
            } else if other.len() < scan
                && (entry.key.contains(term) || entry.aliases.iter().any(|key| key.contains(term)))
            {
                &mut other
            } else if related.len() < scan
                && entry.keywords.iter().any(|word| word.starts_with(term))
            {
                &mut related
            } else {
                continue;
            };
            bucket.push(entry);
        }
        // A lowercase country alias like `jo` can also start a primary shortcode
        // like `joy`. Keep the flag one arrow away; `JO` still asks for it first.
        if query.len() == 2
            && query.bytes().all(|b| b.is_ascii_lowercase())
            && let [flag] = alternate.as_mut_slice()
            && flag.reaction.name.starts_with("flag: ")
            && let Some(first) = prefix.first_mut()
            && !first.reaction.name.starts_with("flag: ")
            && first.aliases[..first.shortcode_count]
                .iter()
                .any(|alias| alias.starts_with(term))
        {
            std::mem::swap(flag, first);
        }
        let mut matches = exact
            .into_iter()
            .chain(alternate)
            .chain(prefix)
            .chain(keyword)
            .chain(other)
            .chain(related);
        let mut first: Vec<_> = matches.by_ref().take(SHORTLIST).collect();
        history::promote(&mut first, term, query);
        first
            .into_iter()
            .chain(matches)
            .take(limit)
            .map(|e| e.reaction.clone())
            .collect()
    }
}
