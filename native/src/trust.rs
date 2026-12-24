//! Where the user lets Talking act without asking. An entry is about one site or
//! one program and one kind of step. Only the user adds entries: by a button of
//! a question or in Settings. The agent has no tool for this.
use super::*;
static FILE: Mutex<()> = Mutex::new(());
const KINDS: [&str; 3] = ["send", "delete", "all"];
/// Windows of these programs may show anything: every site, every folder.
const WIDE: [&str; 13] = [
    "applicationframehost",
    "brave",
    "browser",
    "chrome",
    "chromium",
    "explorer",
    "firefox",
    "msedge",
    "opera",
    "rundll32",
    "vivaldi",
    "yandex",
    "zen",
];
/// What is allowed in the place where the next step is made.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Trust {
    pub send: bool,
    pub delete: bool,
    /// Everything except paying and access: these cannot be taken back.
    pub all: bool,
}
fn path() -> PathBuf {
    home().join("trust.json")
}
fn read() -> Vec<V> {
    let all = fs::read(path()).ok();
    all.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
pub fn list() -> V {
    let mut all = read();
    all.sort_by_key(|v| s(v, "place").to_owned());
    json!(all)
}
/// What the user has typed: an address, a host or the name of a program.
fn place(text: &str) -> Result<String> {
    let text = text.trim().to_lowercase();
    let place = if text.contains("://") {
        lessons::site(&text).unwrap_or_default()
    } else {
        let host = text.split(['/', '?', '#']).next().unwrap_or_default();
        host.trim_start_matches("www.")
            .trim_end_matches(".exe")
            .to_owned()
    };
    ensure!(
        (1..=80).contains(&place.chars().count())
            && place
                .chars()
                .all(|c| c.is_alphanumeric() || " .-_:+()".contains(c))
            && place.chars().any(char::is_alphanumeric),
        "Укажи адрес сайта или имя программы"
    );
    ensure!(
        !WIDE.contains(&&*place),
        "В этой программе открывается что угодно, поэтому разрешить её целиком нельзя. Укажи адрес сайта"
    );
    Ok(place)
}
/// The place of a step, if it is narrow enough to be trusted.
pub fn here(mode: &str, state: &V, program: Option<String>) -> Option<String> {
    match mode {
        "chrome" => lessons::site(s(state, "url")),
        "computer" | "window" => program.filter(|p| !WIDE.contains(&&**p)),
        _ => None,
    }
}
pub fn of(place: &str) -> Trust {
    let mut t = Trust::default();
    for v in read().iter().filter(|v| v["place"] == place) {
        match s(v, "what") {
            "send" => t.send = true,
            "delete" => t.delete = true,
            "all" => {
                t = Trust {
                    send: true,
                    delete: true,
                    all: true,
                }
            }
            _ => (),
        }
    }
    t
}
pub fn add(text: &str, what: &str) -> Result<V> {
    ensure!(KINDS.contains(&what), "Неизвестное разрешение");
    let place = place(text)?;
    let _guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read();
    // "Everything" covers the rest.
    if what == "all" {
        all.retain(|v| v["place"] != place)
    }
    if !all
        .iter()
        .any(|v| v["place"] == place && (v["what"] == what || v["what"] == "all"))
    {
        ensure!(all.len() < 300, "Слишком много разрешений");
        let id = all.iter().filter_map(|v| v["id"].as_u64()).max();
        all.push(json!({"id":id.unwrap_or(0) + 1,"place":place,"what":what}));
    }
    save(&path(), &serde_json::to_vec_pretty(&all)?)?;
    Ok(list())
}
pub fn remove(id: u64) -> Result<V> {
    let _guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read();
    all.retain(|v| v["id"] != id);
    save(&path(), &serde_json::to_vec_pretty(&all)?)?;
    Ok(list())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() -> Result<()> {
        let _ = fs::remove_file(path());
        for (text, expected) in [
            ("https://www.Discord.com/channels/1?a=2", "discord.com"),
            ("discord.com/app", "discord.com"),
            ("Telegram.exe", "telegram"),
            ("127.0.0.1:3080", "127.0.0.1:3080"),
        ] {
            assert_eq!(place(text)?, expected)
        }
        for text in ["", "chrome.exe", "Explorer", "*", "a\nb"] {
            assert!(place(text).is_err(), "{text:?}")
        }
        add("discord.com", "send")?;
        add("discord.com", "send")?;
        assert_eq!(read().len(), 1);
        let only = Trust {
            send: true,
            ..Default::default()
        };
        assert_eq!(of("discord.com"), only);
        // Neither a neighbour nor a longer name gets anything.
        for other in ["evil-discord.com", "discord.com.evil.ru", "cdn.discord.com"] {
            assert_eq!(of(other), Trust::default())
        }
        add("discord.com", "all")?;
        assert!(read().len() == 1 && of("discord.com").delete);
        add("discord.com", "delete")?;
        assert_eq!(read().len(), 1);
        assert!(add("discord.com", "pay").is_err());
        remove(read()[0]["id"].as_u64().unwrap())?;
        assert_eq!(of("discord.com"), Trust::default());
        let url = json!({"url":"https://discord.com/x"});
        assert_eq!(here("chrome", &url, None).as_deref(), Some("discord.com"));
        assert!(here("computer", &url, Some("chrome".into())).is_none());
        assert!(here("ubuntu", &url, None).is_none());
        fs::remove_file(path())?;
        Ok(())
    }
}
