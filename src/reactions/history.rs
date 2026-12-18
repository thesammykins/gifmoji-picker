use super::{FACES, Reaction, readable};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File},
    io,
    path::Path,
    sync::RwLock,
    time::SystemTime,
};

const CAPACITY: usize = 64;
const HALF_LIFE: f64 = 14. * 86400.;

#[derive(Serialize, Deserialize)]
struct Pick {
    value: String,
    score: f64,
    last: u64,
}

impl Pick {
    fn weight(&self, now: u64) -> f64 {
        self.score * (-(now.saturating_sub(self.last) as f64) / HALF_LIFE).exp2()
    }
}

// The native inline panel and standalone picker have independent catalogues.
static PICKS: RwLock<Vec<Pick>> = RwLock::new(Vec::new());

fn now() -> u64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs()
}

fn builtin(value: &str) -> Option<&'static str> {
    emojis::get(value).map(|e| e.name()).or_else(|| {
        FACES
            .iter()
            .find(|(_, face)| *face == value)
            .map(|(name, _)| *name)
    })
}

fn read(path: &Path, now: u64) -> io::Result<Vec<Pick>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut picks: Vec<Pick> = serde_json::from_slice(&bytes).unwrap_or_default();
    let mut seen = HashSet::new();
    picks.retain(|p| {
        p.last <= now
            && p.score <= 6.
            && p.weight(now) >= 0.25
            && builtin(&p.value).is_some()
            && seen.insert(p.value.clone())
    });
    sort(&mut picks, now);
    picks.truncate(CAPACITY);
    Ok(picks)
}

fn sort(picks: &mut [Pick], now: u64) {
    picks.sort_by(|x, y| {
        y.weight(now)
            .total_cmp(&x.weight(now))
            .then_with(|| y.last.cmp(&x.last))
    });
}

pub fn reload() {
    if let Ok(path) = crate::settings::path()
        && let Ok(picks) = read(&path.with_file_name("usage.json"), now())
    {
        *PICKS.write().unwrap() = picks;
    }
}

pub fn record(value: &str) {
    // Never persist typed queries, arbitrary shortcut expansions or GIF URLs.
    if builtin(value).is_some()
        && let Err(error) = save(value)
    {
        eprintln!("Couldn’t save reaction usage: {error}");
    }
}

pub fn has_history() -> bool {
    !PICKS.read().unwrap().is_empty()
}

pub fn forget(value: &str) -> io::Result<bool> {
    if !PICKS.read().unwrap().iter().any(|p| p.value == value) {
        return Ok(false);
    }
    update(|picks, _| picks.retain(|p| p.value != value))?;
    Ok(true)
}

pub fn reset() -> io::Result<()> {
    update(|picks, _| picks.clear())
}

fn update(change: impl FnOnce(&mut Vec<Pick>, u64)) -> io::Result<()> {
    let path = crate::settings::path()?.with_file_name("usage.json");
    let dir = path.parent().unwrap();
    // IBus and the picker can commit independently. Merge under the same lock.
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("usage.lock"))?;
    lock.lock()?;
    let now = now();
    let mut picks = read(&path, now)?;
    change(&mut picks, now);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(tmp.as_file_mut(), &picks)?;
    tmp.persist(path)?;
    *PICKS.write().unwrap() = picks;
    Ok(())
}

fn save(value: &str) -> io::Result<()> {
    update(|picks, now| {
        if let Some(pick) = picks.iter_mut().find(|p| p.value == value) {
            pick.score = (pick.weight(now) + 1.).min(6.);
            pick.last = now;
        } else {
            picks.truncate(CAPACITY - 1);
            picks.push(Pick {
                value: value.into(),
                score: 1.,
                last: now,
            });
        }
        sort(picks, now);
    })
}

pub(super) fn favourites(limit: usize) -> Vec<Reaction> {
    let now = now();
    PICKS
        .read()
        .unwrap()
        .iter()
        .take(limit)
        .take_while(|p| p.weight(now) >= 1.5)
        .map(|p| Reaction {
            name: readable(builtin(&p.value).unwrap()),
            value: p.value.clone(),
        })
        .collect()
}

pub(super) fn promote(rows: &mut [&super::Entry], term: &str, query: &str) {
    let picks = PICKS.read().unwrap();
    if term.chars().nth(1).is_none() || picks.first().is_none_or(|p| p.score < 1.5) {
        return;
    }
    let now = now();
    let mut order = Vec::with_capacity(rows.len());
    for (index, &entry) in rows.iter().enumerate() {
        let value = &entry.reaction.value;
        let protected = value == query
            || entry.aliases[..entry.shortcode_count]
                .iter()
                .any(|a| a == term)
            || (entry.key == term && !entry.face);
        let score = picks
            .iter()
            .find(|p| &p.value == value)
            .map_or(0., |p| p.weight(now));
        let lift = if protected
            || score < 1.5
            || !(entry.key.starts_with(term)
                || entry
                    .aliases
                    .iter()
                    .chain(&entry.keywords)
                    .any(|a| a.starts_with(term)))
        {
            0
        } else if score >= 3.5 {
            5
        } else if score >= 2.5 {
            4
        } else {
            3
        };
        order.push((
            !protected,
            index.saturating_sub(lift),
            if lift == 0 { 0. } else { score },
            entry,
        ));
    }
    if order.iter().all(|row| row.2 == 0.) {
        return;
    }
    order.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then_with(|| b.2.total_cmp(&a.2))
    });
    for (slot, (_, _, _, entry)) in rows.iter_mut().zip(order) {
        *slot = entry;
    }
}
