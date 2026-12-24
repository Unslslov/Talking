use super::*;
use std::collections::BTreeMap;
fn list() -> Result<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    for (dir, extensions) in [
        ("", "md yml"),
        ("chrome_extension", "html js json"),
        ("native", "html toml ts sh"),
        ("native/prompts", "txt"),
        ("native/ui", "ts css"),
        ("native/src", "rs"),
    ] {
        let folder = root().join(dir);
        if !folder.is_dir() || folder.canonicalize()? != root().canonicalize()?.join(dir) {
            continue;
        }
        for entry in fs::read_dir(folder)? {
            let e = entry?;
            let p = e.path();
            if !e.file_type()?.is_file()
                || e.metadata()?.len() > 256000
                || e.file_name().to_string_lossy().starts_with('.')
            {
                continue;
            }
            if extensions
                .split_whitespace()
                .any(|x| Some(x) == p.extension().and_then(|t| t.to_str()))
            {
                files.insert(
                    p.strip_prefix(root())?.to_string_lossy().replace('\\', "/"),
                    p,
                );
            }
        }
    }
    Ok(files)
}
fn content(b: &[u8]) -> Result<String> {
    Ok(std::str::from_utf8(b)?
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n"))
}
pub fn tool(rt: &Runtime, name: &str, a: &V) -> Result<V> {
    let files = list()?;
    if name == "list_sources" {
        let mut out = json!({});
        for (k, p) in files {
            out[k] = json!(fs::read_to_string(p)?.lines().count())
        }
        return Ok(json!({"files":out}));
    }
    // A change is complete only when every place that knows about it is found.
    if name == "search_sources" {
        let text = s(a, "text").to_lowercase();
        ensure!(text.trim().chars().count() > 1, "Укажи, что искать");
        let (mut found, mut total) = (vec![], 0);
        for (path, p) in files {
            for (i, line) in content(&fs::read(p)?)?.lines().enumerate() {
                if line.to_lowercase().contains(&text) {
                    total += 1;
                    if found.len() < 80 {
                        let line: String = line.trim().chars().take(180).collect();
                        found.push(json!([path, i + 1, line]))
                    }
                }
            }
        }
        return Ok(json!({"found":found,"total":total}));
    }
    let path = s(a, "path");
    let f = files.get(path).context("Выбери файл из list_sources")?;
    let raw = fs::read(f)?;
    let text = content(&raw)?;
    if name == "read_source" {
        let start = a["start"].as_u64().unwrap_or(1) as usize;
        let n = a["lines"].as_u64().unwrap_or(80) as usize;
        ensure!(start > 0 && (1..=200).contains(&n), "Диапазон строк");
        let body: String = text
            .split_inclusive('\n')
            .skip(start - 1)
            .take(n)
            .flat_map(str::chars)
            .take(24000)
            .collect();
        return Ok(json!({"path":path,"start":start,"total":text.lines().count(),"content":body}));
    }
    let backup = home().join("mcp-backups").join(path);
    let bytes = if name == "restore_source" {
        fs::read(&backup)?
    } else {
        let old = s(a, "old").replace("\r\n", "\n");
        ensure!(
            !old.is_empty() && text.matches(&old).count() == 1,
            "Нужен один точный фрагмент"
        );
        let new = a["new"].as_str().context("new")?.replace("\r\n", "\n");
        let mut next = text.replacen(&old, &new, 1);
        if raw.windows(2).any(|s| s == b"\r\n") {
            next = next.replace('\n', "\r\n")
        }
        if raw.starts_with(b"\xef\xbb\xbf") {
            next.insert(0, '\u{feff}')
        }
        next.into_bytes()
    };
    let next = content(&bytes)?;
    ensure!(
        bytes.len() <= 256000 && next != text && !next.trim().is_empty(),
        "Пустое или слишком большое изменение"
    );
    if path.ends_with(".json") {
        serde_json::from_str::<V>(&next)?;
    }
    let diff = similar::TextDiff::from_lines(&text, &next)
        .unified_diff()
        .header(path, path)
        .to_string();
    ensure!(
        rt.ask(&format!("Изменение кода · {path}\n{diff}"), None, false)? == "yes",
        "Отменено"
    );
    ensure!(
        list()?.get(path) == Some(f) && fs::read(f)? == raw,
        "Файл изменился"
    );
    save(&backup, &raw)?;
    save(f, &bytes)?;
    Ok(
        json!({"applied":true,"restart_required":true,"rebuild_required":path.starts_with("native/")}),
    )
}
