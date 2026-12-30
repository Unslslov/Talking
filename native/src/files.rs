//! Finds files and folders on this computer by name. Only names, sizes and dates
//! are read, never the content.
use super::*;
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Storage::FileSystem::GetDriveTypeW, System::Com::CoTaskMemFree, UI::Shell::*,
};
pub fn plan_folders() -> V {
    json!({"downloads":known(&FOLDERID_Downloads),"documents":known(&FOLDERID_Documents),"desktop":known(&FOLDERID_Desktop)})
}
const MOST: usize = 40;
/// The user's own folder, such as Downloads, wherever it has been moved.
pub fn known(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        text.ok().map(PathBuf::from)
    }
}
/// Where people keep things comes first, whole drives come last.
fn places() -> Vec<PathBuf> {
    let mut list: Vec<_> = [
        &FOLDERID_Downloads,
        &FOLDERID_Desktop,
        &FOLDERID_Documents,
        &FOLDERID_Pictures,
        &FOLDERID_Videos,
        &FOLDERID_Music,
        &FOLDERID_Profile,
    ]
    .into_iter()
    .filter_map(known)
    .collect();
    if let Some(windows) = std::env::var_os("SystemRoot") {
        list.push(PathBuf::from(windows).join("Cursors"))
    }
    // A drive of another computer may answer for minutes.
    let own =
        |p: &String| unsafe { matches!(GetDriveTypeW(&windows::core::HSTRING::from(p)), 2 | 3) };
    let drives = ('C'..='Z').map(|c| format!("{c}:\\")).filter(own);
    list.extend(drives.map(PathBuf::from));
    list
}
/// Folders of Windows and of programs: thousands of files, none of the user's.
fn dull(name: &str) -> bool {
    name.starts_with(['.', '$'])
        || matches!(
            name.to_lowercase().as_str(),
            "windows"
                | "appdata"
                | "programdata"
                | "program files"
                | "program files (x86)"
                | "node_modules"
                | "system volume information"
                | "recovery"
                | "windowsapps"
                | "__pycache__"
        )
}
struct Found {
    score: u8,
    time: u64,
    folder: bool,
    size: u64,
    path: PathBuf,
}
/// How well a name fits: every word of one of the variants must be in it.
fn score(name: &str, variants: &[Vec<String>]) -> u8 {
    let name = name.to_lowercase().replace('ё', "е");
    let stem = name.rsplit_once('.').map_or(&*name, |v| v.0);
    variants
        .iter()
        .map(|words| {
            if !words.iter().all(|w| name.contains(w.as_str())) {
                0
            } else if words.join(" ") == name || words.join(" ") == stem {
                3
            } else if stem.starts_with(words[0].as_str()) {
                2
            } else {
                1
            }
        })
        .max()
        .unwrap_or(0)
}
/// Goes through folders level by level, so what lies near is found first.
fn search(
    places: &[PathBuf],
    text: &str,
    stop: &AtomicBool,
    limit: Duration,
) -> (Vec<Found>, bool) {
    let begin = Instant::now();
    let variants: Vec<Vec<String>> = text
        .split('|')
        .map(|v| {
            let v = v.to_lowercase().replace('ё', "е");
            v.split_whitespace().map(str::to_owned).collect()
        })
        .filter(|v: &Vec<_>| !v.is_empty())
        .collect();
    let mut found: Vec<Found> = vec![];
    let mut seen = std::collections::HashSet::new();
    for place in places {
        let mut queue = VecDeque::from([place.clone()]);
        while let Some(dir) = queue.pop_front() {
            if stop.load(SeqCst) || begin.elapsed() > limit {
                return (found, false);
            }
            if !seen.insert(dir.clone()) {
                continue;
            }
            for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let Ok(info) = item.metadata() else { continue };
                // A link may lead in a circle or to another computer.
                if info.file_type().is_symlink() {
                    continue;
                }
                let name = item.file_name().to_string_lossy().into_owned();
                let (path, folder) = (item.path(), info.is_dir());
                let score = score(&name, &variants);
                if score > 0 && !name.starts_with('$') && !found.iter().any(|f| f.path == path) {
                    found.push(Found {
                        score,
                        time: stamp(&info),
                        folder,
                        size: info.len(),
                        path: path.clone(),
                    })
                }
                if folder && !dull(&name) {
                    queue.push_back(path)
                }
            }
            if found.len() > 2000 {
                return (found, false);
            }
        }
    }
    (found, true)
}
fn stamp(info: &fs::Metadata) -> u64 {
    let time = info.modified().unwrap_or(UNIX_EPOCH);
    time.duration_since(UNIX_EPOCH).map_or(0, |v| v.as_secs())
}
fn describe(list: &[Found]) -> V {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |v| v.as_secs());
    let age = |time: u64| match now.saturating_sub(time) {
        v if v < 3600 => format!("{} мин назад", v / 60),
        v if v < 86400 => format!("{} ч назад", v / 3600),
        v => format!("{} дн назад", v / 86400),
    };
    let size = |v: u64| match v {
        0..=1_048_575 => format!("{} КБ", v.div_ceil(1024)),
        _ => format!("{} МБ", v >> 20),
    };
    list.iter()
        .take(MOST)
        .map(|f| {
            let what = if f.folder {
                "папка".into()
            } else {
                size(f.size)
            };
            json!([f.path.to_string_lossy(), what, age(f.time)])
        })
        .collect()
}
/// What is in a folder, new things first.
fn content(dir: &Path) -> Result<V> {
    let mut list: Vec<Found> = fs::read_dir(dir)
        .context("Папка не открывается")?
        .flatten()
        .filter_map(|e| {
            let info = e.metadata().ok()?;
            Some(Found {
                score: 0,
                time: stamp(&info),
                folder: info.is_dir(),
                size: info.len(),
                path: e.path(),
            })
        })
        .collect();
    list.sort_by_key(|f| std::cmp::Reverse(f.time));
    Ok(json!({"folder":dir.to_string_lossy(),"total":list.len(),"items":describe(&list)}))
}
/// A full path shows what is inside, any other words are looked for. Without
/// words it shows the newest downloads.
pub fn look(rt: &Runtime, text: &str) -> Result<V> {
    let text = text.trim().trim_matches('"');
    rt.approve(&format!("Посмотреть файлы на этом компьютере?\n{text}"))?;
    if text.is_empty() {
        return content(&known(&FOLDERID_Downloads).context("Папка не открывается")?);
    }
    if text.get(1..2) == Some(":") || text.contains(['\\', '/']) {
        let path = skin::local(text)?;
        let info = fs::metadata(&path).context("Файл не найден")?;
        if info.is_dir() {
            return content(&path);
        }
        let one = Found {
            score: 0,
            time: stamp(&info),
            folder: false,
            size: info.len(),
            path,
        };
        return Ok(json!({"items":describe(&[one])}));
    }
    rt.note(format!("Ищу на компьютере · {text}"));
    let (mut found, whole) = search(&places(), text, &rt.stop, Duration::from_secs(12));
    check(&rt.stop)?;
    found.sort_by_key(|f| std::cmp::Reverse((f.score, f.time)));
    Ok(json!({"found":describe(&found),"total":found.len(),"whole_computer":whole}))
}
// Query the shell view, not the title: two directories may have the same leaf.
// No shell paths are interpolated as code or returned to the model.
fn explorer_shows(path: &Path, folder: bool, stop: &AtomicBool) -> Result<bool> {
    let mut command = process::cmd("powershell.exe");
    command
        .env("TALKING_REVEAL_TARGET", path)
        .env("TALKING_REVEAL_FOLDER", if folder { "1" } else { "0" })
        .args([
            "-NonInteractive",
            "-NoProfile",
            "-Command",
            r#"
$target = $env:TALKING_REVEAL_TARGET
$shell = New-Object -ComObject Shell.Application
for ($n = 0; $n -lt 12; $n++) {
    foreach ($view in $shell.Windows()) {
        try {
            if ([IO.Path]::GetFileName($view.FullName) -ne 'explorer.exe') { continue }
            $doc = $view.Document
            if ($env:TALKING_REVEAL_FOLDER -eq '1') {
                if ($doc.Folder.Self.Path.TrimEnd('\') -eq $target.TrimEnd('\')) { exit 0 }
            } else {
                foreach ($item in $doc.SelectedItems()) {
                    if ($item.Path -eq $target) { exit 0 }
                }
            }
        } catch { continue }
    }
    Start-Sleep -Milliseconds 160
}
exit 1
"#,
        ]);
    let found = process::run(&mut command, vec![], stop, 5).is_ok();
    check(stop)?;
    Ok(found)
}
/// Shows a file or a folder in Explorer. Nothing is run.
pub fn reveal(rt: &Runtime, text: &str) -> Result<V> {
    use std::os::windows::process::CommandExt;
    let path = skin::local(text.trim())?;
    let info = fs::metadata(&path).context("Файл не найден")?;
    rt.approve(&format!("Показать в Проводнике?\n{}", path.display()))?;
    let mut c = process::cmd("explorer.exe");
    if info.is_dir() {
        c.arg(&path);
    } else {
        // Explorer wants the quotes after the comma, not around everything.
        c.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    c.spawn()?;
    if explorer_shows(&path, info.is_dir(), &rt.stop)? {
        Ok(json!({"shown":path.to_string_lossy(),"selectionVerified":true}))
    } else {
        Ok(json!({"selectionVerified":false}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unobserved_explorer_path_is_not_success() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(!explorer_shows(
            &dir.path().join("not-shown.txt"),
            false,
            &AtomicBool::new(false)
        )?);
        Ok(())
    }
    #[test]
    fn finds() -> Result<()> {
        let place = tempfile::tempdir()?;
        let root = place.path();
        for name in [
            "frieren-cursors.zip",
            "deep/er/Курсоры Фрирен/Frieren normal.ani",
            "node_modules/frieren.js",
            "other.txt",
        ] {
            save(&root.join(name), b"x").with_context(|| name.to_owned())?
        }
        let stop = AtomicBool::new(false);
        let look = |text: &str| {
            let (mut list, whole) = search(&[root.into()], text, &stop, Duration::from_secs(9));
            assert!(whole);
            list.sort_by_key(|f| std::cmp::Reverse(f.score));
            let name = |f: &Found| f.path.file_name().unwrap().to_string_lossy().into_owned();
            list.iter().map(name).collect::<Vec<_>>()
        };
        assert_eq!(look("frieren").len(), 2);
        assert_eq!(look("Frieren normal")[0], "Frieren normal.ani");
        assert_eq!(look("фрирен курсоры"), ["Курсоры Фрирен"]);
        assert_eq!(look("фрирен|frieren").len(), 3);
        assert!(look("нет такого").is_empty() && look(" | ").is_empty());
        let all = content(root)?;
        assert_eq!(all["total"], 4);
        // The time is over at once, and what is found so far is given.
        assert!(!search(&[root.into()], "x", &stop, Duration::ZERO).1);
        Ok(())
    }
}
