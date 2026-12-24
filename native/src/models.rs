//! Models to choose from and the pictures on their coins.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
/// Names of the built-in models on the server.
pub const BUILT_IN: [&str; 3] = [
    "deepseek-v4.1-flash",
    "mimo-v2.6-flash",
    "mimo-v2.6-flash-free",
];
/// A readable name: "z-ai/glm-5.3:free" becomes "GLM 5.3 Free".
pub fn title(model: &str) -> String {
    let Some((_, id)) = keys::custom(model) else {
        return model.into();
    };
    let mut out = String::new();
    let mut number = false;
    for w in id.rsplit('/').next().unwrap_or(id).split(['-', ':', '_']) {
        let word = match w {
            "glm" | "gpt" => w.to_uppercase(),
            "deepseek" => "DeepSeek".into(),
            "mimo" => "MiMo".into(),
            "minimax" => "MiniMax".into(),
            "longcat" => "LongCat".into(),
            _ => {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            }
        };
        // "opus-5-6" is version 5.6, and a long number is a date.
        let short = w.len() < 3 && !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
        if !out.is_empty() {
            out.push(if short && number { '.' } else { ' ' })
        }
        out += &word;
        number = short
    }
    out
}
/// Models that cannot hold a dialogue in text.
fn foreign(id: &str, zen: bool) -> bool {
    const NOT_CHAT: [&str; 20] = [
        "embed",
        "whisper",
        "image",
        "tts",
        "audio",
        "realtime",
        "-live",
        "moderation",
        "dall-e",
        "davinci",
        "babbage",
        "transcribe",
        "sora",
        "veo",
        "imagen",
        "lyria",
        "-aqa",
        "ocr",
        "rerank",
        "-guard",
    ];
    // OpenCode gives these through other protocols that Talking does not speak.
    let other = ["gpt", "gemini", "grok", "muse"];
    NOT_CHAT.iter().any(|v| id.contains(v)) || zen && other.iter().any(|v| id.contains(v))
}
fn pick(service: &keys::Service, v: &V) -> Vec<String> {
    let zen = service.kind == keys::Kind::Zen;
    let mut found: Vec<(i64, String)> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let id = s(m, "id");
            let id = id.strip_prefix("models/").unwrap_or(id);
            (m["created"].as_i64().unwrap_or(0), id.to_owned())
        })
        .filter(|(_, id)| !(zen && BUILT_IN.contains(&id.as_str())))
        .filter(|(_, id)| !foreign(&id.to_lowercase(), zen))
        .map(|(age, id)| (age, format!("{}:{id}", service.id)))
        .filter(|(_, m)| keys::custom(m).is_some())
        .collect();
    // New models first where the service tells their age.
    found.sort_by(|a, b| {
        let age = b.0.cmp(&a.0);
        if zen {
            a.1.cmp(&b.1)
        } else {
            age.then_with(|| a.1.cmp(&b.1))
        }
    });
    found.dedup();
    found.truncate(1000);
    found.into_iter().map(|v| v.1).collect()
}
/// Lists that have been received since the start.
static KNOWN: Mutex<Vec<(&str, Vec<String>)>> = Mutex::new(vec![]);
pub fn forget(service: &str) {
    KNOWN.lock().unwrap().retain(|v| v.0 != service)
}
pub fn load(service: &'static keys::Service, access: &keys::Access) -> Result<usize> {
    let found = pick(service, &direct::catalog(access)?);
    let count = found.len();
    forget(service.id);
    KNOWN.lock().unwrap().push((service.id, found));
    Ok(count)
}
pub fn list(rt: &Runtime) -> V {
    let saved: Vec<_> = keys::SERVICES.iter().filter(|v| v.saved()).collect();
    thread::scope(|scope| {
        for service in &saved {
            let known = KNOWN.lock().unwrap().iter().any(|v| v.0 == service.id);
            if !known {
                scope.spawn(move || service.access().and_then(|a| load(service, &a)));
            }
        }
    });
    let mut all: Vec<String> = MODELS.iter().map(|m| (*m).into()).collect();
    for service in saved {
        let known = KNOWN.lock().unwrap();
        all.extend(
            known
                .iter()
                .filter(|v| v.0 == service.id)
                .flat_map(|v| v.1.clone()),
        )
    }
    let current = s(&rt.lock().options, "model").to_owned();
    if !all.contains(&current) {
        all.insert(MODELS.len(), current)
    }
    json!(all
        .iter()
        .map(|m| {
            let service = keys::custom(m).map_or("OpenCode", |v| v.0.name);
            json!({"id":m,"name":title(m),"service":tr(service)})
        })
        .collect::<Vec<_>>())
}
/// The maker's own site. Its icon is loaded from there, not stored in Talking.
fn site(model: &str) -> Option<(&'static str, &'static str)> {
    const SITES: [(&str, &str); 13] = [
        ("deepseek", "https://www.deepseek.com/"),
        ("mimo", "https://mimo.mi.com/"),
        ("claude", "https://claude.com/"),
        ("glm", "https://z.ai/"),
        ("kimi", "https://www.kimi.com/"),
        ("qwen", "https://qwen.ai/"),
        ("minimax", "https://www.minimax.io/"),
        ("longcat", "https://longcat.ai/"),
        ("step", "https://www.stepfun.com/"),
        ("gpt", "https://openai.com/"),
        ("gemini", "https://gemini.google.com/"),
        ("grok", "https://x.ai/"),
        ("mistral", "https://mistral.ai/"),
    ];
    let name = model.to_lowercase();
    SITES.into_iter().find(|(k, _)| name.contains(k))
}
fn mime(b: &[u8]) -> Option<&'static str> {
    let head = String::from_utf8_lossy(&b[..b.len().min(400)]).to_lowercase();
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [0, 0, 1, 0, ..] => "image/x-icon",
        _ if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") => "image/webp",
        _ if !head.contains("<html") && head.contains("<svg") => "image/svg+xml",
        _ => return None,
    })
}
fn data(b: &[u8]) -> Option<String> {
    Some(format!("data:{};base64,{}", mime(b)?, STANDARD.encode(b)))
}
fn join(site: &str, href: &str) -> Option<String> {
    let href = href.replace("&amp;", "&");
    let host = site.trim_end_matches('/');
    Some(if href.starts_with("https://") {
        href
    } else if let Some(rest) = href.strip_prefix("//") {
        format!("https://{rest}")
    } else if href.contains(':') {
        return None;
    } else {
        format!("{host}/{}", href.trim_start_matches(['.', '/']))
    })
}
/// Icon links of a page, the large ones first.
fn icons(site: &str, page: &str) -> Vec<String> {
    let link = Regex::new(r#"(?is)<link\b[^>]*>"#).unwrap();
    let href = Regex::new(r#"(?is)\bhref\s*=\s*["']?([^"'\s>]+)"#).unwrap();
    let rel = Regex::new(r#"(?is)\brel\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).unwrap();
    let mut found = vec![];
    for m in link.find_iter(page) {
        let kind = rel
            .captures(m.as_str())
            .map(|c| c[0].to_lowercase())
            .unwrap_or_default();
        if !kind.contains("icon") || kind.contains("mask-icon") {
            continue;
        }
        if let Some(url) = href.captures(m.as_str()).and_then(|c| join(site, &c[1])) {
            found.push((!kind.contains("apple"), url))
        }
    }
    found.sort_by_key(|v| v.0);
    let mut out: Vec<_> = found.into_iter().map(|v| v.1).take(4).collect();
    out.push(format!("{}/favicon.ico", site.trim_end_matches('/')));
    out
}
fn slug(model: &str) -> String {
    model
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}
fn own(model: &str) -> PathBuf {
    home().join("models").join(slug(model))
}
/// The user's picture, then the maker's icon. Null means a coin with letters.
pub fn image(model: &str) -> V {
    if let Some(src) = fs::read(own(model)).ok().and_then(|b| data(&b)) {
        return json!({"src":src,"own":true});
    }
    let Some((name, url)) = site(model) else {
        return V::Null;
    };
    let cache = home().join("logos").join(name);
    if let Some(src) = fs::read(&cache).ok().and_then(|b| data(&b)) {
        return json!({"src":src,"own":false});
    }
    let page = direct::fetch(url, 2_000_000).unwrap_or_default();
    for link in icons(url, &String::from_utf8_lossy(&page)) {
        if let Ok(b) = direct::fetch(&link, 1_000_000) {
            if let Some(src) = data(&b) {
                let _ = save(&cache, &b);
                return json!({"src":src,"own":false});
            }
        }
    }
    V::Null
}
/// Empty data removes the user's picture.
pub fn store(model: &str, encoded: &str) -> Result<V> {
    let path = own(model);
    if encoded.is_empty() {
        if path.exists() {
            fs::remove_file(path)?
        }
        return Ok(image(model));
    }
    let b = STANDARD.decode(encoded).context("Файл повреждён")?;
    ensure!(b.len() <= 2_000_000, "Изображение до 2 МБ");
    ensure!(
        mime(&b).is_some(),
        "Подойдёт изображение .png, .jpg, .webp, .gif, .svg или .ico"
    );
    save(&path, &b)?;
    Ok(image(model))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(title("go:glm-5.3"), "GLM 5.3");
        assert_eq!(title("go:deepseek-v4-pro"), "DeepSeek V4 Pro");
        assert_eq!(title(MODELS[0]), MODELS[0]);
        assert_eq!(title("openrouter:z-ai/glm-5.3:free"), "GLM 5.3 Free");
        assert_eq!(title("anthropic:claude-opus-5-6"), "Claude Opus 5.6");
        assert_eq!(
            title("anthropic:claude-haiku-4-5-20251001"),
            "Claude Haiku 4.5 20251001"
        );
        let v = json!({"data":[{"id":"kimi-k3"},{"id":"gpt-5.6-luna"},{"id":"deepseek-v4.1-flash"},{"id":"claude-haiku-5.5"}]});
        let of = |id: &str, v: &V| pick(keys::find(id).unwrap(), v);
        assert_eq!(of("go", &v), ["go:claude-haiku-5.5", "go:kimi-k3"]);
        let v = json!({"data":[{"id":"gpt-old","created":1},{"id":"gpt-new","created":2},{"id":"gpt-image-2","created":3},{"id":"text-embedding-3"}]});
        assert_eq!(of("openai", &v), ["openai:gpt-new", "openai:gpt-old"]);
        let v = json!({"data":[{"id":"models/gemini-3.8-flash"}]});
        assert_eq!(of("google", &v), ["google:gemini-3.8-flash"]);
        assert_eq!(site("DeepSeek V4.1 Flash").unwrap().0, "deepseek");
        assert!(site("go:unknown").is_none());
    }
    #[test]
    fn links() {
        let page = r#"<link rel="stylesheet" href="/a.css"><link rel=icon href=/f.ico><LINK href="//cdn.x/t.png" rel='apple-touch-icon'><link rel="mask-icon" href="m.svg"><link rel="icon" href="data:image/png;base64,AA">"#;
        assert_eq!(
            icons("https://a.b/", page),
            [
                "https://cdn.x/t.png",
                "https://a.b/f.ico",
                "https://a.b/favicon.ico"
            ]
        );
        assert_eq!(mime(b"\0\0\x01\0"), Some("image/x-icon"));
        assert_eq!(mime(b"<html><svg>"), None);
    }
}
