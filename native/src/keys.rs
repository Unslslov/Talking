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
pub const SERVICES: [Service; 11] = [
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
    service(
        "ollama",
        "Ollama Cloud",
        "https://ollama.com/v1",
        Kind::Effort,
    ),
    // Any other server with the protocol of OpenAI, for example Ollama at home.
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
pub fn protect(data: &[u8], seal: bool) -> Result<Vec<u8>> {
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
    let own = find("own")
        .and_then(Service::access)
        .map(|a| a.base)
        .unwrap_or_default();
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
/// A key that another program keeps on this computer.
struct Found {
    service: &'static str,
    key: String,
    from: &'static str,
}
/// Keys wait here between "find" and "add". The window never gets them.
static FOUND: Mutex<Vec<Found>> = Mutex::new(vec![]);
/// Names of variables and services that other programs use.
fn owner(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase().replace('_', "-");
    let name = name.strip_suffix("-api-key").unwrap_or(&name);
    Some(match name {
        "opencode" | "opencode-go" | "opencode-zen" => "go",
        "google" | "gemini" | "google-generative-ai" => "google",
        "ollama" | "ollama-cloud" => "ollama",
        "openai" => "openai",
        "anthropic" => "anthropic",
        "deepseek" => "deepseek",
        "openrouter" => "openrouter",
        "xai" => "xai",
        "groq" => "groq",
        "mistral" => "mistral",
        _ => return None,
    })
}
/// Lines like "OPENAI_API_KEY: value" and "export OPENAI_API_KEY=value".
fn lines(text: &str) -> Vec<(String, String)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?m)^\s*(?:export\s+)?["']?([A-Z][A-Z0-9_]*_API_KEY)["']?\s*[:=]\s*["']?([!-~]+?)["']?\s*$"#,
        )
        .unwrap()
    });
    re.captures_iter(text)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect()
}
/// auth.json of OpenCode. Sign-ins of other kinds cannot be moved.
fn auth(text: &str) -> Vec<(String, String)> {
    let v: V = serde_json::from_str(text).unwrap_or_default();
    v.as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v["type"] == "api")
        .map(|(name, v)| (name.clone(), s(v, "key").to_owned()))
        .collect()
}
/// Looks where DeepSeek Harness, OpenCode and Windows itself keep keys.
pub fn search() -> V {
    const HARNESS: &str = "DeepSeek Harness";
    const OPENCODE: &str = "OpenCode";
    let home = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default());
    let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_default();
    let dsh = std::env::var("DSH_HOME").map_or_else(|_| home.join(".dsh"), PathBuf::from);
    let mut all: Vec<(String, String, &'static str)> = vec![];
    let mut add = |list: Vec<(String, String)>, from| {
        all.extend(list.into_iter().map(|(name, key)| (name, key, from)))
    };
    add(lines(&read(dsh.join(".credentials.yaml"))), HARNESS);
    add(lines(&read(dsh.join(".env"))), HARNESS);
    add(
        auth(&read(home.join(".local/share/opencode/auth.json"))),
        OPENCODE,
    );
    // The same files in Linux, where Harness usually lives.
    const MARK: &str = "\u{1}";
    let script = r#"d="${DSH_HOME:-$HOME/.dsh}"; cat "$d/.credentials.yaml" "$d/.env" 2>/dev/null; printf '\n\001\n'; cat "$HOME/.local/share/opencode/auth.json" 2>/dev/null; true"#;
    let out = process::run(
        process::cmd("wsl.exe").args(["-d", "Ubuntu", "--exec", "bash", "-c", script]),
        vec![],
        &AtomicBool::new(false),
        40,
    );
    if let Ok(out) = out {
        let out = String::from_utf8_lossy(&out);
        let (a, b) = out.split_once(MARK).unwrap_or((&out, ""));
        add(lines(a), HARNESS);
        add(auth(b.trim()), OPENCODE)
    }
    add(
        std::env::vars()
            .filter(|(name, _)| name.ends_with("_API_KEY"))
            .collect(),
        "Windows",
    );
    let (found, other) = sort(all);
    let list = json!(found
        .iter()
        .map(|f| {
            let service = find(f.service).unwrap();
            json!({"service":f.service,"name":tr(service.name),"from":f.from,"saved":service.saved()})
        })
        .collect::<Vec<_>>());
    *FOUND.lock().unwrap() = found;
    json!({"keys":list,"other":other})
}
/// One key for a service, the first place wins. The rest are names that
/// Talking does not know.
fn sort(all: Vec<(String, String, &'static str)>) -> (Vec<Found>, Vec<String>) {
    let (mut found, mut other): (Vec<Found>, Vec<String>) = (vec![], vec![]);
    for (name, key, from) in all {
        // Stand-ins like "ollama" or "public" are not keys.
        if !(16..=500).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_graphic()) {
            continue;
        }
        match owner(&name) {
            Some(service) if found.iter().any(|f| f.service == service) => (),
            Some(service) => found.push(Found { service, key, from }),
            None if other.contains(&name) => (),
            None => other.push(name),
        }
    }
    (found, other)
}
/// Saves the found keys. Those already in Talking stay as they are.
pub fn adopt() -> V {
    let found = std::mem::take(&mut *FOUND.lock().unwrap());
    let rows = thread::scope(|scope| {
        let work: Vec<_> = found
            .iter()
            .filter(|f| !find(f.service).unwrap().saved())
            .map(|f| (f, scope.spawn(|| store(f.service, &f.key, ""))))
            .collect();
        work.into_iter()
            .map(|(f, job)| {
                let name = tr(find(f.service).unwrap().name);
                match job.join().unwrap() {
                    Ok(models) => json!({"name":name,"ok":true,"models":models}),
                    Err(e) => json!({"name":name,"ok":false,"text":tr(&format!("{e:#}"))}),
                }
            })
            .collect::<Vec<_>>()
    });
    json!(rows)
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
    fn from_other_programs() {
        let yaml = "# saved by Harness\nOPENCODE_GO_API_KEY: sk-aaaaaaaaaaaaaaaaaaaa\n\
            OPENAI_API_KEY: \"sk-bbbbbbbbbbbbbbbbbbbb\"\nOLLAMA_API_KEY: ollama\n\
            ZAI_API_KEY: 'cccccccccccccccccccc.dd'\nexport GEMINI_API_KEY=AIzaeeeeeeeeeeeeeeee\nnote: x\n";
        let json = r#"{"openai":{"type":"api","key":"sk-ffffffffffffffffffff"},"anthropic":{"type":"oauth","access":"gggggggggggggggggggg"},"ollama-cloud":{"type":"api","key":"hhhhhhhhhhhhhhhhhhhh"}}"#;
        let mark = |list: Vec<(String, String)>, from| {
            list.into_iter()
                .map(move |(name, key)| (name, key, from))
                .collect::<Vec<_>>()
        };
        let mut all = mark(lines(yaml), "A");
        all.extend(mark(auth(json), "B"));
        let (found, other) = sort(all);
        let rows: Vec<_> = found
            .iter()
            .map(|f| (f.service, &f.key[..4], f.from))
            .collect();
        assert_eq!(
            rows,
            [
                ("go", "sk-a", "A"),
                ("openai", "sk-b", "A"),
                ("google", "AIza", "A"),
                ("ollama", "hhhh", "B")
            ]
        );
        assert_eq!(other, ["ZAI_API_KEY"]);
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
