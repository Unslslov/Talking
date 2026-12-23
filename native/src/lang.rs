//! The language of the app. Messages are translated on their way to the user,
//! so the code and the model always deal with one and the same text.
use super::*;
use regex::Regex;
use std::{collections::HashMap, sync::OnceLock};
static ENGLISH: AtomicBool = AtomicBool::new(true);
pub const KNOWN: [&str; 2] = ["en", "ru"];
/// Remembers the choice from the settings.
pub fn set(options: &V) {
    ENGLISH.store(s(options, "language") != "ru", SeqCst)
}
struct Table {
    exact: HashMap<String, String>,
    forms: Vec<(Regex, String)>,
}
fn pairs() -> impl Iterator<Item = (String, String)> {
    include_str!("../lang.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(" => "))
        .map(|(a, b)| {
            let plain = |v: &str| {
                v.replace("\\\\", "\0")
                    .replace("\\n", "\n")
                    .replace('\0', "\\")
            };
            (plain(a), plain(b))
        })
}
fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let (forms, exact): (Vec<_>, Vec<_>) = pairs().partition(|(a, _)| a.contains("{}"));
        let mut forms: Vec<_> = forms
            .into_iter()
            .map(|(a, b)| {
                let body = a.split("{}").map(regex::escape).collect::<Vec<_>>();
                let re = Regex::new(&format!("(?s)^{}$", body.join("(.*?)"))).unwrap();
                (a.len(), re, b)
            })
            .collect();
        // The most definite form wins.
        forms.sort_by_key(|f| std::cmp::Reverse(f.0));
        Table {
            exact: exact.into_iter().collect(),
            forms: forms.into_iter().map(|(_, re, b)| (re, b)).collect(),
        }
    })
}
fn known(text: &str) -> Option<String> {
    let t = table();
    if let Some(v) = t.exact.get(text) {
        return Some(v.clone());
    }
    for (re, b) in &t.forms {
        if let Some(c) = re.captures(text) {
            let mut parts = b.split("{}");
            let mut out = parts.next().unwrap_or_default().to_owned();
            for (i, part) in parts.enumerate() {
                // A value may be a message too, for example the reason of an error.
                out += &english(c.get(i + 1).map_or("", |m| m.as_str()));
                out += part
            }
            return Some(out);
        }
    }
    None
}
fn english(text: &str) -> String {
    if !text
        .chars()
        .any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
    {
        return text.into();
    }
    if let Some(v) = known(text) {
        return v;
    }
    // A chain of errors: "context: cause".
    if let Some((a, b)) = text.split_once(": ") {
        if let Some(a) = known(a) {
            return format!("{a}: {}", english(b));
        }
    }
    text.into()
}
/// The text for the user in the chosen language.
pub fn tr(text: &str) -> String {
    if ENGLISH.load(SeqCst) {
        english(text)
    } else {
        text.into()
    }
}
/// Tells the model which language the user reads.
pub fn speech() -> &'static str {
    if ENGLISH.load(SeqCst) {
        " Всё, что читает пользователь (now, label, text в done, answer, ask и clarify, choices в ask), пиши на английском языке, даже если запрос на другом языке. Choices в clarify оставляй на языке запроса. Текст, который вводишь в программы и на сайты, не переводи. "
    } else {
        " Всё, что читает пользователь (now, label, text в done, answer, ask и clarify), пиши на русском языке. Текст, который вводишь в программы и на сайты, не переводи. "
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_is_sound() {
        let mut seen = std::collections::HashSet::new();
        for (a, b) in pairs() {
            assert!(seen.insert(a.clone()), "{a}");
            assert!(!b.is_empty() && english(&b) == b, "{b}");
            let count = |v: &str| v.matches("{}").count();
            assert!(
                count(&b) == count(&a) || a.starts_with("Окно Chrome в фоне"),
                "{a}"
            );
        }
    }
    #[test]
    fn messages() {
        for (ru, en) in [
            ("Talking занят", "Talking is busy"),
            (
                "Шаг 3/350 · Блокнот · действие 1.2 с · модель 3.4 с",
                "Step 3/350 · Блокнот · action 1.2 s · model 3.4 s",
            ),
            (
                "Не вышло, пробую иначе · Устаревший ID. Выполнено шагов: 2, остальные отброшены",
                "That did not work, trying another way · Outdated ID. Steps done: 2, the rest were dropped",
            ),
            (
                "Возникла проблема: Неверный формат ответа модели: Пустой ответ\nВыбери вариант или напиши, как поступить.",
                "There is a problem: The model answered in a wrong format: Empty answer\nChoose an option or write what to do.",
            ),
            (
                "Автоматически · Открыть доступ до конца задачи?",
                "Automatically · Allow access until the task ends?",
            ),
            ("Перейти на MiMo-V2.6-Flash Free", "Switch to MiMo-V2.6-Flash Free"),
            ("Привет, как дела: хорошо", "Привет, как дела: хорошо"),
        ] {
            assert_eq!(english(ru), en)
        }
    }
}
