use crate::reactions::Reaction;
use std::time::Duration;
use url::Url;

pub type Results = Result<Vec<(Reaction, Option<Vec<u8>>)>, &'static str>;

fn media(value: &serde_json::Value) -> Option<Url> {
    let url = Url::parse(value.as_str()?).ok()?;
    (url.scheme() == "https"
        && matches!(
            url.host_str()?,
            "static.klipy.com" | "static1.klipy.com" | "static2.klipy.com"
        ))
    .then_some(url)
}

pub fn search(query: &str) -> Results {
    let key = std::env::var("KLIPY_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .ok_or("Set KLIPY_API_KEY to search GIFs")?;
    let mut url = Url::parse("https://api.klipy.com/api/v1").unwrap();
    url.path_segments_mut()
        .unwrap()
        .extend([key.trim(), "gifs", "search"]);
    url.query_pairs_mut()
        .extend_pairs([("page", "1"), ("per_page", "5"), ("q", query)]);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(6)))
        .build()
        .into();
    let bytes = agent
        .get(url.as_str())
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(1_000_000).read_to_vec())
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => "KLIPY rejected this key",
            ureq::Error::StatusCode(429) => "KLIPY request limit reached",
            _ => "Couldn’t reach KLIPY. Press Enter to retry.",
        })?;
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid KLIPY response")?;
    let data = json["data"]["data"]
        .as_array()
        .ok_or("KLIPY search unavailable")?;
    let mut rows = vec![];
    for item in data.iter().take(5) {
        let file = &item["file"];
        let gif = |size: &str| media(&file[size]["gif"]["url"]);
        let Some(link) = gif("hd").or_else(|| gif("md")).or_else(|| gif("sm")) else {
            continue;
        };
        let preview = gif("xs").or_else(|| gif("sm")).and_then(|url| {
            agent
                .get(url.as_str())
                .call()
                .ok()?
                .body_mut()
                .with_config()
                .limit(2_000_000)
                .read_to_vec()
                .ok()
        });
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
