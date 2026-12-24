//! Sets of cursors. An archive or a folder has a picture for every state of the
//! pointer, and Talking wears all of them, not only the arrow.
use super::*;
use regex::Regex;
use std::{collections::BTreeMap, io::Read, path::Path};
/// The largest archive and the largest cursor in it.
pub const MOST: usize = 30 << 20;
const EACH: u64 = 4 << 20;
/// A small archive may unpack into gigabytes. A real set takes a few megabytes.
const WHOLE: u64 = 64 << 20;
const HUGE: &str = "В наборе слишком много данных для курсоров";
pub type Files = Vec<(String, Vec<u8>)>;
/// The order of pictures in a Windows cursor scheme. Empty ones are not used.
const SCHEME: [&str; 13] = [
    "arrow", "", "work", "wait", "", "text", "", "", "", "", "", "", "move",
];
/// Words in file names. The first line that fits decides, so the pictures that
/// Talking does not use come first.
const NAMES: [(&str, &str); 7] = [
    (
        "",
        r"help|unavail|forbid|not ?allow|prec|cross|vert|hori?z|diag|dgn|nesw|nwse|handwri|\bpen\b|nwpen|alternate|up ?arrow|\bup\b|\bno\b|\balt\b|person|\bpin\b|location|size ?(ns|we)|справк|недоступ|запре|точн|вертик|горизонт|диагон|рукопис",
    ),
    ("work", r"work|background|app ?start|фонов|\bфон\b"),
    ("wait", r"busy|wait|loading|занят|ожид"),
    ("text", r"text|beam|текст"),
    ("move", r"move|size ?all|fleur|перемещ"),
    ("hand", r"link|hand|ссыл|рук"),
    (
        "arrow",
        r"normal|arrow|pointer|default|main|обычн|основн|стрелк",
    ),
];
pub fn dir() -> PathBuf {
    home().join("cursors")
}
fn index() -> Option<V> {
    serde_json::from_slice(&fs::read(dir().join("pack.json")).ok()?).ok()
}
fn cursor(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".ani") || name.ends_with(".cur")
}
fn wanted(name: &str) -> bool {
    cursor(name) || name.to_lowercase().ends_with(".inf")
}
pub fn archive(b: &[u8]) -> bool {
    [&b"PK\x03\x04"[..], b"Rar!", b"7z\xbc\xaf\x27\x1c"]
        .iter()
        .any(|v| b.starts_with(v))
}
/// Takes the cursors out of an archive. Zip needs nothing else, the rest is
/// opened by Windows itself or by an installed 7-Zip.
pub fn unpack(bytes: &[u8]) -> Result<Files> {
    let mut files = vec![];
    if bytes.starts_with(b"PK") {
        let mut whole = 0;
        install::each(bytes, &mut |name, data| {
            if wanted(name) && files.len() < 400 {
                let mut body = vec![];
                data.take(EACH + 1).read_to_end(&mut body)?;
                whole += body.len() as u64;
                ensure!(whole <= WHOLE, HUGE);
                if body.len() as u64 <= EACH {
                    files.push((name.replace('\\', "/"), body))
                }
            }
            Ok(())
        })?;
        return Ok(files);
    }
    let place = tempfile::tempdir()?;
    let (source, out) = (place.path().join("set"), place.path().join("out"));
    fs::write(&source, bytes)?;
    let folder = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    let tar = folder("SystemRoot").join("System32/tar.exe");
    let seven = folder("ProgramFiles").join("7-Zip/7z.exe");
    for (tool, seven) in [(tar, false), (seven, true)] {
        if !tool.is_file() {
            continue;
        }
        let _ = fs::remove_dir_all(&out);
        fs::create_dir(&out)?;
        let mut c = process::cmd(&tool);
        if seven {
            c.args(["x", "-y"])
                .arg(format!("-o{}", out.display()))
                .arg(&source)
        } else {
            c.arg("-xf").arg(&source).arg("-C").arg(&out)
        };
        // The size is known only when it is on the disk, so it is watched there.
        let (stop, over) = (AtomicBool::new(false), AtomicBool::new(false));
        thread::scope(|scope| {
            scope.spawn(|| {
                while !stop.load(SeqCst) {
                    if weight(&out) > 4 * WHOLE {
                        over.store(true, SeqCst);
                        return stop.store(true, SeqCst);
                    }
                    thread::sleep(Duration::from_millis(40))
                }
            });
            let _ = process::run(&mut c, vec![], &stop, 40);
            stop.store(true, SeqCst)
        });
        ensure!(!over.load(SeqCst), HUGE);
        let files = folder_files(&out)?;
        if !files.is_empty() {
            return Ok(files);
        }
    }
    bail!("Windows не открыла этот архив. Распакуй его и укажи папку с курсорами")
}
/// How much a folder takes on the disk.
fn weight(root: &Path) -> u64 {
    let (mut sum, mut queue) = (0, vec![root.to_owned()]);
    while let Some(at) = queue.pop() {
        for item in fs::read_dir(at).into_iter().flatten().flatten() {
            match item.metadata() {
                Ok(m) if m.is_dir() => queue.push(item.path()),
                Ok(m) => sum += m.len(),
                _ => (),
            }
        }
    }
    sum
}
/// Cursors of a folder and the folders inside it.
pub fn folder_files(root: &Path) -> Result<Files> {
    let (mut files, mut queue) = (vec![], vec![(root.to_owned(), 0)]);
    let mut whole = 0;
    while let Some((at, depth)) = queue.pop() {
        for item in fs::read_dir(at)?.flatten() {
            let (path, kind) = (item.path(), item.file_type()?);
            let name = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            if kind.is_dir() && depth < 4 {
                queue.push((path, depth + 1))
            } else if kind.is_file()
                && wanted(&name)
                && files.len() < 400
                && item.metadata()?.len() <= EACH
            {
                whole += item.metadata()?.len();
                ensure!(whole <= WHOLE, HUGE);
                files.push((name, fs::read(path)?))
            }
        }
    }
    files.sort();
    Ok(files)
}
/// Install.inf is often written in the old Russian encoding or in UTF-16.
fn words(b: &[u8]) -> String {
    if let Some(b) = b.strip_prefix(b"\xff\xfe") {
        let units: Vec<_> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| u16::from_le_bytes(*v))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8(b.to_vec()).unwrap_or_else(|_| {
        let letter = |b: &u8| match b {
            0xc0.. => char::from_u32(0x410 + u32::from(*b) - 0xc0).unwrap(),
            0xa8 => 'Ё',
            0xb8 => 'ё',
            _ => *b as char,
        };
        b.iter().map(letter).collect()
    })
}
/// The name of the scheme and the file for every state, as Install.inf tells.
fn scheme(text: &str) -> (String, BTreeMap<&'static str, String>) {
    let mut strings = vec![];
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.eq_ignore_ascii_case("[strings]")
        } else if let Some((k, v)) = line.split_once('=').filter(|_| inside) {
            let v = v.trim().trim_matches('"');
            strings.push((format!("%{}%", k.trim().to_lowercase()), v.to_owned()))
        }
    }
    let fill = |line: &str| {
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| Regex::new("%[^%]+%").unwrap());
        re.replace_all(line, |m: &regex::Captures| {
            let key = m[0].to_lowercase();
            let known = strings.iter().find(|(k, _)| *k == key);
            known.map_or(m[0].to_owned(), |(_, v)| v.clone())
        })
        .into_owned()
    };
    let (mut name, mut roles) = (String::new(), BTreeMap::new());
    let mut put = |role: &'static str, path: &str| {
        let file = path.trim().trim_matches('"');
        let file = file.rsplit(['\\', '/']).next().unwrap_or_default().trim();
        if !role.is_empty() && cursor(file) {
            roles.entry(role).or_insert_with(|| file.to_owned());
        }
    };
    for line in text.lines() {
        // HKCU,"Control Panel\Cursors\Schemes","Name",,"arrow.ani,help.ani,…"
        let low = line.to_lowercase();
        let Some(at) = low.find("control panel\\cursors") else {
            continue;
        };
        let line = fill(line.get(at..).unwrap_or_default());
        let mut parts = line.splitn(4, ',').map(|v| v.trim().trim_matches('"'));
        let (key, title) = (
            parts.next().unwrap_or_default().to_lowercase(),
            parts.next().unwrap_or_default(),
        );
        let value = parts.nth(1).unwrap_or_default();
        if key.ends_with("schemes") {
            name = title.to_owned();
            for (role, path) in SCHEME.iter().zip(value.split(',')) {
                put(role, path)
            }
            // The hand stands after two states that Talking does not use.
            put("hand", value.split(',').nth(14).unwrap_or_default())
        } else {
            let role = match title.to_lowercase().as_str() {
                "arrow" => "arrow",
                "hand" => "hand",
                "ibeam" => "text",
                "sizeall" => "move",
                "appstarting" => "work",
                "wait" => "wait",
                _ => "",
            };
            put(role, value)
        }
    }
    (name, roles)
}
fn stem(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or_default();
    let file = file.rsplit_once('.').map_or(file, |v| v.0).to_lowercase();
    file.replace(|c: char| !c.is_alphanumeric(), " ")
}
fn rules() -> &'static [(&'static str, Regex)] {
    static RE: std::sync::OnceLock<Vec<(&str, Regex)>> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        NAMES
            .iter()
            .map(|(role, words)| (*role, Regex::new(&format!("(?i){words}")).unwrap()))
            .collect()
    })
}
/// Two variants may lie in one folder: "Frieren link.ani" and "FrierenW link.ani".
/// What is left of a name without the word for its state tells them apart.
fn variants<'a>(paths: &[&'a str]) -> Vec<(String, Vec<&'a str>)> {
    let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut arrows = BTreeMap::new();
    for path in paths {
        let file = path.rsplit('/').next().unwrap_or_default();
        let file = file.rsplit_once('.').map_or(file, |v| v.0);
        let file = file.replace(|c: char| !c.is_alphanumeric(), " ");
        let Some((role, re)) = rules().iter().find(|(_, re)| re.is_match(&file)) else {
            continue;
        };
        let rest = re.replace_all(&file, " ");
        let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
        let rest = rest.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
        if *role == "arrow" {
            arrows.insert(rest.to_lowercase(), rest.to_owned());
        }
        groups.entry(rest.to_lowercase()).or_default().push(path)
    }
    groups.retain(|k, list| arrows.contains_key(k) && list.len() > 2);
    if groups.len() < 2 {
        return vec![(String::new(), paths.to_vec())];
    }
    groups
        .into_iter()
        .map(|(k, list)| (arrows[&k].clone(), list))
        .collect()
}
/// Without Install.inf only the names of files tell what they are for.
fn guess(paths: &[&str]) -> BTreeMap<&'static str, String> {
    let stems: Vec<_> = paths.iter().map(|p| stem(p)).collect();
    // The name of the set itself is not a hint: "Cross hearts normal.ani".
    let shared = |n: usize| {
        let head = stems[0].split(' ').take(n).collect::<Vec<_>>();
        head.len() == n && stems.iter().all(|s| s.split(' ').take(n).eq(head.clone()))
    };
    let skip = if stems.len() > 1 {
        (1..6).take_while(|n| shared(*n)).count()
    } else {
        0
    };
    let mut roles = BTreeMap::new();
    let mut spare = None;
    for (path, stem) in paths.iter().zip(&stems) {
        let stem = stem.split(' ').skip(skip).collect::<Vec<_>>().join(" ");
        match rules().iter().find(|(_, re)| re.is_match(&stem)) {
            Some((role, _)) if !role.is_empty() => {
                // "hand" is a link in one set and handwriting in another, where
                // the link has a file of its own.
                let link = *role == "hand" && stem.contains("link");
                if link || !roles.contains_key(role) {
                    roles.insert(*role, path.to_string());
                }
            }
            Some(_) => (),
            None => {
                spare.get_or_insert(path.to_string());
            }
        }
    }
    if let Some(v) = spare.filter(|_| !roles.contains_key("arrow")) {
        roles.insert("arrow", v);
    }
    roles
}
struct Set {
    name: String,
    /// The path in the archive for every state.
    files: BTreeMap<&'static str, String>,
}
/// One archive often has several variants, each in its own folder.
fn sets(files: &Files) -> Vec<Set> {
    let parent = |p: &str| p.rsplit_once('/').map_or("", |v| v.0).to_owned();
    let cursors: Vec<&str> = files
        .iter()
        .map(|f| f.0.as_str())
        .filter(|n| cursor(n))
        .collect();
    let mut found: Vec<Set> = vec![];
    let mut known = vec![];
    for (path, body) in files.iter().filter(|f| !cursor(&f.0)) {
        let (name, roles) = scheme(&words(body));
        let base = parent(path);
        let mut own = BTreeMap::new();
        for (role, file) in roles {
            let same = |p: &&&str| {
                (base.is_empty() || p.starts_with(&format!("{base}/")))
                    && p.rsplit('/')
                        .next()
                        .is_some_and(|v| v.to_lowercase() == file.to_lowercase())
            };
            if let Some(p) = cursors.iter().filter(same).min_by_key(|p| p.len()) {
                own.insert(role, p.to_string());
            }
        }
        if own.contains_key("arrow") {
            known.extend(own.values().map(|p| parent(p)));
            let name = if name.trim().is_empty() || name.contains('%') {
                base
            } else {
                name
            };
            found.push(Set { name, files: own })
        }
    }
    let mut rest: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for p in &cursors {
        let at = parent(p);
        if !known.contains(&at) {
            rest.entry(at).or_default().push(p)
        }
    }
    for (name, list) in rest {
        for (own, list) in variants(&list) {
            let files = guess(&list);
            if files.contains_key("arrow") {
                let name = if own.is_empty() { name.clone() } else { own };
                found.push(Set { name, files })
            }
        }
    }
    found.truncate(12);
    let mut taken: Vec<String> = vec![];
    for (i, set) in found.iter_mut().enumerate() {
        let last = set.name.rsplit('/').next().unwrap_or_default().trim();
        let mut name: String = last.chars().filter(|c| !c.is_control()).take(60).collect();
        if name.is_empty() {
            name = (i + 1).to_string()
        }
        if taken.contains(&name) {
            name += &format!(" {}", i + 1)
        }
        taken.push(name.clone());
        set.name = name
    }
    found
}
/// Keeps the sets. Files get names of Talking, those from the archive are never
/// used as paths.
pub fn store(files: &Files) -> Result<()> {
    let fresh = home().join("new-cursors");
    let _ = fs::remove_dir_all(&fresh);
    fs::create_dir_all(&fresh)?;
    let mut list = vec![];
    for set in sets(files) {
        let mut own = serde_json::Map::new();
        for (role, path) in &set.files {
            let Some((_, body)) = files.iter().find(|f| f.0 == *path) else {
                continue;
            };
            let Ok(ext @ ("ani" | "cur")) = skin::sniff(body) else {
                continue;
            };
            let name = format!("{}-{role}.{ext}", list.len());
            fs::write(fresh.join(&name), body)?;
            if skin::load(&fresh.join(&name)).is_ok() {
                own.insert((*role).into(), json!(name));
            }
        }
        if own.contains_key("arrow") {
            list.push(json!({"name":set.name,"files":own}))
        }
    }
    if list.is_empty() {
        let _ = fs::remove_dir_all(&fresh);
        bail!("Здесь нет курсоров .ani или .cur")
    }
    fs::write(
        fresh.join("pack.json"),
        serde_json::to_vec(&json!({"chosen":0,"sets":list}))?,
    )?;
    clear()?;
    fs::rename(fresh, dir())?;
    Ok(())
}
pub fn clear() -> Result<()> {
    if dir().exists() {
        fs::remove_dir_all(dir())?
    }
    Ok(())
}
/// Takes another variant of the set that is already here.
pub fn choose(name: &str) -> Result<()> {
    let mut pack = index().context("Набор курсоров не установлен")?;
    let names = names(&pack);
    let low = name.trim().to_lowercase();
    let at = names
        .iter()
        .position(|n| n.to_lowercase() == low)
        .with_context(|| format!("Такого варианта нет. Есть: {}", names.join(", ")))?;
    pack["chosen"] = json!(at);
    save(&dir().join("pack.json"), &serde_json::to_vec(&pack)?)
}
fn names(pack: &V) -> Vec<String> {
    let list = pack["sets"].as_array().into_iter().flatten();
    list.map(|v| s(v, "name").to_owned()).collect()
}
fn chosen(pack: &V) -> &V {
    &pack["sets"][pack["chosen"].as_u64().unwrap_or(0) as usize]
}
/// What is installed, for the model and for Settings.
pub fn info() -> V {
    let Some(pack) = index() else { return V::Null };
    let set = chosen(&pack);
    let states: Vec<_> = set["files"].as_object().into_iter().flatten().collect();
    let states: Vec<_> = states.iter().map(|(k, _)| k).collect();
    json!({"set":set["name"],"sets":names(&pack),"pictures":states})
}
/// The arrow of the chosen set and the pictures of its other states.
pub fn skin() -> Option<V> {
    let pack = index()?;
    let set = chosen(&pack);
    let mut all = serde_json::Map::new();
    for (role, file) in set["files"].as_object()? {
        if let Ok(v) = skin::load(&dir().join(file.as_str()?)) {
            all.insert(role.clone(), v);
        }
    }
    let mut arrow = all.remove("arrow")?;
    arrow["roles"] = V::Object(all);
    arrow["set"] = set["name"].clone();
    arrow["sets"] = json!(names(&pack));
    Some(arrow)
}
#[cfg(test)]
mod tests {
    use super::*;
    /// An animated cursor of two solid frames.
    fn ani(color: u8) -> Vec<u8> {
        let frame = |c: u8| {
            let mut b = vec![0, 0, 2, 0, 1, 0, 16, 16, 0, 0, 3, 0, 4, 0];
            let size = 40 + 16 * 16 * 4 + 16 * 4u32;
            b.extend(size.to_le_bytes());
            b.extend(22u32.to_le_bytes());
            for v in [40u32, 16, 32] {
                b.extend(v.to_le_bytes())
            }
            b.extend([1, 0, 32, 0]);
            b.extend([0; 24]);
            for _ in 0..256 {
                b.extend([c, color, 0, 255])
            }
            b.extend([0; 64]);
            b
        };
        let chunk = |id: &[u8], body: &[u8]| {
            let mut b = id.to_vec();
            b.extend((body.len() as u32).to_le_bytes());
            b.extend(body);
            b.resize(b.len().next_multiple_of(2), 0);
            b
        };
        let head: Vec<u8> = [36u32, 2, 2, 0, 0, 0, 0, 6, 1]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let mut list = b"fram".to_vec();
        list.extend(chunk(b"icon", &frame(0)));
        list.extend(chunk(b"icon", &frame(200)));
        let mut body = b"ACON".to_vec();
        body.extend(chunk(b"anih", &head));
        body.extend(chunk(b"rate", &[6, 0, 0, 0, 30, 0, 0, 0]));
        body.extend(chunk(b"LIST", &list));
        chunk(b"RIFF", &body)
    }
    const INF: &str = "[Version]\r\nsignature=\"$CHICAGO$\"\r\n[Scheme.Reg]\r\nHKCU,\"Control Panel\\Cursors\\Schemes\",\"%SCHEME_NAME%\",,\"%10%\\%CUR_DIR%\\%pointer%,%10%\\%CUR_DIR%\\%help%,%10%\\%CUR_DIR%\\%work%,%10%\\%CUR_DIR%\\%busy%,%10%\\%CUR_DIR%\\%cross%,%10%\\%CUR_DIR%\\%Text%,%10%\\%CUR_DIR%\\%Hand%,%10%\\%CUR_DIR%\\%unavailiable%,a.ani,b.ani,c.ani,d.ani,%10%\\%CUR_DIR%\\%move%,%10%\\%CUR_DIR%\\%alternate%,%10%\\%CUR_DIR%\\%link%\"\r\n[Strings]\r\nCUR_DIR = \"Cursors\\Frieren\"\r\nSCHEME_NAME = \"NAME\"\r\npointer = \"X normal.ani\"\r\nhelp = \"X help.ani\"\r\nwork = \"X work.ani\"\r\nbusy = \"X busy.ani\"\r\ntext = \"X text.ani\"\r\nhand = \"X hand.ani\"\r\nmove = \"X move.ani\"\r\nlink = \"X link.ani\"\r\n";
    const PARTS: [&str; 10] = [
        "alt", "busy", "hand", "help", "link", "move", "normal", "text", "vert", "work",
    ];
    fn both() -> Files {
        let mut files = vec![];
        for (n, x) in ["Frieren", "FrierenW"].iter().enumerate() {
            for (i, p) in PARTS.iter().enumerate() {
                files.push((format!("{x}/{x} {p}.ani"), ani((n * 100 + i) as u8)))
            }
            let inf = INF.replace("NAME", x).replace("\"X ", &format!("\"{x} "));
            files.push((format!("{x}/Install.inf"), inf.into_bytes()))
        }
        files
    }
    /// A zip of cursors that are nothing but zeros.
    fn bomb(count: u32, each: usize) -> Vec<u8> {
        use std::io::Write;
        let mut e = flate2::write::DeflateEncoder::new(vec![], Default::default());
        e.write_all(&vec![0; each]).unwrap();
        let data = e.finish().unwrap();
        let (mut zip, mut list) = (vec![], vec![]);
        for i in 0..count {
            let (name, head) = (format!("{i:04}.ani"), zip.len() as u32);
            let mut fields = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            fields.extend((data.len() as u32).to_le_bytes());
            fields.extend((each as u32).to_le_bytes());
            fields.extend([8, 0, 0, 0]);
            zip.extend(b"PK\x03\x04");
            zip.extend(&fields);
            zip.extend(name.bytes());
            zip.extend(&data);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&fields);
            list.extend([0; 10]);
            list.extend(head.to_le_bytes());
            list.extend(name.bytes());
        }
        let from = zip.len() as u32;
        zip.extend(&list);
        zip.extend(b"PK\x05\x06\0\0\0\0");
        zip.extend((count as u16).to_le_bytes());
        zip.extend((count as u16).to_le_bytes());
        zip.extend((list.len() as u32).to_le_bytes());
        zip.extend(from.to_le_bytes());
        zip.extend([0, 0]);
        zip
    }
    #[test]
    fn bombs() -> Result<()> {
        assert_eq!(unpack(&bomb(10, 1 << 20))?.len(), 10);
        let zip = bomb(300, 4 << 20);
        assert!(zip.len() < 2 << 20, "small outside");
        let why = unpack(&zip).unwrap_err().to_string();
        assert_eq!(why, HUGE);
        let dir = tempfile::tempdir()?;
        fs::create_dir(dir.path().join("in"))?;
        for i in 0..17 {
            let at = dir.path().join(format!("in/{i}.cur"));
            fs::File::create(at)?.set_len(EACH)?
        }
        assert_eq!(weight(dir.path()), 17 * EACH);
        assert!(folder_files(dir.path()).is_err());
        fs::remove_file(dir.path().join("in/0.cur"))?;
        assert_eq!(folder_files(dir.path())?.len(), 16);
        Ok(())
    }
    #[test]
    fn roles() {
        // Two variants in one archive, each with its own Install.inf.
        let files = both();
        let found = sets(&files);
        assert_eq!(found.len(), 2);
        for (set, x) in found.iter().zip(["Frieren", "FrierenW"]) {
            assert_eq!(set.name, x);
            assert_eq!(set.files.len(), 6, "{:?}", set.files);
            for (role, part) in [
                ("arrow", "normal"),
                ("hand", "link"),
                ("text", "text"),
                ("move", "move"),
                ("work", "work"),
                ("wait", "busy"),
            ] {
                assert_eq!(set.files[role], format!("{x}/{x} {part}.ani"))
            }
        }
        // The same without Install.inf: the names are enough.
        let bare: Files = files.into_iter().filter(|f| cursor(&f.0)).collect();
        let found = sets(&bare);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].files["hand"], "Frieren/Frieren link.ani");
        assert_eq!(found[0].files.len(), 6, "{:?}", found[0].files);
        // Both variants in one folder, one after another.
        let mut flat: Files = bare
            .iter()
            .map(|f| (f.0.rsplit('/').next().unwrap().to_owned(), f.1.clone()))
            .collect();
        flat.sort_by_key(|f| f.0.replace("W ", " "));
        let found = sets(&flat);
        assert_eq!(found.len(), 2);
        for (set, x) in found.iter().zip(["Frieren", "FrierenW"]) {
            assert_eq!((set.name.as_str(), set.files.len()), (x, 6));
            assert!(set.files.values().all(|f| f.starts_with(&format!("{x} "))))
        }
    }
    #[test]
    fn names_of_files() {
        let g = |list: &[&str]| guess(list);
        let v = g(&[
            "Cross Hearts Normal Select.cur",
            "Cross Hearts Link Select.cur",
            "Cross Hearts Unavailable.cur",
            "Cross Hearts Precision Select.cur",
        ]);
        assert_eq!(v["arrow"], "Cross Hearts Normal Select.cur");
        assert_eq!(v["hand"], "Cross Hearts Link Select.cur");
        assert_eq!(v.len(), 2);
        assert_eq!(
            g(&["Обычный.ani", "Выбор ссылки.ani"])["hand"],
            "Выбор ссылки.ani"
        );
        assert_eq!(g(&["mita.ani"])["arrow"], "mita.ani");
        assert_eq!(
            g(&["up_arrow.cur", "arrow.cur", "app-starting.cur"])["arrow"],
            "arrow.cur"
        );
        // Names from a real set, where the second variant is not complete.
        let mut real = vec![];
        for part in ["normal", "busy", "text", "hand", "link", "move", "dgn1"] {
            real.push(format!("Frieren Cursor-Frieren {part}.ani"));
            if part != "move" && part != "dgn1" {
                real.push(format!("Frieren Winter Cursor-FrierenW {part}.ani"))
            }
        }
        let real: Vec<&str> = real.iter().map(|v| v.as_str()).collect();
        let both = variants(&real);
        assert_eq!(both.len(), 2);
        assert_eq!(both[1].0, "Frieren Winter Cursor FrierenW");
        assert_eq!(guess(&both[0].1).len(), 5);
        assert_eq!(
            guess(&both[1].1)["hand"],
            "Frieren Winter Cursor-FrierenW link.ani"
        );
        // Old encodings of Install.inf.
        assert_eq!(words(b"\xcc\xe8\xf2\xe0"), "Мита");
        assert_eq!(words(b"\xff\xfeA\0b\0"), "Ab");
    }
    #[test]
    fn whole_set() -> Result<()> {
        let place = tempfile::tempdir()?;
        let mut files = both();
        // Junk under the name of a cursor is dropped, not worn.
        files[1].1 = b"<html>".to_vec();
        for (name, body) in &files {
            save(&place.path().join("My set").join(name), body)?
        }
        skin::store(&skin::obtain(&place.path().to_string_lossy())?)?;
        let v = skin::skin("file");
        assert_eq!(v["sets"], json!(["Frieren", "FrierenW"]));
        assert_eq!(v["ms"], json!([100, 500]));
        let states = |v: &V| v["roles"].as_object().unwrap().len();
        assert_eq!(states(&v), 4);
        choose("frierenw")?;
        assert_eq!(info()["set"], "FrierenW");
        assert_eq!(states(&skin::skin("file")), 5);
        assert!(choose("Fern").is_err());
        // One picture takes the place of the set.
        skin::store(&skin::Found::One(ani(3)))?;
        assert!(info().is_null() && !skin::skin("file").is_null());
        assert!(skin::store(&skin::Found::Many(vec![])).is_err());
        assert!(!skin::skin("file").is_null());
        Ok(())
    }
    #[test]
    fn pictures() -> Result<()> {
        let place = tempfile::tempdir()?;
        let path = place.path().join("a.ani");
        fs::write(&path, ani(9))?;
        let v = skin::load(&path)?;
        assert_eq!(v["src"].as_array().unwrap().len(), 2);
        assert_eq!(v["ms"], json!([100, 500]));
        assert_eq!((v["x"].as_u64(), v["y"].as_u64()), (Some(3), Some(4)));
        Ok(())
    }
}
