//! Looks of the app. A theme is a folder with values, styles, pictures and a
//! shader. It holds no scripts, and the page cannot load anything from the
//! network, so a theme changes only how Talking looks.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    io::Read,
    path::{Component, Path},
};
const MOST: u64 = 24 << 20;
/// The look that is built in.
pub const STANDARD_ID: &str = "dark";
pub fn valid(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}
fn own() -> PathBuf {
    home().join("themes")
}
/// The user's themes come first, so a bundled one can be replaced.
fn places() -> [PathBuf; 2] {
    [own(), root().join("themes")]
}
fn folder(id: &str) -> Option<PathBuf> {
    places()
        .into_iter()
        .map(|p| p.join(id))
        .find(|p| valid(id) && p.join("theme.json").is_file())
}
fn mime(name: &str) -> Option<&'static str> {
    Some(match name.rsplit_once('.')?.1.to_lowercase().as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        "ogg" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => return None,
    })
}
fn text(name: &str) -> bool {
    matches!(name, "theme.json" | "theme.css" | "orb.glsl")
}
/// Files of a theme with paths like "img/back.webp". Links are not followed.
fn files(dir: &Path) -> Vec<(String, PathBuf, fs::Metadata)> {
    fn walk(
        dir: &Path,
        prefix: &str,
        depth: usize,
        out: &mut Vec<(String, PathBuf, fs::Metadata)>,
    ) {
        for f in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = f.file_type() else { continue };
            let name = format!("{prefix}{}", f.file_name().to_string_lossy());
            if kind.is_dir() && depth < 2 {
                walk(&f.path(), &format!("{name}/"), depth + 1, out)
            } else if kind.is_file() && (text(&name) || mime(&name).is_some()) && out.len() < 300 {
                if let Ok(m) = f.metadata() {
                    out.push((name, f.path(), m))
                }
            }
        }
    }
    let mut out = vec![];
    walk(dir, "", 0, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
fn read(path: &Path) -> Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}
fn meta(dir: &Path) -> Result<V> {
    let v: V = serde_json::from_str(&read(&dir.join("theme.json"))?)
        .map_err(|e| anyhow::anyhow!("Ошибка в theme.json: {e}"))?;
    ensure!(v.is_object(), "Ошибка в theme.json: {}", "{ }");
    Ok(v)
}
fn collect(id: &str) -> Result<V> {
    let dir = folder(id).context("Тема не найдена")?;
    let list = files(&dir);
    ensure!(
        list.iter().map(|f| f.2.len()).sum::<u64>() <= MOST,
        "Тема больше 24 МБ"
    );
    let meta = meta(&dir)?;
    let (mut css, mut shader) = (String::new(), String::new());
    let mut data = serde_json::Map::new();
    for (name, path, _) in list {
        match name.as_str() {
            "theme.json" => (),
            "theme.css" => css = read(&path)?,
            "orb.glsl" => shader = read(&path)?,
            _ => {
                let body = STANDARD.encode(fs::read(&path)?);
                let kind = mime(&name).unwrap_or_default();
                data.insert(name, json!(format!("data:{kind};base64,{body}")));
            }
        }
    }
    Ok(json!({"id":id,"meta":meta,"css":css,"shader":shader,"files":data}))
}
/// Null means the standard look. A broken theme is replaced by it as well.
pub fn load(id: &str) -> V {
    if id == STANDARD_ID {
        return V::Null;
    }
    collect(id).unwrap_or_else(|e| json!({"id":id,"error":tr(&format!("{e:#}"))}))
}
pub fn list() -> V {
    let mut out: Vec<V> = vec![];
    for place in places() {
        for f in fs::read_dir(place).into_iter().flatten().flatten() {
            let id = f.file_name().to_string_lossy().into_owned();
            if folder(&id) != Some(f.path()) {
                continue;
            }
            let v = meta(&f.path()).unwrap_or_default();
            let name = v["name"].as_str().unwrap_or(&id);
            out.push(json!({"id":id,"name":name,"author":v["author"].as_str()}))
        }
    }
    out.sort_by_key(|v| s(v, "name").to_lowercase());
    json!(out)
}
fn free(wanted: &str) -> String {
    let mut id: String = wanted
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while id.contains("--") {
        id = id.replace("--", "-")
    }
    let id = id.trim_matches('-');
    let id = if id.is_empty() { "theme" } else { id };
    let id = &id[..id.len().min(32)];
    (1..)
        .map(|n| {
            if n == 1 {
                id.to_owned()
            } else {
                format!("{id}-{n}")
            }
        })
        .find(|v| v != STANDARD_ID && places().iter().all(|p| !p.join(v).exists()))
        .unwrap()
}
/// A copy of the standard values with explanations, ready to be changed.
pub fn create(name: &str) -> Result<String> {
    let name = name.trim();
    let name = if name.is_empty() { "My theme" } else { name };
    ensure!(name.chars().count() <= 60, "Название до 60 символов");
    let id = free(name);
    let dir = own().join(&id);
    let json =
        include_str!("../theme/theme.json").replace("\"My theme\"", &json!(name).to_string());
    save(&dir.join("theme.json"), json.as_bytes())?;
    save(&dir.join("theme.css"), include_bytes!("../theme/theme.css"))?;
    Ok(id)
}
/// The agent makes themes itself: it writes the files, puts the theme on and
/// learns from the window what is wrong with it.
pub fn tool(rt: &Runtime, name: &str, a: &V, internal: bool) -> Result<V> {
    let id = s(a, "id").trim();
    match name {
        "list_themes" => {
            let mut all = list();
            for v in all.as_array_mut().unwrap() {
                v["own"] = json!(own().join(s(v, "id")).is_dir())
            }
            let now = s(&rt.lock().options, "theme").to_owned();
            Ok(json!({"worn":now,"standard":STANDARD_ID,"themes":all}))
        }
        "read_theme" => {
            let guide = include_str!("../../docs/themes.md");
            if id.is_empty() || id == STANDARD_ID {
                return Ok(json!({"guide":guide}));
            }
            let v = collect(id)?;
            let files: Vec<_> = v["files"].as_object().into_iter().flatten().collect();
            let files: Vec<_> = files.iter().map(|f| f.0).collect();
            Ok(
                json!({"id":id,"theme":v["meta"],"css":v["css"],"shader":v["shader"],"files":files,"guide":guide}),
            )
        }
        "wear_theme" => {
            ensure!(id == STANDARD_ID || folder(id).is_some(), "Тема не найдена");
            if !internal {
                rt.approve(&format!("Сменить оформление Talking?\n{id}"))?
            }
            put_on(rt, id)
        }
        "save_theme" => {
            let title = s(a, "name").trim();
            if !internal {
                rt.approve(&format!("Сменить оформление Talking?\n{title} {id}"))?
            }
            let id = write(a)?;
            rt.note(format!("Тема «{}» сохранена", id));
            put_on(rt, &id)
        }
        _ => bail!("Неизвестный инструмент"),
    }
}
/// Wears a theme and waits until the window tells how it went.
fn put_on(rt: &Runtime, id: &str) -> Result<V> {
    let old = {
        let mut d = rt.lock();
        d.worn = None;
        d.options.clone()
    };
    if old["theme"] == id {
        rt.dress()
    } else {
        let mut next = old;
        next["theme"] = json!(id);
        rt.apply(next)?;
    }
    for _ in 0..80 {
        check(&rt.stop)?;
        if let Some(wrong) = rt.lock().worn.take() {
            return Ok(json!({"worn":id,"wrong":wrong}));
        }
        thread::sleep(Duration::from_millis(50))
    }
    Ok(json!({"worn":id}))
}
/// Writes a new theme or changes one. What is not given stays as it was, and a
/// bundled theme is copied first.
fn write(a: &V) -> Result<String> {
    let (id, title) = (s(a, "id").trim(), s(a, "name").trim());
    ensure!(title.chars().count() <= 60, "Название до 60 символов");
    ensure!(
        a["theme"].is_null() || a["theme"].is_object(),
        "Ошибка в theme.json: {}",
        "{ }"
    );
    for (key, most) in [("css", 200_000), ("shader", 100_000)] {
        ensure!(s(a, key).len() <= most, "Файл темы слишком большой")
    }
    // Pictures come before anything is changed: a link may be wrong.
    let mut pictures = vec![];
    for (name, source) in a["pictures"].as_object().into_iter().flatten() {
        let parts: Vec<_> = name.split('/').collect();
        let plain = |p: &&str| {
            !p.starts_with('.')
                && p.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        ensure!(
            parts.len() <= 2 && parts.iter().all(plain) && mime(name).is_some(),
            "Недопустимое имя файла темы: {name}"
        );
        pictures.push((name, media(source.as_str().unwrap_or_default().trim())?))
    }
    let known = (!id.is_empty()).then(|| folder(id).context("Тема не найдена"));
    let old = known.transpose()?;
    let mut json = match (&a["theme"], &old) {
        (V::Null, Some(dir)) => meta(dir)?,
        (V::Null, None) => bail!("Нужны значения темы: {}", "theme"),
        (v, _) => v.clone(),
    };
    if !title.is_empty() || s(&json, "name").is_empty() {
        json["name"] = json!(if title.is_empty() { "My theme" } else { title })
    }
    let wanted = if id.is_empty() { title } else { id };
    let (id, dir) = if !id.is_empty() && own().join(id).is_dir() {
        // The version before this change can be put back by hand.
        let dir = own().join(id);
        for name in ["theme.json", "theme.css", "orb.glsl"] {
            if let Ok(b) = fs::read(dir.join(name)) {
                save(&dir.join("previous").join(name), &b)?
            }
        }
        (id.to_owned(), dir)
    } else {
        let id = free(wanted);
        let dir = own().join(&id);
        for (name, path, _) in old.iter().flat_map(|d| files(d)) {
            save(&dir.join(name), &fs::read(path)?)?
        }
        (id, dir)
    };
    for (name, body) in pictures {
        save(&dir.join(name), &body)?
    }
    for (key, name) in [("css", "theme.css"), ("shader", "orb.glsl")] {
        if let Some(text) = a[key].as_str() {
            if text.trim().is_empty() {
                let _ = fs::remove_file(dir.join(name));
            } else {
                save(&dir.join(name), text.as_bytes())?
            }
        }
    }
    save(&dir.join("theme.json"), &serde_json::to_vec_pretty(&json)?)?;
    Ok(id)
}
/// A picture, a font or a video for a theme by a link or a path.
fn media(source: &str) -> Result<Vec<u8>> {
    let bytes = if source.starts_with("https://") {
        direct::fetch(source, 12 << 20)?
    } else {
        let path = skin::local(source)?;
        let size = fs::metadata(&path).context("Файл не найден")?.len();
        ensure!(
            size <= 12 << 20 && mime(&path.to_string_lossy()).is_some(),
            "Файл не подходит для темы"
        );
        fs::read(path)?
    };
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(300)]).to_lowercase();
    let page = head.contains("<!doctype html") || head.contains("<html");
    ensure!(!bytes.is_empty() && !page, "Файл не подходит для темы");
    Ok(bytes)
}
/// Unpacks a theme from an archive. Only known kinds of files are taken.
pub fn install(name: &str, data: &str) -> Result<String> {
    let zip = STANDARD.decode(data).context("Файл повреждён")?;
    let mut found: Vec<(String, Vec<u8>)> = vec![];
    let mut size = 0;
    install::each(&zip, &mut |path, body| {
        let plain = Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        let short = path.rsplit('/').next().unwrap_or(path);
        if !plain || path.contains(['\\', ':']) || !(text(short) || mime(short).is_some()) {
            return Ok(());
        }
        let mut out = vec![];
        body.take(MOST - size + 1).read_to_end(&mut out)?;
        size += out.len() as u64;
        ensure!(size <= MOST && found.len() < 300, "Тема больше 24 МБ");
        found.push((path.to_owned(), out));
        Ok(())
    })?;
    // The archive may hold the folder itself or only its content.
    let top = found
        .iter()
        .filter(|f| f.0 == "theme.json" || f.0.ends_with("/theme.json"))
        .map(|f| f.0.trim_end_matches("theme.json").to_owned())
        .min_by_key(String::len)
        .context("В архиве нет theme.json")?;
    let title = match top.trim_end_matches('/').rsplit('/').next() {
        Some(v) if !v.is_empty() => v.to_owned(),
        _ => name.trim_end_matches(".zip").to_owned(),
    };
    let id = free(&title);
    let dir = own().join(&id);
    for (path, body) in found {
        if let Some(rest) = path.strip_prefix(&top) {
            save(&dir.join(rest), &body)?
        }
    }
    if let Err(e) = meta(&dir) {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(id)
}
/// Shows the folder of the user's themes, or of one of them.
pub fn open(id: &str) -> Result<()> {
    let dir = folder(id).unwrap_or_else(own);
    fs::create_dir_all(own())?;
    process::cmd("explorer.exe").arg(dir).spawn()?;
    Ok(())
}
fn stamp(id: &str) -> Vec<(String, u64, Option<std::time::SystemTime>)> {
    folder(id)
        .map(|d| files(&d))
        .unwrap_or_default()
        .into_iter()
        .map(|(n, _, m)| (n, m.len(), m.modified().ok()))
        .collect()
}
/// While a theme is worn, a saved change of its files is shown at once.
pub fn watch(rt: Core) {
    thread::spawn(move || {
        let mut last = (String::new(), vec![]);
        loop {
            thread::sleep(Duration::from_millis(600));
            let id = s(&rt.lock().options, "theme").to_owned();
            if id == STANDARD_ID {
                last = (id, vec![]);
                continue;
            }
            let now = stamp(&id);
            if last.0 == id && last.1 != now {
                rt.dress()
            }
            last = (id, now)
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert!(valid("my-theme_2"));
        for bad in ["", "..", "a/b", "A", "a b", "тема"] {
            assert!(!valid(bad))
        }
        assert_eq!(mime("a/b.WEBP"), Some("image/webp"));
        assert_eq!(mime("run.js"), None);
        assert_eq!(free("Моя !! Night  Sky"), "night-sky");
        assert_ne!(free("dark"), "dark");
    }
    #[test]
    fn written_by_the_agent() -> Result<()> {
        let mine = own();
        let made = write(
            &json!({"name":"Agent test sky","theme":{"colors":{"bg":"#123"}},"css":"body{}"}),
        )?;
        let dir = mine.join(&made);
        assert!(made.starts_with("agent-test-sky") && dir.is_dir());
        // A part is changed, the rest stays, and the old version is kept.
        let again = write(&json!({"id":made,"theme":{"name":"B","colors":{"bg":"#456"}}}))?;
        assert_eq!(again, made);
        let v = collect(&made)?;
        assert_eq!((s(&v, "css"), s(&v["meta"], "name")), ("body{}", "B"));
        assert_eq!(v["files"], json!({}));
        assert!(read(&dir.join("previous/theme.json"))?.contains("#123"));
        write(&json!({"id":made,"css":""}))?;
        assert_eq!(collect(&made)?["css"], "");
        // A bundled theme is copied, not changed.
        let copy = write(&json!({"id":"terminal","name":"Agent test copy"}))?;
        assert_ne!(copy, "terminal");
        assert!(s(&collect(&copy)?, "shader").contains("radar"));
        for bad in [
            json!({"name":"x"}),
            json!({"name":"x","theme":[]}),
            json!({"id":"../x","theme":{}}),
            json!({"name":"x","theme":{},"pictures":{"../a.png":"https://a.b"}}),
            json!({"name":"x","theme":{},"pictures":{"a.exe":"https://a.b"}}),
            json!({"name":"x","theme":{},"pictures":{"a.png":"c:/windows/win.ini"}}),
            json!({"name":"x","theme":{},"pictures":{"a.png":r"\\\\h\\s\\a.png"}}),
        ] {
            assert!(write(&bad).is_err(), "{bad}")
        }
        fs::remove_dir_all(dir)?;
        fs::remove_dir_all(mine.join(copy))?;
        Ok(())
    }
    /// A zip archive with files as they are, without compression.
    fn zip(files: &[(&str, &str)]) -> String {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, body) in files {
            let at = out.len() as u32;
            let size = (body.len() as u32).to_le_bytes();
            let len = (name.len() as u16).to_le_bytes();
            out.extend(
                [
                    b"PK\x03\x04".as_slice(),
                    &[0; 14],
                    &size,
                    &size,
                    &len,
                    &[0; 2],
                ]
                .concat(),
            );
            out.extend([name.as_bytes(), body.as_bytes()].concat());
            list.extend(
                [
                    b"PK\x01\x02".as_slice(),
                    &[0; 16],
                    &size,
                    &size,
                    &len,
                    &[0; 12],
                ]
                .concat(),
            );
            list.extend([at.to_le_bytes().as_slice(), name.as_bytes()].concat());
        }
        let count = (files.len() as u16).to_le_bytes();
        let end = [b"PK\x05\x06".as_slice(), &[0; 4], &count, &count];
        let start = (out.len() as u32).to_le_bytes();
        let size = (list.len() as u32).to_le_bytes();
        out.extend(
            [
                list,
                end.concat(),
                size.to_vec(),
                start.to_vec(),
                vec![0; 2],
            ]
            .concat(),
        );
        STANDARD.encode(out)
    }
    #[test]
    fn archive() {
        let data = zip(&[
            ("Test Zip/", ""),
            ("Test Zip/theme.json", r#"{"name":"Z"}"#),
            ("Test Zip/img/a.svg", "<svg/>"),
            ("Test Zip/run.exe", "MZ"),
            ("Test Zip/../../out.css", "x"),
            ("Test Zip/..\\out.svg", "x"),
            ("other/b.svg", "x"),
        ]);
        let id = install("x.zip", &data).unwrap();
        let dir = own().join(&id);
        let names: Vec<_> = files(&dir).into_iter().map(|f| f.0).collect();
        let theme = load(&id);
        let _ = fs::remove_dir_all(&dir);
        assert!(id.starts_with("test-zip"));
        assert_eq!(names, ["img/a.svg", "theme.json"]);
        assert_eq!(theme["meta"]["name"], "Z");
        assert!(s(&theme["files"], "img/a.svg").starts_with("data:image/svg+xml;base64,"));
        assert!(!dir.join("run.exe").exists());
        assert!(install("x.zip", &zip(&[("a.svg", "x")])).is_err());
        assert!(install("x.zip", &zip(&[("theme.json", "{")])).is_err());
        assert!(!own().join("x").exists());
    }
    #[test]
    fn template() {
        let id = create("Test \"quoted\" theme").unwrap();
        let theme = load(&id);
        let _ = fs::remove_dir_all(own().join(&id));
        assert_eq!(theme["meta"]["name"], "Test \"quoted\" theme");
        assert!(s(&theme, "css").contains("docs/themes.md"));
    }
    /// Bundled themes and the template must always be readable.
    #[test]
    fn bundled() {
        let list = list();
        let list = list.as_array().unwrap();
        assert!(list.len() >= 3);
        for v in list {
            let theme = load(s(v, "id"));
            assert!(theme["error"].is_null(), "{theme}");
            assert!(theme["meta"]["name"].is_string())
        }
        let v: V = serde_json::from_str(include_str!("../theme/theme.json")).unwrap();
        assert_eq!(v["name"], "My theme");
        assert!(load("no-such-theme")["error"].is_string());
        assert!(load(STANDARD_ID).is_null());
    }
}
