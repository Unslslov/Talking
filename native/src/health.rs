//! What is installed. Everything except the model connection is optional.
use super::*;
fn wsl(script: &str) -> bool {
    process::run(
        process::cmd("wsl.exe").args(["-d", "Ubuntu", "--exec", "bash", "-c", script]),
        vec![],
        &AtomicBool::new(false),
        15,
    )
    .is_ok()
}
pub fn report(rt: &Runtime) -> V {
    let key = keys::any();
    let (harness, machine, chrome) = thread::scope(|s| {
        let a = s.spawn(|| {
            wsl(r#"[[ -s "$HOME/.nvm/nvm.sh" ]] && source "$HOME/.nvm/nvm.sh"; command -v dsh"#)
        });
        let b = s.spawn(|| wsl(r#"[[ -s "$HOME/talking-runtime/desk.img" ]]"#));
        let c = s.spawn(|| pc::chrome(json!({"action":"ping"})).is_ok());
        (
            a.join().unwrap_or(false),
            b.join().unwrap_or(false),
            c.join().unwrap_or(false),
        )
    });
    let phone = home()
        .parent()
        .is_some_and(|p| p.join("TalkingMic/server.pem").is_file());
    let adb = root().join("bin/scrcpy-win64-v5.0.1/adb.exe").is_file();
    let (voice, through) = {
        let d = rt.lock();
        (speech::ready(&d.options), s(&d.options, "engine") == "hex")
    };
    let row = |name: &str, ok: bool, text: &str| json!({"name":tr(name),"ok":ok,"text":tr(text)});
    json!({"model":key || harness || rt.straight(),"rows":[
        row("Прямое подключение", key, if key {"Ключ сохранён. WSL и Harness не нужны"} else {"Сохрани ключ выше, и WSL с Harness не понадобятся"}),
        row("Harness в WSL", harness, "Другой способ связи с моделью. Не нужен, если есть ключ"),
        row("Chrome", chrome, "Работа с сайтами. Нужны расширение и регистрация"),
        row("Распознавание речи", voice, match speech::gpu() {
            _ if !voice => "Голосовые команды. Скачай модель речи выше",
            _ if through => "Голосовые команды. Работает через Hex",
            Some(true) => "Голосовые команды. Работает на видеокарте",
            Some(false) => "Голосовые команды. Работает на процессоре",
            None => "Голосовые команды. Модель речи установлена",
        }),
        row("Терминал агента", sandbox::ready(), "Команды от отдельного пользователя Windows без интернета"),
        row("Виртуальная Ubuntu", machine, "Только для среды Ubuntu"),
        row("Телефон по Wi-Fi", phone, "Микрофон телефона без кабеля"),
        row("Телефон через ADB", adb, "Запасной способ для микрофона телефона"),
    ]})
}
