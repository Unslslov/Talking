use super::*;
use regex::Regex;
use trust::Trust;
pub fn row<'a>(state: &'a V, a: &V) -> Option<&'a V> {
    let id = a["id"].as_u64()?;
    state["controls"].as_array()?.iter().find(|r| r[0] == id)
}
const EFFECTS: [&str; 5] = ["delete", "edit", "launch", "image", "send"];
/// What the model may declare. Payments and access always go through the user.
const DECLARED: [&str; 7] = ["delete", "edit", "launch", "image", "send", "pay", "access"];
fn banned<'a>(options: &V, mode: &str) -> Vec<&'a str> {
    EFFECTS
        .into_iter()
        .filter(|k| options[format!("no_{k}")] == true && (mode != "chrome" || *k == "send"))
        .collect()
}
/// These two may be allowed for good in one place, see trust.rs.
pub const SEND: &str = "Отправка сообщения";
pub const DELETE: &str = "Удаление";
pub fn rules(p: &V, mode: &str) -> String {
    let mut out = String::new();
    if p["background"] == true && matches!(mode, "computer" | "window") {
        out.push_str(" Работай в фоне: у тебя своя виртуальная мышь и ввод, они не трогают мышь и фокус пользователя. focus и сочетания клавиш недоступны. ")
    }
    if (p["pause"] == true || p["ask_new"] == true) && mode != "ubuntu" {
        out.push_str(r#" Если шаг отправляет сообщение или публикует, добавь в него "effects":["send"], удаляет данные "effects":["delete"], оплачивает, заказывает или подписывает "effects":["pay"], меняет доступ, безопасность, вход в аккаунт или устанавливает программу "effects":["access"]. Talking сам спросит пользователя. "#)
    }
    let blocked = banned(p, mode);
    if !blocked.is_empty() {
        out+=&format!(" Запрещены {blocked:?}. В каждый click, fill, point, type, key, enter, terminal включай массив effects со всеми последствиями шага (delete удаление файлов, edit запись файлов, send отправка сообщения, launch запуск программы, image снимок). Для навигации и поиска effects=[]. Если последствия неясны, заверши через done. ")
    }
    out
}
fn label(mode: &str, a: &V, state: &V) -> String {
    let column = if matches!(mode, "computer" | "window") {
        2
    } else {
        1
    };
    row(state, a)
        .and_then(|r| r[column].as_str())
        .or_else(|| a["under"].as_str())
        .unwrap_or("")
        .to_lowercase()
}
const WORDS: [(&str, &str); 5] = [
    (
        "delete",
        r"delete|erase|remove|uninstall|discard|clear all|empty|move to trash|удал\w*|стереть|очистить|деинсталл\w*|в корзину|сбросить",
    ),
    (
        "edit",
        r"save|overwrite|rename|сохран\w*|переимен\w*|перезапис\w*",
    ),
    (
        "send",
        r"send|post|publish|reply|submit|comment|tweet|отправ\w*|опубликов\w*|ответить|комментировать|разместить|выложить",
    ),
    (
        "pay",
        r"pay|buy|purchase|checkout|place order|order now|subscribe|donate|transfer|оплат\w*|купить|покупк\w*|оформить\w*|заказать|подписаться|перевести|пополнить|пожертвовать",
    ),
    (
        "access",
        r"install|authorize|grant access|allow access|sign out|log out|change password|установить|предоставить доступ|разрешить доступ|выйти из аккаунта|сменить пароль|изменить пароль",
    ),
];
const AGREE: &str = r"ok|ок|yes|да|confirm|continue|next|proceed|accept|agree|done|подтвер\w*|продолж\w*|далее|принять|соглас\w*|готово|применить";
/// Risks of the current page or dialog, whatever the button is called.
fn place(state: &V) -> Vec<&'static str> {
    let head = format!("{} {}", s(state, "url"), s(state, "title")).to_lowercase();
    let mut text = head.clone();
    let rows = state["controls"].as_array().map_or(0, Vec::len);
    // Only a short dialog is read as a whole, a long page mentions everything.
    if rows <= 25 {
        for r in state["controls"].as_array().into_iter().flatten() {
            for cell in r.as_array().into_iter().flatten().filter_map(V::as_str) {
                text.push(' ');
                text += &cell.to_lowercase()
            }
        }
    }
    let has = |value: &str, pat: &str| Regex::new(pat).unwrap().is_match(value);
    let mut out = vec![];
    if has(
        &head,
        r"checkout|payment|billing|paypal|stripe|yookassa|/cart|/pay\b|bank|банк|оплат|корзина заказа|оформление заказа|касса",
    ) || has(&text, r"номер карты|card number|\bcvv\b|\bcvc\b")
    {
        out.push("pay")
    }
    if has(
        &text,
        r"безвозвратн|навсегда|permanently|cannot be undone|нельзя отменить|нельзя будет отменить|удалить (?:этот|эту|эти|файл|папк|выбран)|are you sure you want to delete",
    ) {
        out.push("delete")
    }
    out
}
/// A payment card number with a valid check digit.
fn card(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    Regex::new(r"\d{13,19}")
        .unwrap()
        .find_iter(&compact)
        .any(|m| {
            m.as_str()
                .bytes()
                .rev()
                .enumerate()
                .map(|(i, b)| {
                    let n = (b - b'0') as u32 * if i % 2 == 1 { 2 } else { 1 };
                    if n > 9 {
                        n - 9
                    } else {
                        n
                    }
                })
                .sum::<u32>()
                % 10
                == 0
        })
}
pub(crate) fn detect(mode: &str, a: &V, state: &V) -> Vec<&'static str> {
    let op = s(a, "action");
    let label = label(mode, a, state);
    let mut effects = vec![];
    if op == "screenshot" {
        effects.push("image")
    }
    if matches!(op, "launch" | "terminal") {
        effects.push("launch")
    }
    // Windows itself does not let the agent's terminal delete or go online, so
    // there is no need to guess by the words of a command.
    if op == "terminal" && mode != "ubuntu" {
        return effects;
    }
    if matches!(op, "click" | "fill" | "type" | "key" | "enter" | "terminal") || pc::pointing(op) {
        for effect in a["effects"].as_array().into_iter().flatten() {
            if let Some(k) = DECLARED.into_iter().find(|k| effect == k) {
                effects.push(k)
            }
        }
        let text = s(a, "text").trim().to_lowercase();
        let has = |value: &str, pat: &str| Regex::new(pat).unwrap().is_match(value);
        if op == "click" || pc::pointing(op) && !matches!(op, "scroll" | "hover") {
            for (k, words) in WORDS {
                if has(&label, &format!(r"\b(?:{words})\b")) {
                    effects.push(k)
                }
            }
        }
        // The second level looks at the place. A plain "OK" or an unnamed spot is
        // harmless in a player and risky in a checkout or a delete dialog.
        let firm = matches!(op, "enter" | "point" | "double" | "drag" | "click")
            || op == "key" && matches!(text.as_str(), "enter" | "space" | "ctrl+enter");
        if firm {
            let vague = label.trim().is_empty() || has(&label, &format!(r"\b(?:{AGREE})\b"));
            if vague || matches!(op, "enter" | "key") {
                effects.extend(place(state))
            }
        }
        if matches!(op, "fill" | "type") && card(&text) {
            effects.push("pay")
        }
        if op == "key" {
            if matches!(text.as_str(), "ctrl+s" | "ctrl+shift+s") {
                effects.push("edit")
            }
            if matches!(text.as_str(), "delete" | "del" | "shift+delete") {
                effects.push("delete")
            }
        }
        if (op == "enter" || op == "key" && matches!(text.as_str(), "enter" | "ctrl+enter"))
            && has(
                &format!("{} {}", state["url"], state["title"]),
                "(?i)discord|telegram|whatsapp|дискорд",
            )
            && !has(&label, "search|поиск")
        {
            effects.push("send")
        }
        if op == "terminal" || mode != "chrome" && matches!(op, "type" | "fill") {
            if has(
                &text,
                r"(?:^|[;&|\n]\s*)(?:sudo\s+)?(?:rm|del|erase|remove-item|rmdir|unlink)\b",
            ) {
                effects.push("delete")
            }
            if has(
                &text,
                r"(?:^|[;&|\n]\s*)(?:touch|mv|cp|set-content|out-file)\b|>",
            ) {
                effects.push("edit")
            }
        }
    }
    effects
}
/// The element of a step without the marks and the typed text after its name.
pub fn name(mode: &str, a: &V, state: &V) -> String {
    let label = label(mode, a, state);
    let end = label.find(" [").filter(|_| mode == "chrome");
    label[..end.unwrap_or(label.len())].trim().to_owned()
}
/// Whether the name itself tells what the button is for. "OK" does one thing here
/// and another there, and an icon in Chrome has only the name of its tag.
pub fn telling(mode: &str, name: &str) -> bool {
    let own = match mode {
        "chrome" => name.split_once(' ').map_or("", |v| v.1),
        _ => name,
    };
    own.chars().filter(|c| c.is_alphabetic()).count() > 2
        && !Regex::new(&format!(r"\b(?:{AGREE})\b"))
            .unwrap()
            .is_match(own)
}
/// A press whose words do not tell what it does, see risk.rs.
pub fn unclear(p: &V, trust: Trust, mode: &str, a: &V, state: &V) -> bool {
    let asked = p["pause"] == true
        || p["ask_new"] == true && !trust.send
        || p["no_send"] == true
        || p["no_delete"] == true && mode != "chrome";
    if !asked || mode == "ubuntu" {
        return false;
    }
    let text = s(a, "text").trim().to_lowercase();
    let (label, name) = (label(mode, a, state), name(mode, a, state));
    let press = match s(a, "action") {
        // A link opens a page, a list opens its lines and a field takes the cursor.
        "click" if mode == "chrome" => {
            let tag = name.split(' ').next().unwrap_or_default();
            !matches!(tag, "select" | "textarea" | "option" | "summary")
                && (tag != "a" || label.contains(" [кнопка"))
        }
        "enter" => !Regex::new("search|поиск|искать|найти")
            .unwrap()
            .is_match(&name),
        "click" | "point" | "double" => true,
        "key" => matches!(&*text, "enter" | "space" | "ctrl+enter"),
        _ => false,
    };
    let mut bare = a.clone();
    if let Some(a) = bare.as_object_mut() {
        a.remove("effects");
    }
    press
        && !detect(mode, &bare, state)
            .iter()
            .any(|k| matches!(*k, "send" | "pay" | "delete" | "access"))
}
/// Steps that wait for the user even when confirmations are off.
pub fn pause(p: &V, trust: Trust, mode: &str, a: &V, state: &V) -> Option<&'static str> {
    let (risky, send) = (p["pause"] == true, p["ask_new"] == true && !trust.send);
    // The machine of Ubuntu has no network and is reset after a task.
    if !risky && !send || mode == "ubuntu" {
        return None;
    }
    let effects = detect(mode, a, state);
    let risk = |k: &str| risky && effects.contains(&k);
    if risk("pay") {
        Some("Оплата или заказ")
    } else if risk("access") {
        Some("Доступ или установка")
    } else if send && effects.contains(&"send") {
        Some(SEND)
    } else if risk("delete") && !trust.delete {
        Some(DELETE)
    } else {
        None
    }
}
pub fn allowed(p: &V, mode: &str, a: &V, state: &V) -> Result<()> {
    let op = s(a, "action");
    let win = matches!(mode, "computer" | "window");
    ensure!(
        !(win && p["background"] == true && op == "focus"),
        "В фоне окно не выводится на передний план"
    );
    ensure!(
        mode != "window"
            || p["background"] == true
            || !(pc::pointing(op) || matches!(op, "type" | "key")),
        "В отдельном окне указатель и клавиши доступны только в фоновом режиме"
    );
    // In Chrome other restrictions do not apply, but the terminal is the same.
    ensure!(
        op != "terminal" || mode == "ubuntu" || p["no_launch"] != true,
        "В настройках запрещено действие {}",
        "launch"
    );
    let label = label(mode, a, state);
    if win && matches!(op, "fill" | "click") {
        ensure!(row(state, a).is_some(), "Устаревший ID");
        ensure!(
            pc::saved_label(&label).is_none(),
            "Сохранённые группы открываются отдельной командой"
        )
    }
    let banned = banned(p, mode);
    if banned.is_empty() {
        return Ok(());
    }
    if matches!(op, "click" | "fill" | "type" | "key" | "enter" | "terminal") || pc::pointing(op) {
        for effect in a["effects"].as_array().context("Укажи массив effects")? {
            let k = effect.as_str().context("effects")?;
            ensure!(DECLARED.contains(&k), "Недопустимый эффект");
        }
    }
    for k in detect(mode, a, state) {
        ensure!(!banned.contains(&k), "В настройках запрещено действие {k}")
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pause(p: &V, mode: &str, a: &V, state: &V) -> Option<&'static str> {
        super::pause(p, Trust::default(), mode, a, state)
    }
    #[test]
    fn pauses() {
        let p = defaults();
        let state =
            json!({"title":"Telegram","controls":[[5,"Button","Отправить"],[6,"Button","Поиск"]]});
        let sent = Some("Отправка сообщения");
        for (a, expected) in [
            (json!({"action":"click","id":5}), sent),
            (json!({"action":"click","id":6}), None),
            (json!({"action":"key","text":"enter"}), sent),
            (json!({"action":"key","text":"delete"}), Some("Удаление")),
            (json!({"action":"point","effects":["send"]}), sent),
        ] {
            assert_eq!(pause(&p, "computer", &a, &state), expected);
            assert_eq!(pause(&json!({"pause":false}), "computer", &a, &state), None);
        }
    }
    #[test]
    fn messages_without_questions() {
        let state =
            json!({"title":"Telegram","controls":[[5,"Button","Отправить"],[6,"Button","Купить"]]});
        let mut p = defaults();
        p["ask_new"] = json!(false);
        let ask = |p: &V, a: V| pause(p, "computer", &a, &state);
        assert_eq!(ask(&p, json!({"action":"click","id":5})), None);
        // The rest is still asked about, even in the same step.
        assert_eq!(
            ask(&p, json!({"action":"click","id":6,"effects":["send"]})),
            Some("Оплата или заказ")
        );
        assert_eq!(
            ask(&p, json!({"action":"click","id":5,"effects":["delete"]})),
            Some("Удаление")
        );
        p = defaults();
        p["pause"] = json!(false);
        assert_eq!(ask(&p, json!({"action":"click","id":5})), Some(SEND));
        assert_eq!(ask(&p, json!({"action":"click","id":6})), None);
        // The old switch for all messages is dropped, and the question is back.
        let mut v = defaults();
        v.as_object_mut().unwrap().remove("ask_new");
        v["ask_send"] = json!(false);
        let v = validate(v).unwrap();
        assert!(v["ask_new"] == true && v.get("ask_send").is_none());
    }
    #[test]
    fn trusted_places() {
        let p = defaults();
        let state = json!({"url":"https://a.b/","title":"","controls":[[1,"BUTTON Отправить"],[2,"BUTTON Удалить"],[3,"BUTTON Оплатить"],[4,"BUTTON Установить"]]});
        let ask = |t, id: u64, more: &str| {
            super::pause(
                &p,
                t,
                "chrome",
                &json!({"action":"click","id":id,"effects":[more]}),
                &state,
            )
        };
        let send = Trust {
            send: true,
            ..Default::default()
        };
        assert_eq!(ask(send, 1, ""), None);
        assert_eq!(ask(send, 1, "delete"), Some(DELETE));
        assert_eq!(ask(send, 2, ""), Some(DELETE));
        let delete = Trust {
            delete: true,
            ..Default::default()
        };
        assert_eq!((ask(delete, 2, ""), ask(delete, 1, "")), (None, Some(SEND)));
        let all = Trust {
            send: true,
            delete: true,
            all: true,
        };
        assert_eq!((ask(all, 1, ""), ask(all, 2, "")), (None, None));
        // What cannot be taken back is always asked about.
        assert_eq!(ask(all, 3, ""), Some("Оплата или заказ"));
        assert_eq!(ask(all, 4, ""), Some("Доступ или установка"));
        assert_eq!(ask(all, 1, "pay"), Some("Оплата или заказ"));
    }
    #[test]
    fn risks() {
        let p = defaults();
        let ask = |mode: &str, a: V, state: V| pause(&p, mode, &a, &state);
        let page = |url: &str, name: &str| json!({"url":url,"title":"","controls":[[1,name]]});
        let click = || json!({"action":"click","id":1});
        let pay = Some("Оплата или заказ");
        for (url, name, expected) in [
            ("https://shop.ru/", "BUTTON Оплатить", pay),
            (
                "https://shop.ru/",
                "BUTTON Submit",
                Some("Отправка сообщения"),
            ),
            (
                "https://mail.ru/",
                "BUTTON Ответить",
                Some("Отправка сообщения"),
            ),
            ("https://shop.ru/checkout", "BUTTON Продолжить", pay),
            ("https://site.ru/", "BUTTON Продолжить", None),
            ("https://open.spotify.com/", "BUTTON Слушать", None),
            ("https://open.spotify.com/", "A Плейлист", None),
        ] {
            assert_eq!(ask("chrome", click(), page(url, name)), expected, "{name}")
        }
        let dialog = json!({"title":"Удаление","controls":[[1,"Text","Файл будет удалён безвозвратно",[]],[2,"Button","Да",["click"]]]});
        assert_eq!(
            ask("computer", json!({"action":"click","id":2}), dialog),
            Some("Удаление")
        );
        // A click by picture is judged by the element under it.
        let game = json!({"title":"Игра","controls":[]});
        assert_eq!(
            ask(
                "computer",
                json!({"action":"point","x":1,"y":1}),
                game.clone()
            ),
            None
        );
        assert_eq!(
            ask(
                "computer",
                json!({"action":"point","under":"Купить"}),
                game.clone()
            ),
            pay
        );
        assert_eq!(
            ask(
                "computer",
                json!({"action":"scroll","under":"Купить"}),
                game.clone()
            ),
            None
        );
        assert_eq!(
            ask(
                "computer",
                json!({"action":"type","text":"4242 4242 4242 4242"}),
                game.clone()
            ),
            pay
        );
        assert_eq!(
            ask(
                "computer",
                json!({"action":"type","text":"1234567890123"}),
                game
            ),
            None
        );
    }
    #[test]
    fn limits() {
        for (k, label) in [
            ("no_edit", "Сохранить как"),
            ("no_delete", "Delete File"),
            ("no_send", "Отправить"),
        ] {
            let mut p = defaults();
            p[k] = json!(true);
            let state = json!({"controls":[[5,"Button",label,["click"]]]});
            assert!(allowed(
                &p,
                "computer",
                &json!({"action":"click","id":5,"effects":[]}),
                &state
            )
            .is_err());
            assert!(allowed(&p, "computer", &json!({"action":"focus"}), &state).is_err());
        }
        assert!(allowed(
            &json!({"no_send":true}),
            "chrome",
            &json!({"action":"enter","effects":[]}),
            &json!({"url":"https://discord.com"})
        )
        .is_err());
        assert!(allowed(
            &json!({"no_delete":true}),
            "ubuntu",
            &json!({"action":"terminal","text":"rm test","effects":[]}),
            &V::Null
        )
        .is_err());
        for (k, op) in [("no_image", "screenshot"), ("no_launch", "launch")] {
            let mut p = defaults();
            p[k] = json!(true);
            assert!(allowed(&p, "computer", &json!({"action":op}), &V::Null).is_err())
        }
    }
    #[test]
    fn terminal_ban_everywhere() {
        let mut p = defaults();
        p["no_launch"] = json!(true);
        let step = json!({"action":"terminal","text":"dir","effects":[]});
        for mode in ["computer", "chrome"] {
            assert!(allowed(&p, mode, &step, &V::Null).is_err(), "{mode}");
            assert!(allowed(&defaults(), mode, &step, &V::Null).is_ok());
        }
        // Other steps in Chrome do not become stricter because of it.
        let click = json!({"action":"click","id":1});
        assert!(allowed(&p, "chrome", &click, &V::Null).is_ok());
    }
    #[test]
    fn what_words_do_not_tell() {
        let p = defaults();
        let rows = [
            "BUTTON Поделиться",
            "BUTTON Переслать",
            "BUTTON",
            "BUTTON ➤",
            "BUTTON Подтвердить перевод",
            "DIV Слушать [включено]",
            "A Поделиться [кнопка]",
            "TEXTAREA Сообщение [введено: привет]",
            // Known without a question to the model, or harmless by their kind.
            "BUTTON Отправить",
            "BUTTON Оплатить",
            "A Новости",
            "A Видео [выбрано] [не на виду]",
            "TEXTAREA Письмо",
            "SELECT Город",
            "INPUT Поиск по сайту",
        ];
        let controls: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| json!([i, r]))
            .collect();
        let state = json!({"url":"https://a.b/","title":"","controls":controls});
        let ask = |p: &V, t, op: &str, i: usize| {
            unclear(
                p,
                t,
                "chrome",
                &json!({"action":op,"id":i,"effects":[]}),
                &state,
            )
        };
        let none = Trust::default();
        for (i, row) in rows.iter().enumerate() {
            let op = if matches!(i, 7 | 14) {
                "enter"
            } else {
                "click"
            };
            assert_eq!(ask(&p, none, op, i), i < 8, "{row}");
            assert!(!ask(&p, none, "hover", i));
        }
        // What the agent says about its step does not make the check needless.
        let step = json!({"action":"click","id":0,"effects":["edit"]});
        assert!(unclear(&p, none, "chrome", &step, &state));
        // The answer goes to the effects, and the usual question follows.
        for (does, why) in [
            ("send", Some(SEND)),
            ("pay", Some("Оплата или заказ")),
            ("delete", Some(DELETE)),
            ("access", Some("Доступ или установка")),
        ] {
            let step = json!({"action":"click","id":2,"effects":[does]});
            assert_eq!(pause(&p, "chrome", &step, &state), why);
        }
        // Paying is asked about in trusted places too, so they are checked as well.
        let all = Trust {
            send: true,
            delete: true,
            all: true,
        };
        assert!(ask(&p, all, "click", 0));
        let mut off = p.clone();
        off["pause"] = json!(false);
        assert!(ask(&off, none, "click", 0) && !ask(&off, all, "click", 0));
        off["ask_new"] = json!(false);
        assert!(!ask(&off, none, "click", 0));
        off["no_send"] = json!(true);
        assert!(ask(&off, none, "click", 0));
    }
    #[test]
    fn windows_presses() {
        let p = defaults();
        let state = json!({"title":"Чат","controls":[[1,"кнопка","Поделиться",["click"]],[2,"кнопка","OK",["click"]]]});
        let ask = |mode, a: V| unclear(&p, Trust::default(), mode, &a, &state);
        for (a, expected) in [
            (json!({"action":"click","id":1}), true),
            (json!({"action":"point","x":1,"y":1}), true),
            (json!({"action":"key","text":"Enter"}), true),
            (json!({"action":"key","text":"a"}), false),
            (json!({"action":"type","text":"привет"}), false),
            (json!({"action":"scroll","under":"Чат"}), false),
        ] {
            assert_eq!(ask("computer", a.clone()), expected, "{a}");
            assert!(!ask("ubuntu", a));
        }
        // Only a name that means the same everywhere is worth remembering.
        for (mode, name, expected) in [
            ("computer", "поделиться", true),
            ("computer", "ok", false),
            ("computer", "", false),
            ("chrome", "button поделиться", true),
            ("chrome", "button", false),
            ("chrome", "button ➤", false),
            ("chrome", "button подтвердить перевод", false),
        ] {
            assert_eq!(telling(mode, name), expected, "{name}")
        }
        let row = json!({"controls":[[7,"TEXTAREA Сообщение [введено: a [b]]"]]});
        assert_eq!(name("chrome", &json!({"id":7}), &row), "textarea сообщение");
    }
}

/// Only these data-only replies can leave the guidance planner. No action
/// objects, nested steps or arbitrary marks reach the normal executor.
#[derive(serde::Deserialize, Debug)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum Guidance {
    Show { id: usize, text: String },
    Answer { text: String },
    Ask { text: String },
}
pub fn guidance(raw: &str) -> Result<Guidance> {
    let reply: Guidance = serde_json::from_value(agent::object(raw)?)
        .map_err(|_| anyhow::anyhow!("В этом режиме можно только объяснить и показать"))?;
    let text = match &reply {
        Guidance::Show { text, .. } | Guidance::Answer { text } | Guidance::Ask { text } => text,
    };
    ensure!(
        !text.trim().is_empty() && text.chars().count() <= 2000,
        "Неверный формат ответа модели"
    );
    Ok(reply)
}
#[cfg(test)]
mod guide_tests {
    use super::*;
    #[test]
    fn only_a_single_explanation_question_or_marker() {
        for action in [
            "click",
            "fill",
            "type",
            "key",
            "launch",
            "open",
            "terminal",
            "scroll",
            "focus",
            "switch",
            "group",
            "edit_source",
            "unknown",
        ] {
            assert!(guidance(&json!({"action":action,"id":1,"text":"x"}).to_string()).is_err());
        }
        for bad in [
            r#"{"action":"batch","steps":[{"action":"show","id":1,"text":"x"},{"action":"click","id":1}]}"#,
            r#"{"action":"show","id":1,"text":"x","next":{"action":"launch"}}"#,
            r#"{"action":"click","action":"answer","text":"x"}"#,
            r#"{"action":"show","id":-1,"text":"x"}"#,
            r#"{"action":"answer","text":"x"}{"action":"click"}"#,
        ] {
            assert!(guidance(bad).is_err(), "{bad}");
        }
        for good in [
            r#"{"action":"show","id":2,"text":"x"}"#,
            r#"{"action":"ask","text":"x"}"#,
            r#"{"action":"answer","text":"x"}"#,
        ] {
            assert!(guidance(good).is_ok())
        }
    }
}
