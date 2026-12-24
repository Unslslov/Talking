//! Services that run models, their addresses and keys. A key is sent only to
//! the service it was saved for.
use super::*;
use std::net::IpAddr;
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::*,
};
/// What a service expects besides the common part of a request.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// OpenCode: two protocols behind one key.
    Zen,
    /// Reasoning is turned off with "thinking".
    Thinking,
    /// Reasoning is limited with "reasoning_effort".
    Effort,
    /// Reasoning is limited with "reasoning".
    Router,
    Plain,
    /// The protocol of Anthropic.
    Claude,
}
pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub base: &'static str,
    pub kind: Kind,
}
const fn service(id: &'static str, name: &'static str, base: &'static str, kind: Kind) -> Service {
    Service {
        id,
        name,
        base,
        kind,
    }
}
pub const SERVICES: [Service; 10] = [
    service("go", "OpenCode", "https://opencode.ai/zen/go/v1", Kind::Zen),
    service(
        "openai",
        "OpenAI",
        "https://api.openai.com/v1",
        Kind::Effort,
    ),
    service(
        "anthropic",
        "Anthropic",
        "https://api.anthropic.com/v1",
        Kind::Claude,
    ),
    service(
        "google",
        "Google Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
        Kind::Effort,
    ),
    service(
        "deepseek",
        "DeepSeek",
        "https://api.deepseek.com",
        Kind::Thinking,
    ),
    service(
        "openrouter",
        "OpenRouter",
        "https://openrouter.ai/api/v1",
        Kind::Router,
    ),
    service("xai", "xAI", "https://api.x.ai/v1", Kind::Plain),
    service(
        "groq",
        "Groq",
        "https://api.groq.com/openai/v1",
        Kind::Plain,
    ),
    service(
        "mistral",
        "Mistral",
        "https://api.mistral.ai/v1",
        Kind::Plain,
    ),
    // Any other server with the protocol of OpenAI, for example Ollama.
    service("own", "Свой сервер", "", Kind::Thinking),
];
pub fn find(id: &str) -> Result<&'static Service> {
    SERVICES
        .iter()
        .find(|v| v.id == id)
        .context("Неизвестный сервис")
}
/// Models outside the built-in three are named "<service>:<id>".
pub fn custom(model: &str) -> Option<(&'static Service, &str)> {
    let (service, id) = model.split_once(':')?;
    let service = find(service).ok()?;
    let more: &[u8] = if service.kind == Kind::Zen {
        b"-._"
    } else {
        b"-._/:@+~"
    };
    let good = (1..=160).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || more.contains(&b));
    good.then_some((service, id))
}
/// Windows encrypts the key for the current user.
fn protect(data: &[u8], seal: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if seal {
            CryptProtectData(
                &input,
                windows::core::PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )?
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )?
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(v)
    }
}
/// Where to send requests and with which key.
#[derive(Clone)]
pub struct Access {
    pub base: String,
    pub key: String,
    pub kind: Kind,
}
impl Service {
    fn file(&self) -> PathBuf {
        home().join(match self.kind {
            Kind::Zen => "key.bin".into(),
            _ => format!("key-{}.bin", self.id),
        })
    }
    pub fn saved(&self) -> bool {
        self.file().is_file()
    }
    pub fn access(&self) -> Result<Access> {
        ensure!(
            self.saved(),
            "Сохрани ключ {} в разделе «Подключения»",
            tr(self.name)
        );
        let text = String::from_utf8(
            protect(&fs::read(self.file())?, false).context("Введи ключ заново")?,
        )?;
        // The address of the user's own server is kept with its key.
        let (base, key) = match text.split_once('\n') {
            Some((base, key)) => (base.to_owned(), key.to_owned()),
            None => (self.base.to_owned(), text),
        };
        Ok(Access {
            base,
            key,
            kind: self.kind,
        })
    }
}
/// The key of OpenCode, which the built-in models use.
pub fn ready() -> bool {
    SERVICES[0].saved()
}
pub fn any() -> bool {
    SERVICES.iter().any(Service::saved)
}
pub fn state() -> V {
    let own = SERVICES[9].access().map(|a| a.base).unwrap_or_default();
    json!({
        "own": own,
        "services": SERVICES
            .iter()
            .map(|v| json!({"id":v.id,"name":tr(v.name),"saved":v.saved()}))
            .collect::<Vec<_>>()
    })
}
/// On this computer or in the home network the connection may be without TLS.
pub fn near(url: &str) -> bool {
    let Ok(url) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let host = url.host().unwrap_or_default().trim_matches(['[', ']']);
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    }
}
/// Accepts what people usually copy: with a path, without it, with a slash.
fn address(text: &str) -> Result<String> {
    let bad = "Укажи адрес сервера, например http://localhost:11434/v1";
    let mut url = text.trim().trim_end_matches('/').to_owned();
    for tail in ["/chat/completions", "/models"] {
        if let Some(v) = url.strip_suffix(tail) {
            url = v.trim_end_matches('/').into()
        }
    }
    let parsed: ureq::http::Uri = url.parse().ok().context(bad)?;
    let plain = url.bytes().all(|b| b.is_ascii_graphic())
        && !url.contains(['@', '?', '#'])
        && url.len() <= 300;
    ensure!(plain && parsed.host().is_some_and(|h| !h.is_empty()), bad);
    match parsed.scheme_str() {
        Some("https") => (),
        Some("http") => ensure!(
            near(&url),
            "Без https можно подключиться только к серверу в своей сети"
        ),
        _ => bail!(bad),
    }
    if parsed.path().trim_matches('/').is_empty() {
        url = format!("{}/v1", url.trim_end_matches('/'))
    }
    Ok(url)
}
/// Saves the key and returns how many models it gives, if the service has told.
pub fn store(id: &str, key: &str, url: &str) -> Result<Option<usize>> {
    let service = find(id)?;
    let key = key.trim();
    let own = service.base.is_empty();
    if key.is_empty() && !(own && !url.is_empty()) {
        if service.saved() {
            fs::remove_file(service.file())?
        }
        models::forget(id);
        return Ok(None);
    }
    ensure!(
        key.len() <= 500 && key.chars().all(|c| c.is_ascii_graphic()),
        "Ключ содержит лишние символы"
    );
    let access = Access {
        base: if own {
            address(url)?
        } else {
            service.base.into()
        },
        key: key.into(),
        kind: service.kind,
    };
    let found = match models::load(service, &access) {
        // Only a clear refusal prevents saving: the network may be down now.
        Err(e) if e.is::<direct::Refused>() => return Err(e),
        r => r.ok(),
    };
    let text = if own {
        format!("{}\n{key}", access.base)
    } else {
        key.into()
    };
    save(&service.file(), &protect(text.as_bytes(), true)?)?;
    Ok(found)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed() {
        let sealed = protect(b"secret-key", true).unwrap();
        assert!(!sealed.windows(10).any(|w| w == b"secret-key"));
        assert_eq!(protect(&sealed, false).unwrap(), b"secret-key");
    }
    #[test]
    fn addresses() {
        for (text, url) in [
            ("http://localhost:11434", "http://localhost:11434/v1"),
            (
                " http://192.168.1.5:1234/v1/ ",
                "http://192.168.1.5:1234/v1",
            ),
            ("https://a.b/api/chat/completions", "https://a.b/api"),
            ("https://a.b/", "https://a.b/v1"),
        ] {
            assert_eq!(address(text).unwrap(), url)
        }
        for bad in [
            "",
            "localhost:1",
            "http://example.com/v1",
            "http://localhost.evil.com/v1",
            "http://127.0.0.1@evil.com/v1",
            "ftp://a.b",
            "https://a.b/v1?x=1",
        ] {
            assert!(address(bad).is_err(), "{bad}")
        }
    }
    #[test]
    fn names() {
        assert_eq!(custom("go:glm-5.3").unwrap().1, "glm-5.3");
        let (service, id) = custom("openrouter:z-ai/glm-5.3:free").unwrap();
        assert_eq!((service.id, id), ("openrouter", "z-ai/glm-5.3:free"));
        for bad in ["go:", "go:a/b", "go:a b", "glm", "other:x", "openai:a\"b"] {
            assert!(custom(bad).is_none())
        }
    }
}
