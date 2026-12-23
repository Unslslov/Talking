//! Models to choose from and the pictures on their coins.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
const LIST: &str = "https://opencode.ai/zen/go/v1/models";
/// Models outside the built-in three are named "go:<id>" and need the key.
pub fn custom(model: &str) -> Option<&str> {
    model.strip_prefix("go:").filter(|id| {
        (1..=80).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    })
}
pub fn title(model: &str) -> String {
    let Some(id) = custom(model) else {
        return model.into();
    };
    id.split('-')
        .map(|w| match w {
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
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// These answer through other protocols that Talking does not speak.
fn foreign(id: &str) -> bool {
    ["gpt", "gemini", "grok", "muse", "embed", "whisper", "image"]
        .iter()
        .any(|v| id.contains(v))
}
fn pick(v: &V) -> Vec<String> {
    let known = ["deepseek-v4.1-flash", "mimo-v2.6-flash"];
    let mut out: Vec<String> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| s(m, "id").to_owned())
        .filter(|id| !known.contains(&id.as_str()) && !foreign(id))
        .map(|id| format!("go:{id}"))
        .filter(|m| custom(m).is_some())
        .collect();
    out.sort();
    out.dedup();
    out.truncate(40);
    out
}
pub fn list(rt: &Runtime) -> V {
    static EXTRA: Mutex<Vec<String>> = Mutex::new(vec![]);
    if direct::ready() && EXTRA.lock().unwrap().is_empty() {
        let found = direct::fetch(LIST, 1_000_000)
            .ok()
            .and_then(|b| serde_json::from_slice::<V>(&b).ok());
        if let Some(v) = found {
            *EXTRA.lock().unwrap() = pick(&v)
        }
    }
    let mut all: Vec<String> = MODELS.iter().map(|m| (*m).into()).collect();
    if direct::ready() {
        all.extend(EXTRA.lock().unwrap().iter().cloned())
    }
    let current = s(&rt.lock().options, "model").to_owned();
    if !all.contains(&current) {
        all.push(current)
    }
    json!(all
        .iter()
        .map(|m| json!({"id":m,"name":title(m)}))
        .collect::<Vec<_>>())
}
/// The maker's own site. Its icon is loaded from there, not stored in Talking.
fn site(model: &str) -> Option<(&'static str, &'static str)> {
    const SITES: [(&str, &str); 9] = [
        ("deepseek", "https://www.deepseek.com/"),
        ("mimo", "https://mimo.mi.com/"),
        ("claude", "https://claude.com/"),
        ("glm", "https://z.ai/"),
        ("kimi", "https://www.kimi.com/"),
        ("qwen", "https://qwen.ai/"),
        ("minimax", "https://www.minimax.io/"),
        ("longcat", "https://longcat.ai/"),
        ("step", "https://www.stepfun.com/"),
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
        for bad in ["go:", "go:a/b", "go:a b", "glm"] {
            assert!(custom(bad).is_none())
        }
        let v = json!({"data":[{"id":"kimi-k3"},{"id":"gpt-5.6-luna"},{"id":"deepseek-v4.1-flash"},{"id":"claude-haiku-5.5"}]});
        assert_eq!(pick(&v), ["go:claude-haiku-5.5", "go:kimi-k3"]);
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
