use crate::reactions::Reaction;
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use url::Url;

const RESULT_LIMIT: usize = 5;
static CLIENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .max_idle_connections_per_host(RESULT_LIMIT)
        .timeout_global(Some(Duration::from_secs(6)))
        .build()
        .into()
});

pub const MISSING: &str = "No KLIPY key. Return to add one.";
pub const REJECTED: &str = "Key rejected. Return to change it.";

fn media(value: &serde_json::Value) -> Option<Url> {
    let url = Url::parse(value.as_str()?).ok()?;
    (url.scheme() == "https"
        && matches!(
            url.host_str()?,
            "static.klipy.com" | "static1.klipy.com" | "static2.klipy.com"
        ))
    .then_some(url)
}

fn entry() -> keyring::Result<keyring::Entry> {
    keyring::Entry::new("gifmoji-picker", "klipy")
}

pub fn configure(remove: bool) -> Result<(), Box<dyn std::error::Error>> {
    if remove {
        return store(None);
    }
    let key = rpassword::prompt_password("KLIPY API key: ")?;
    store(Some(&key))
}

pub fn store(key: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let entry = entry()?;
    if let Some(key) = key {
        if key.trim().is_empty() {
            return Err("Empty key. Saved key unchanged.".into());
        }
        entry.set_password(key.trim())?;
    } else {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn download_gif(url: &str) -> Option<Vec<u8>> {
    // Only called for a selected, validated KLIPY result, never a preview.
    CLIENT
        .get(url)
        .config()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(20_000_000)
        .read_to_vec()
        .ok()
        .filter(|data| data.starts_with(b"GIF89a") || data.starts_with(b"GIF87a"))
}

pub fn search(query: &str) -> Result<Vec<(Reaction, Option<Url>)>, &'static str> {
    let key = match std::env::var("KLIPY_API_KEY") {
        Ok(k) if !k.trim().is_empty() => k,
        _ => entry()
            .and_then(|e| e.get_password())
            .map_err(|e| match e {
                keyring::Error::NoEntry => MISSING,
                _ => "Key store unavailable. Set KLIPY_API_KEY.",
            })?,
    };
    let mut url = Url::parse("https://api.klipy.com/api/v1").unwrap();
    url.path_segments_mut()
        .unwrap()
        .extend([key.trim(), "gifs", "search"]);
    url.query_pairs_mut().extend_pairs([
        ("page", "1"),
        ("per_page", "8"),
        ("format_filter", "gif"),
        ("q", query),
    ]);
    let bytes = CLIENT
        .get(url.as_str())
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(1_000_000).read_to_vec())
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403 | 404) => REJECTED,
            ureq::Error::StatusCode(429) => "KLIPY request limit reached",
            _ => "Couldn’t reach KLIPY. Press Enter to retry.",
        })?;
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid KLIPY response")?;
    let data = json["data"]["data"]
        .as_array()
        .ok_or("KLIPY search unavailable")?;
    let mut rows = vec![];
    for item in data.iter().take(RESULT_LIMIT) {
        let file = &item["file"];
        let gif = |size: &str| media(&file[size]["gif"]["url"]);
        let Some(link) = gif("hd").or_else(|| gif("md")).or_else(|| gif("sm")) else {
            continue;
        };
        let preview = gif("xs").or_else(|| gif("sm"));
        rows.push((
            Reaction {
                name: item["title"].as_str().unwrap_or(query).into(),
                value: link.into(),
            },
            preview,
        ));
    }
    if rows.is_empty() && !data.is_empty() {
        return Err("No supported GIFs in response");
    }
    Ok(rows)
}

pub fn preview(url: &str) -> Option<Vec<u8>> {
    // Only cache validated preview URLs, never queries, keys or full GIFs.
    static CACHE: Mutex<VecDeque<(String, Vec<u8>)>> = Mutex::new(VecDeque::new());
    if let Some((_, bytes)) = CACHE.lock().unwrap().iter().find(|(key, _)| key == url) {
        return Some(bytes.clone());
    }
    let bytes = CLIENT
        .get(url)
        .config()
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(2_000_000)
        .read_to_vec()
        .ok()
        .filter(|data| data.starts_with(b"GIF89a") || data.starts_with(b"GIF87a"))?;
    let mut cache = CACHE.lock().unwrap();
    cache.push_back((url.to_owned(), bytes.clone()));
    while cache.len() > 20 || cache.iter().map(|(_, b)| b.len()).sum::<usize>() > 8_000_000 {
        cache.pop_front();
    }
    Some(bytes)
}
