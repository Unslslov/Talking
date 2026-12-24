use super::*;

pub fn register() -> Result<V> {
    let p = home().join("Chrome/native-host.json");
    let exe = bridge();
    ensure!(exe.exists(), "Собери talking-bridge.exe");
    save(
        &p,
        &serde_json::to_vec(
            &json!({"name":"local.talking.chrome","description":"Talking for Chrome","path":exe,"type":"stdio","allowed_origins":[talking::origin()?]}),
        )?,
    )?;
    process::run(
        process::cmd("reg.exe")
            .args([
                "add",
                r"HKCU\Software\Google\Chrome\NativeMessagingHosts\local.talking.chrome",
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
            ])
            .arg(p)
            .arg("/f"),
        vec![],
        &AtomicBool::new(false),
        10,
    )?;
    Ok(json!(
        "Обработчик зарегистрирован. Перезагрузи расширение Talking."
    ))
}
pub fn chrome(a: V) -> Result<V> {
    let result = talking::request("chrome", a)
        .context("Проверь расширение Talking в Chrome и регистрацию обработчика")?;
    if let Some(msg) = result["error"].as_str() {
        bail!("{msg}")
    }
    Ok(result)
}
pub fn chrome_step(rt: &Runtime, q: V) -> Result<V> {
    let (tx, rx) = mpsc::channel();
    let stop = rt.stop.clone();
    thread::spawn(move || {
        if check(&stop).is_ok() {
            let _ = tx.send(chrome(q));
        }
    });
    loop {
        check(&rt.stop)?;
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(v) => return v,
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Связь с Chrome прервана"),
            _ => (),
        }
    }
}
/// Downloads a cursor or a set with the user's sign-ins, as the page itself would
/// do it. Sites often refuse a file to anyone else.
pub fn bring(rt: &Runtime, sid: &str, link: &str) -> Result<skin::Found> {
    if link == "download" {
        // Chrome knows the file. Without it the usual folder is looked through.
        return match chrome_step(rt, json!({"session":sid,"action":"download"})) {
            Ok(v) if v["path"].is_string() => skin::obtain(s(&v, "path")),
            Ok(v) if s(&v, "link").starts_with("https://") => bring(rt, sid, s(&v, "link")),
            Ok(_) => skin::obtain(link),
            Err(e) => {
                check(&rt.stop)?;
                skin::obtain(link).map_err(|_| e)
            }
        };
    }
    if !link.starts_with("https://") {
        return skin::obtain(link);
    }
    let file = || -> Result<Vec<u8>> {
        let mut bytes = vec![];
        loop {
            let q = json!({"session":sid,"action":"file","text":link,"from":bytes.len()});
            let part = chrome_step(rt, q)?;
            let size = part["size"].as_u64().context("Обнови расширение")? as usize;
            ensure!(size <= pack::MOST, "Архив с курсорами до 30 МБ");
            let next = skin::decode(s(&part, "data"))?;
            ensure!(!next.is_empty(), "Файл не скачался");
            bytes.extend(next);
            if bytes.len() >= size {
                return Ok(bytes);
            }
        }
    };
    let refused = match file() {
        Ok(b) if pack::archive(&b) => return Ok(skin::Found::One(b)),
        Ok(b) => match skin::sniff(&b) {
            Ok(_) => return Ok(skin::Found::One(b)),
            Err(e) => e,
        },
        Err(e) => e,
    };
    check(&rt.stop)?;
    // The reason that Chrome gives says more than the one of a bare request.
    skin::obtain(link)
        .and_then(|v| match &v {
            skin::Found::One(b) if !pack::archive(b) => skin::sniff(b).map(|_| v),
            _ => Ok(v),
        })
        .map_err(|_| refused)
}
/// Makes sure that Chrome runs the version of the extension from the project.
/// Since 1.4.0 it reloads itself, an older one needs the user.
pub fn refresh(rt: &Runtime) -> Result<()> {
    let text = fs::read_to_string(root().join("chrome_extension/manifest.json"))?;
    let wanted = serde_json::from_str::<V>(&text)?["version"].clone();
    let version = || chrome_step(rt, json!({"action":"ping"})).map(|v| v["version"].clone());
    let current = version()?;
    if current == wanted {
        return Ok(());
    }
    if current.is_string() {
        rt.note("Обновляю расширение Chrome");
        let _ = chrome_step(rt, json!({"action":"reload"}));
        for _ in 0..12 {
            check(&rt.stop)?;
            thread::sleep(Duration::from_millis(500));
            if version().is_ok_and(|v| v == wanted) {
                return Ok(());
            }
        }
    }
    bail!("Расширение Talking в Chrome устарело. Открой chrome://extensions и нажми круглую стрелку на карточке Talking")
}
pub fn saved_label(name: &str) -> Option<(String, bool)> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let m=RE.get_or_init(||Regex::new(r#"(?i)^(?:группа(?: вкладок)?|(?:tab )?group)\s+[«"“](.+?)[»"”]\s*[:,].*?(закрытая|закрыта|открытая|открыта|closed|open)\s*$"#).unwrap()).captures(name.trim())?;
    Some((
        norm(&m[1]),
        norm(&m[2]).starts_with("закры") || norm(&m[2]) == "closed",
    ))
}
pub fn group(rt: &Runtime, a: &V, task: &str) -> Result<String> {
    let op = s(a, "operation");
    let name = s(a, "text").trim();
    ensure!(
        matches!(op, "expand" | "collapse" | "list")
            && (op == "list" || !name.is_empty() && norm(task).contains(&norm(name))),
        "Уточни название группы Chrome"
    );
    rt.approve(&format!(
        "Группы Chrome · {} {name}",
        match op {
            "list" => "показать список",
            "expand" => "раскрыть",
            _ => "свернуть",
        }
    ))?;
    let call = |action: &str| {
        check(&rt.stop)?;
        chrome_step(rt, json!({"action":action,"text":name}))
    };
    if op == "list" {
        let groups = call("groups")?;
        let list = groups["groups"].as_array().context("Обнови расширение")?;
        if list.is_empty() {
            return Ok("Открытых групп нет.".into());
        }
        return Ok(list
            .iter()
            .map(|g| {
                let state = if g["collapsed"] == true {
                    "свёрнута"
                } else {
                    "раскрыта"
                };
                format!("{} · {}", s(g, "title"), tr(state))
            })
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let mut result = call(&format!("group_{op}"))?;
    if result["state"] == "missing" && op == "expand" {
        let ui = UIAutomation::new()?;
        let mut found = vec![];
        for t in windows()? {
            check(&rt.stop)?;
            let h = hwnd(t.h);
            if class(h) != "Chrome_WidgetWin_1"
                || !process_name(t.pid)
                    .unwrap_or_default()
                    .eq_ignore_ascii_case("chrome")
            {
                continue;
            }
            let Ok(root) = ui.element_from_handle(t.h.into()) else {
                continue;
            };
            let Ok(items) =
                root.find_all(TreeScope::Descendants, &ui.get_control_view_condition()?)
            else {
                continue;
            };
            for e in items {
                if e.get_control_type().ok() == Some(ControlType::Button)
                    && saved_label(&e.get_name().unwrap_or_default()) == Some((norm(name), true))
                    && e.is_offscreen().ok() == Some(false)
                    && ancestry(&ui, &e, h, true).unwrap_or(false)
                {
                    found.push((t.clone(), e))
                }
            }
        }
        if found.len() > 1 && result["bounds"].as_array().is_some_and(|b| b.len() == 4) {
            found.retain(|(t, _)| {
                rect(hwnd(t.h)).is_ok_and(|r| {
                    [r.left, r.top, r.right - r.left, r.bottom - r.top]
                        .iter()
                        .enumerate()
                        .all(|(i, x)| {
                            result["bounds"][i]
                                .as_i64()
                                .is_some_and(|v| v.abs_diff(*x as i64) <= 24)
                        })
                })
            })
        }
        ensure!(
            found.len() == 1,
            "Не удалось однозначно определить группу «{name}» на панели Chrome"
        );
        let (t, e) = found.pop().unwrap();
        check(&rt.stop)?;
        ensure!(
            saved_label(&e.get_name()?) == Some((norm(name), true))
                && e.is_enabled()?
                && ancestry(&ui, &e, t.valid()?, true)?,
            "Группа изменилась"
        );
        if let Some(legacy) = e
            .get_pattern::<UILegacyIAccessiblePattern>()
            .ok()
            .filter(|v| v.get_default_action().is_ok_and(|s| !s.is_empty()))
        {
            legacy.do_default_action()?
        } else {
            e.get_pattern::<UIInvokePattern>()?.invoke()?
        }
        for _ in 0..6 {
            thread::sleep(Duration::from_millis(450));
            if call("group_status")?["state"] != "missing" {
                result = call("group_expand")?;
                break;
            }
        }
    }
    Ok(match s(&result, "state") {
        "active" => "В группе активная вкладка. Оставил её открытой.".into(),
        "expanded" if op == "expand" => format!("Группа «{name}» раскрыта."),
        "collapsed" if op == "collapse" => format!("Группа «{name}» свёрнута."),
        "ambiguous" => format!("Несколько групп «{name}». Уточни название."),
        _ => "Chrome не подтвердил изменение. Действие не повторял.".into(),
    })
}
