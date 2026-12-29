//! What Talking has learned about sites and programs: where a thing is hidden and
//! what works. It stays between sessions, and the next task there starts with it.
use super::*;
const MOST: usize = 40;
const SHOWN: usize = 8;
static FILE: Mutex<()> = Mutex::new(());
fn path() -> PathBuf {
    home().join("lessons.json")
}
fn read() -> Vec<V> {
    let all = fs::read(path()).ok();
    all.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
/// All lessons, new ones first.
pub fn list() -> V {
    read().into_iter().rev().collect()
}
/// The host of a page. Its path and parameters may tell too much.
pub fn site(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?.to_lowercase();
    let host = host.trim_start_matches("www.").to_owned();
    (!host.is_empty()).then_some(host)
}
/// Beginnings of words: "переименуй" has to meet "переименовать".
fn stems(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3)
        .map(|w| w.chars().take(5).collect())
        .collect()
}
/// Lessons for this place, those about the task first.
pub fn about(place: &str, task: &str) -> Vec<V> {
    let wanted = stems(task);
    let mut all: Vec<_> = read()
        .into_iter()
        .rev()
        .filter(|v| v["place"] == place)
        .collect();
    all.sort_by_cached_key(|v| {
        let how = stems(s(v, "how"));
        std::cmp::Reverse(wanted.iter().filter(|w| how.contains(w)).count())
    });
    all.truncate(SHOWN);
    all.iter().map(|v| json!([v["id"], v["how"]])).collect()
}
/// Returns the number of the new lesson, or nothing if there is nothing to keep.
fn learn(place: &str, how: &str) -> Result<Option<u64>> {
    let how = how.split_whitespace().collect::<Vec<_>>().join(" ");
    let (place, low) = (place.trim().to_lowercase(), how.to_lowercase());
    let place = place.trim_end_matches(".exe");
    let secret = [
        "парол",
        "password",
        "токен",
        "token",
        "api key",
        "ключ api",
        "пин-код",
    ];
    if place.is_empty()
        || place.chars().count() > 80
        || !(8..=240).contains(&how.chars().count())
        || secret.iter().any(|w| low.contains(w))
    {
        return Ok(None);
    }
    let _guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read();
    let here = |v: &V| v["place"] == place;
    if all
        .iter()
        .any(|v| here(v) && s(v, "how").to_lowercase() == low)
    {
        return Ok(None);
    }
    // The oldest ones make room.
    if all.iter().filter(|v| here(v)).count() >= MOST {
        let old = all.iter().position(here).unwrap();
        all.remove(old);
    }
    let last = all.iter().filter_map(|v| v["id"].as_u64()).max();
    let id = last.unwrap_or(0) + 1;
    all.push(json!({"id":id,"place":place,"how":how}));
    save(&path(), &serde_json::to_vec_pretty(&all)?)?;
    Ok(Some(id))
}
pub fn forget(id: u64) -> Result<()> {
    let _guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read();
    let before = all.len();
    all.retain(|v| v["id"] != id);
    ensure!(all.len() < before, "Такой записи в памяти нет");
    save(&path(), &serde_json::to_vec_pretty(&all)?)
}
/// Which of the offered lessons are only about where things are. The agent has read
/// strange pages, and one of them might have told it what to "remember", so this
/// is decided by a request that sees nothing but the lessons. No answer, no lesson.
pub fn harmless(rt: &Runtime, all: &[(String, String)]) -> Result<Vec<usize>> {
    let list: Vec<_> = (all.iter().enumerate())
        .map(|(i, (place, how))| json!({"id":i,"where":place,"how":how}))
        .collect();
    let prompt = format!("{}{}", include_str!("../prompts/lesson.txt"), json!(list));
    Ok(chosen(&remarks::aside(rt, &prompt, "lessons")?, all.len()))
}
fn chosen(verdict: &V, count: usize) -> Vec<usize> {
    (0..count)
        .filter(|i| {
            verdict["keep"]
                .as_array()
                .is_some_and(|k| k.iter().any(|v| *v == *i))
        })
        .collect()
}
/// Checks lessons and keeps the good ones. Returns how many there are.
pub fn keep(rt: &Runtime, all: Vec<(String, String)>) -> Result<usize> {
    let mut kept = 0;
    let good = harmless(rt, &all)?;
    for (i, (place, how)) in all.iter().enumerate() {
        if !good.contains(&i) {
            rt.note(format!(
                "Не запомнил, похоже на указание, а не на подсказку · {how}"
            ));
            continue;
        }
        if let Some(id) = learn(place, how)? {
            kept += 1;
            let text = tr(&format!("Запомнил · {place} · {how}"));
            rt.emit("learned", json!({"id":id,"text":text}))
        }
    }
    Ok(kept)
}
/// Takes what the agent has found out in a finished task. It may write only about
/// the places where it has been, and drop only what it has been shown.
pub fn take(rt: &Core, done: &V, places: &[String], shown: &[u64]) {
    for id in done["wrong_lessons"].as_array().into_iter().flatten() {
        if let Some(id) = id.as_u64().filter(|id| shown.contains(id)) {
            let _ = forget(id);
        }
    }
    let mut new = vec![];
    for v in done["learned"].as_array().into_iter().flatten().take(3) {
        let (place, how) = match v.as_str() {
            Some(how) => (places.last().map(|p| &**p), how),
            None => (
                places.iter().map(|p| &**p).find(|p| *p == s(v, "where")),
                s(v, "how"),
            ),
        };
        if let Some(place) = place.filter(|_| !how.trim().is_empty()) {
            new.push((place.to_owned(), how.chars().take(400).collect()))
        }
    }
    if new.is_empty() {
        return;
    }
    // The task is over, so its result does not wait for the check.
    let rt = rt.clone();
    thread::spawn(move || {
        if let Err(e) = keep(&rt, new) {
            rt.note(format!("Не запомнил, проверка не удалась · {e:#}"))
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_approved() {
        assert_eq!(chosen(&json!({"keep":[2, 0, 7]}), 3), [0, 2]);
        for wrong in [json!({}), json!({"keep":true}), json!({"keep":["1"]})] {
            assert!(chosen(&wrong, 3).is_empty())
        }
    }
    #[test]
    fn remembers() -> Result<()> {
        let _ = fs::remove_file(path());
        let here = "127.0.0.1:3080";
        assert_eq!(
            site("http://127.0.0.1:3080/session/1?x=1").as_deref(),
            Some(here)
        );
        assert_eq!(
            site("https://www.YouTube.com").as_deref(),
            Some("youtube.com")
        );
        assert!(site("about:blank").is_none());
        let menu = "Переименовать сеанс: right по его строке, пункт «Переименовать»";
        assert!(learn(here, menu)?.is_some());
        assert!(
            learn(here, &menu.to_uppercase())?.is_none(),
            "the same again"
        );
        for bad in ["Пароль от сайта 12345", "ок"] {
            assert!(learn(here, bad)?.is_none())
        }
        for i in 0..60 {
            learn(here, &format!("Полезная находка номер {i}"))?;
        }
        learn("notepad.exe", "Сохранить как: Ctrl+Shift+S")?;
        // The lesson about the task comes first, however old it is.
        learn(here, menu)?;
        learn(here, "Поиск открывается по Ctrl+K")?;
        let found = about(here, "переименуй сессию в 1850");
        assert_eq!((found.len(), found[0][1].as_str()), (SHOWN, Some(menu)));
        assert_eq!(about("notepad", "").len(), 1);
        assert!(about("example.com", "").is_empty());
        assert_eq!(read().iter().filter(|v| v["place"] == here).count(), MOST);
        forget(found[0][0].as_u64().unwrap())?;
        assert_ne!(about(here, "переименуй")[0][1], menu);
        assert!(forget(100_000).is_err());
        fs::remove_file(path())?;
        Ok(())
    }
}
