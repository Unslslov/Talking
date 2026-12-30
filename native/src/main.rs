#![windows_subsystem = "windows"]
mod acp;
mod agent;
mod audio;
mod cable;
mod direct;
mod draw;
mod duplex;
mod files;
#[cfg(test)]
mod flow;
mod hand;
mod health;
mod hex;
mod install;
mod keeper;
mod keys;
mod lang;
mod lessons;
mod loopback;
mod metrics;
mod models;
mod overlay;
mod pack;
mod pc;
mod phone;
mod policy;
mod process;
mod realtime;
mod remarks;
mod risk;
mod sandbox;
mod screens;
mod series;
mod shell;
mod skin;
mod sources;
mod speech;
mod themes;
mod trust;
mod watch;
use anyhow::{bail, ensure, Context, Result};
use lang::tr;
use serde_json::{json, Value as V};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(not(test))]
use talking::home;
use talking::{id, root, save};
use tauri::{AppHandle, Emitter, Manager};

/// Tests never touch the settings and the memory of the installed app.
#[cfg(test)]
fn home() -> PathBuf {
    talking::rehome(std::env::temp_dir().join("talking-test"));
    talking::home()
}
type Core = Arc<Runtime>;
type Flag = Arc<AtomicBool>;
const MODELS: [&str; 3] = [
    "DeepSeek V4.1 Flash",
    "MiMo-V2.6-Flash Free",
    "MiMo-V2.6-Flash · Go",
];
fn defaults() -> V {
    json!({"model":MODELS[0],"language":"en","wake":"DeepSeek","halt":"Stop, DeepSeek","background":true,"foreground_apps":"","live":true,"theme":"dark","talk":false,"duplex":false,"volume":"60","cursor":"system","connection":"auto","compute":"auto","engine":"built","hex_model":"","hex_language":"auto","pause":true,"ask_new":true,"no_edit":false,"no_delete":false,"no_send":false,"no_image":false,"no_launch":false})
}
fn validate(mut v: V) -> Result<V> {
    let d = defaults();
    // One switch for all messages has given way to a list of trusted places.
    if let Some(v) = v.as_object_mut() {
        v.remove("ask_send");
    }
    for (k, val) in v.as_object().context("Настройки")? {
        ensure!(
            d.get(k).is_some_and(
                |x| (x.is_boolean() && val.is_boolean()) || (x.is_string() && val.is_string())
            ),
            "Проверь поле {k}"
        );
    }
    for (k, val) in d.as_object().unwrap() {
        if v.get(k).is_none() {
            v[k] = val.clone()
        }
    }
    if matches!(s(&v, "theme"), "auto" | "light") {
        v["theme"] = d["theme"].clone()
    }
    ensure!(
        MODELS.contains(&s(&v, "model")) || keys::custom(s(&v, "model")).is_some(),
        "Неизвестная модель"
    );
    ensure!(
        matches!(s(&v, "cursor"), "system" | "talking" | "file" | "off"),
        "Неизвестный вид курсора"
    );
    ensure!(themes::valid(s(&v, "theme")), "Неизвестное оформление");
    ensure!(
        s(&v, "volume").parse::<u8>().is_ok_and(|n| n <= 100),
        "Громкость от 0 до 100"
    );
    ensure!(lang::KNOWN.contains(&s(&v, "language")), "Неизвестный язык");
    ensure!(
        matches!(s(&v, "connection"), "auto" | "direct" | "harness"),
        "Неизвестный способ подключения"
    );
    ensure!(
        matches!(s(&v, "compute"), "auto" | "cpu" | "gpu"),
        "Неизвестное устройство распознавания"
    );
    ensure!(
        matches!(s(&v, "engine"), "built" | "hex")
            && hex::known(s(&v, "hex_model"))
            && hex::known(s(&v, "hex_language")),
        "Неизвестный способ распознавания"
    );
    for (k, error) in [
        ("wake", "Укажи слово обращения до 36 символов"),
        ("halt", "Укажи фразу остановки до 36 символов"),
    ] {
        let word = s(&v, k).split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(
            word.chars().count() <= 36 && word.chars().any(char::is_alphanumeric),
            error
        );
        v[k] = json!(word)
    }
    let plain = |k: &str| -> String {
        s(&v, k)
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    ensure!(
        plain("wake") != plain("halt"),
        "Слово обращения и фраза остановки должны отличаться"
    );
    Ok(v)
}
/// Settings as they are on the disk. The file may come from a newer version or be
/// damaged, and neither is a reason not to start: what cannot be used gives way
/// to the usual value. The second part tells whether something was left out.
fn recall(raw: &[u8]) -> (V, bool) {
    let Ok(V::Object(saved)) = serde_json::from_slice(raw) else {
        return (defaults(), true);
    };
    if let Ok(v) = validate(V::Object(saved.clone())) {
        return (v, false);
    }
    // One by one, so that a single wrong value does not cost the others.
    let mut v = defaults();
    let mut rest: Vec<_> = saved.into_iter().collect();
    // The wake word may fit only after the phrase that stops has changed.
    for _ in 0..2 {
        rest.retain(|(k, value)| {
            let mut next = v.clone();
            next[k] = value.clone();
            match validate(next) {
                Ok(next) => v = next,
                Err(_) => return true,
            }
            false
        })
    }
    (v, true)
}
fn s<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn check(stop: &AtomicBool) -> Result<()> {
    ensure!(!stop.load(SeqCst), "Отменено");
    Ok(())
}
fn bridge() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .with_file_name("talking-bridge.exe")
}
/// The user said no.
#[derive(Debug)]
struct Denied;
/// The thread of the running task.
const AGENT: &str = "agent";
impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Ты не разрешил этот шаг, поэтому задача завершена")
    }
}
impl std::error::Error for Denied {}
/// Waits for the user's answer. Without a limit only a stop ends the wait.
fn wait(rx: &mpsc::Receiver<String>, stop: &AtomicBool, limit: Option<Duration>) -> Option<String> {
    let start = Instant::now();
    while !stop.load(SeqCst) && limit.is_none_or(|v| start.elapsed() < v) {
        if let Ok(v) = rx.recv_timeout(Duration::from_millis(100)) {
            return Some(v);
        }
    }
    None
}
/// A new instruction from the user interrupted the model.
#[derive(Debug)]
struct Cut;
impl std::fmt::Display for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Ответ прерван уточнением")
    }
}
impl std::error::Error for Cut {}
/// A phrase heard in a conversation was not meant for Talking.
#[derive(Debug)]
struct Stray;
impl std::fmt::Display for Stray {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Это было не мне")
    }
}
impl std::error::Error for Stray {}
struct Prompt {
    key: String,
    tx: mpsc::Sender<String>,
    choices: Option<Vec<String>>,
    free: bool,
    since: Instant,
}
struct State {
    options: V,
    /// Where the question that is open may be answered for good.
    offer: V,
    mode: String,
    target: Option<pc::Target>,
    guide: bool,
    walk: bool,
    guide_step: usize,
    draft_route: Option<V>,
    auto: bool,
    busy: bool,
    session: V,
    usage: V,
    chrome: String,
    jobs: VecDeque<(String, V)>,
    ask: Option<Prompt>,
    mic: String,
    source: String,
    ignore: Instant,
    download: Option<Flag>,
    notes: Vec<String>,
    /// The user has called Talking during a task. It waits for the request.
    paused: bool,
    /// The running task has read pages in Chrome, so something there might have
    /// told it what to do.
    web: bool,
    /// The user's answer about leaving Chrome for this computer in this task.
    crossed: Option<bool>,
    /// Where the agent's terminal was allowed or refused to delete in this task.
    drops: Vec<(PathBuf, bool)>,
    /// The microphone listens for the wake word. A conversation is in the options.
    named: bool,
    /// The running task was given by voice, so its questions are answered by voice.
    aloud: bool,
    /// Something was said to the agent by name, so it must not wait.
    urgent: bool,
    /// Said during the task and not understood yet.
    remarks: Vec<remarks::Remark>,
    judging: bool,
    /// The last stop, so its echo does not become a new task.
    stopped: Option<Instant>,
    /// The words of the running task and what has been done in it.
    task: String,
    trail: V,
    action_checks: Vec<V>,
    /// The stage of the running task, its step and its beginning.
    doing: String,
    step: u32,
    metrics: metrics::Metrics,
    begun: Instant,
    /// What the window found wrong with the theme it has just put on.
    worn: Option<V>,
    /// The running task began without the wake word and may turn out to be one.
    stray: bool,
    talk: Vec<V>,
    /// The model that refused pictures.
    blind: String,
    skin: bool,
    /// Whose mouse the last task used, so the model can answer truthfully.
    mouse: &'static str,
}
struct Runtime {
    output: Mutex<Option<loopback::Session>>,
    cable: Mutex<duplex::Route>,
    testing: AtomicBool,
    playback: Mutex<duplex::Playback>,
    spaces: pc::workspace::Hub,
    link: Mutex<Option<acp::Client>>,
    /// A second one that understands remarks while the first one thinks.
    side: Mutex<Option<acp::Client>>,
    typed: Mutex<Option<Instant>>,
    app: AppHandle,
    state: Mutex<State>,
    stop: Flag,
    listen_stop: Flag,
    /// What was started while the user was still speaking.
    early: Mutex<Option<Arc<agent::Early>>>,
    ahead: Mutex<Option<agent::Ahead>>,
    finish: AtomicBool,
    board: Mutex<overlay::Board>,
}
impl Runtime {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    fn emit(&self, kind: &str, data: V) {
        let _ = self
            .app
            .emit_to("main", "talking", json!({"kind":kind,"data":data}));
    }
    fn note(&self, msg: impl ToString) {
        self.emit("log", json!(tr(&msg.to_string())))
    }
    fn status(&self) -> V {
        let (keys, straight) = (keys::state(), self.straight());
        let d = self.lock();
        json!({"connected":true,"speaking":self.playback.lock().unwrap().speaking,"workspaces":self.spaces.count(),"busy":d.busy,"recording":d.mic=="record","voice":d.mic=="voice","mic":d.mic,"source":d.source,"auto":d.auto,"paused":d.paused,"chat":audio::chatting(&d),"named":d.named && d.mic=="voice","stray":d.stray,"mode":d.mode,"target":d.target,"guide":d.guide,"walk":d.walk,"guideStep":d.guide_step,"settings":d.options,"models":MODELS,"modelName":models::title(s(&d.options,"model")),"reviewing":d.ask.is_some(),"session":d.session,"usage":d.usage,"key":keys::any(),"keys":keys,"direct":straight,"speech":speech::ready(&d.options),"built":install::ready(),"speechSource":install::source(),"bridge":bridge(),"extension":root().join("chrome_extension")})
    }
    fn agent_status(&self) -> V {
        let mut v = self.status();
        v.as_object_mut().unwrap().retain(|k, _| {
            !matches!(
                k.as_str(),
                "target"
                    | "source"
                    | "bridge"
                    | "extension"
                    | "session"
                    | "usage"
                    | "keys"
                    | "speechSource"
                    | "built"
            )
        });
        v["monitors"] = screens::describe(&screens::list());
        v["cursor_set"] = pack::info();
        v
    }
    fn sync(&self) {
        self.emit("state", self.ui_status())
    }
    fn ui_status(&self) -> V {
        let mut v = self.status();
        v["draftPlan"] = self.spaces.draft_plan();
        v["parallel"] = self.spaces.desktop();
        v
    }
    fn ask(&self, message: &str, choices: Option<Vec<String>>, automatic: bool) -> Result<String> {
        // The task waits for its user as long as needed: silence is not a refusal.
        // Another program that calls Talking cannot wait that long.
        let limit = (thread::current().name() != Some(AGENT)).then_some(90);
        self.question(message, choices, automatic, "", limit)
    }
    /// The agent needs the user. The answer may be any text, by voice too.
    fn help(&self, message: &str, choices: Vec<String>) -> Result<String> {
        self.note(format!("Жду твоего ответа · {message}"));
        self.question(message, Some(choices), false, "Нужна твоя помощь", None)
    }
    /// The answer to a spoken task is spoken too. The microphone is on only until
    /// it is given, if the user did not turn it on before.
    fn hear(&self) {
        // The microphone of the previous question may be still closing.
        for _ in 0..100 {
            if self.lock().mic != "answer" {
                break;
            }
            thread::sleep(Duration::from_millis(20))
        }
        let (source, fits) = {
            let d = self.lock();
            let fits = d.aloud && d.mic.is_empty() && speech::ready(&d.options);
            (d.source.clone(), fits)
        };
        if fits {
            if let Err(e) = audio::toggle(&self.app.state::<Core>(), "answer", &source) {
                self.note(e)
            }
            self.sync()
        }
    }
    fn question(
        &self,
        message: &str,
        choices: Option<Vec<String>>,
        automatic: bool,
        title: &str,
        limit: Option<u64>,
    ) -> Result<String> {
        check(&self.stop)?;
        if automatic {
            self.note(format!(
                "Автоматически · {}",
                message.lines().next().unwrap_or_default()
            ));
            return Ok("yes".into());
        }
        let (tx, rx) = mpsc::channel();
        let key = id();
        loop {
            let mut d = self.lock();
            if d.ask.is_some() {
                // The task lets a question from another program finish first.
                ensure!(limit.is_none(), "Уже открыт диалог");
                drop(d);
                check(&self.stop)?;
                thread::sleep(Duration::from_millis(100));
                continue;
            }
            d.ask = Some(Prompt {
                key: key.clone(),
                tx,
                choices: choices.clone(),
                free: !title.is_empty(),
                since: Instant::now(),
            });
            break;
        }
        if title.is_empty() {
            self.note(format!(
                "Жду твоего ответа · {}",
                message.lines().next().unwrap_or_default()
            ))
        }
        keeper::REST.store(true, SeqCst);
        self.hide();
        // A confirmation is given only by a button: any voice could say "yes".
        if choices.is_some() && limit.is_none() {
            self.hear()
        }
        let main = self.app.get_webview_window("main");
        let away = main
            .as_ref()
            .is_some_and(|w| !w.is_focused().unwrap_or(true));
        // The user may be typing elsewhere, so Talking never takes the focus. A
        // question with a long text or an answer field opens from the notice.
        let long = choices.is_some()
            || message.starts_with("Изменить настройки")
            || message.starts_with("Изменение кода");
        let shown = away
            && if long {
                let head = if title.is_empty() {
                    "Нужен твой ответ"
                } else {
                    title
                };
                let mut text: String = tr(message).chars().take(400).collect();
                if let Some(list) = &choices {
                    for v in list {
                        text += &format!("\n· {}", tr(v))
                    }
                    if !self.lock().mic.is_empty() {
                        text += &format!("\n{}", tr("Скажи ответ, я слушаю"))
                    }
                }
                self.notice(head, &text, "open")
            } else {
                self.popup(message, &key)
            }
            .is_ok();
        if let Some(w) = main.filter(|_| away) {
            let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
            if !shown {
                let _ = w.show();
            }
        }
        self.emit(
            "ask",
            json!({
                "key": key,
                "message": tr(message),
                "title": tr(title),
                "offer": self.lock().offer,
                // The answer comes back in the original words.
                "choices": choices,
                "labels": choices.as_ref().map(|c| c.iter().map(|v| tr(v)).collect::<Vec<_>>()),
            }),
        );
        let spoken_question = choices.is_some() && limit.is_none();
        if spoken_question {
            self.speak(&tr(message))
        }
        let reply = wait(&rx, &self.stop, limit.map(Duration::from_secs));
        if spoken_question {
            self.silence()
        }
        keeper::REST.store(false, SeqCst);
        {
            let mut d = self.lock();
            d.ask = None;
            d.ignore = Instant::now();
            if d.mic == "answer" {
                self.listen_stop.store(true, SeqCst)
            }
        }
        self.hide();
        self.emit("dismiss", json!(key));
        check(&self.stop)?;
        match reply {
            None => bail!("Нет ответа на вопрос"),
            Some(v) if v.is_empty() => Err(Denied.into()),
            Some(v) => Ok(v),
        }
    }
    fn approve(&self, msg: &str) -> Result<()> {
        let auto = self.lock().auto;
        if self.ask(msg, None, auto)? == "yes" {
            Ok(())
        } else {
            Err(Denied.into())
        }
    }
    /// A task that has been in Chrome wants to work with this computer. The user is
    /// asked once, and the answer holds until the task ends.
    fn cross(&self, where_from: &str) -> Result<bool> {
        let (asked, doing) = {
            let d = self.lock();
            if !d.web {
                return Ok(true);
            }
            (d.crossed, d.doing.clone())
        };
        if let Some(answer) = asked {
            return Ok(answer);
        }
        let from = lessons::site(where_from).unwrap_or_else(|| "Chrome".into());
        let doing = if doing.is_empty() { "…" } else { &doing };
        let answer = self.ask(
            &format!("Агент был в браузере и хочет перейти к файлам и программам этого компьютера. Разрешить до конца задачи?\n{from} → {doing}"),
            None,
            false,
        )? == "yes";
        self.lock().crossed = Some(answer);
        Ok(answer)
    }
    /// Asks about a risky step. `offer` tells where it may be allowed for good.
    fn permit(&self, msg: &str, offer: V) -> Result<String> {
        self.lock().offer = offer;
        let answer = self.ask(msg, None, false);
        self.lock().offer = V::Null;
        answer
    }
    /// A step confirmed during the sensitive pause is not asked about twice.
    fn approve_step(&self, a: &V, msg: &str) -> Result<()> {
        if a["confirmed"] != true {
            self.approve(msg)?;
        }
        check(&self.stop)?;
        if self.overruled() {
            return Err(Cut.into());
        }
        Ok(())
    }
    /// Marks keyboard and mouse input made by Talking itself.
    fn touch(&self) {
        *self.typed.lock().unwrap() = Some(Instant::now())
    }
    fn synthetic(&self) -> bool {
        self.typed
            .lock()
            .unwrap()
            .is_some_and(|t| t.elapsed() < Duration::from_millis(400))
    }
    fn blind(&self) -> bool {
        let d = self.lock();
        d.blind == s(&d.options, "model")
    }
    /// Whether the model is reached without WSL and Harness.
    fn straight(&self) -> bool {
        let d = self.lock();
        match s(&d.options, "connection") {
            // Harness knows only the built-in models.
            _ if keys::custom(s(&d.options, "model")).is_some() => true,
            "direct" => true,
            "harness" => false,
            _ => keys::ready(),
        }
    }
    /// Facts for questions about Talking. Without them the model guesses.
    fn myself(&self) -> String {
        let text = self.facts();
        if s(&self.lock().options, "language") == "ru" {
            return text;
        }
        text.replace("«Своя мышь»", "«Own mouse»")
    }
    fn facts(&self) -> String {
        let d = self.lock();
        let own = d.options["background"] == true;
        format!(
            " Факты о тебе для ответов на вопросы о себе: ты Talking, приложение для Windows. {} {} Ты также умеешь работать с сайтами в Chrome: сначала ищешь уже открытую вкладку, а если её нет, открываешь новую в фоне, показывать подсказки поверх экрана, принимать уточнения во время задачи, менять вид своей мыши и своё оформление. У тебя есть доступ к этому компьютеру: ты сам ищешь файлы и папки на всех дисках, смотришь, что в папках, открываешь программы и работаешь в них. Никогда не говори, что доступа нет или что путь должен дать пользователь. Не утверждай о себе того, чего нет в фактах, и не обещай изменить поведение: оно меняется в настройках. Язык интерфейса выбирается там же, поле language: en или ru. ",
            if own {
                "Настройка «Своя мышь» включена: у тебя отдельная виртуальная мышь и ввод, мышь и фокус пользователя ты не трогаешь, а если программа сама выходит вперёд, Talking сразу возвращает фокус. На экране она отмечена подписью Talking."
            } else {
                "Настройка «Своя мышь» выключена: для указателя и клавиш ты берёшь общую мышь пользователя, спросив разрешение один раз за задачу. Чтобы у тебя была отдельная мышь, пользователю нужно включить «Своя мышь» в настройках."
            },
            match d.mouse {
                "own" => "В последней задаче с указателем ты пользовался своей виртуальной мышью.",
                "shared" => "В последней задаче с указателем ты пользовался общей мышью пользователя.",
                _ => "Указателем в этом запуске ты ещё не пользовался.",
            }
        )
    }
    /// Stops before the next step and keeps the task.
    fn hold(&self) {
        {
            let mut d = self.lock();
            if !d.busy || d.paused || d.ask.is_some() {
                return;
            }
            d.paused = true
        }
        self.note("Остановился и жду. Скажи, что сделать, «продолжай» или «стоп», чтобы закончить");
        let away = self
            .app
            .get_webview_window("main")
            .is_some_and(|w| !w.is_focused().unwrap_or(true));
        if away {
            let _ = self.notice(
                "Слушаю",
                "Остановился. Скажи, что сделать, «продолжай» или «стоп», чтобы закончить.",
                "",
            );
        }
        self.sync()
    }
    fn resume(&self) {
        {
            let mut d = self.lock();
            if !std::mem::take(&mut d.paused) {
                return;
            }
        }
        self.hide();
        self.sync()
    }
    /// Whether the user has said something that makes the current step wrong.
    fn overruled(&self) -> bool {
        let d = self.lock();
        d.urgent && !d.notes.is_empty()
    }
    /// Takes what the user has added.
    fn heed(&self) -> Vec<String> {
        let mut d = self.lock();
        d.urgent = false;
        std::mem::take(&mut d.notes)
    }
    /// Waits as long as the user needs. A stop ends the wait.
    fn idle(&self) -> Result<()> {
        while self.lock().paused {
            check(&self.stop)?;
            thread::sleep(Duration::from_millis(40))
        }
        check(&self.stop)
    }
    /// While the result lives, other programs cannot keep the user's focus.
    fn keep(self: &Arc<Self>) -> Option<keeper::Keeper> {
        if self.lock().options["background"] != true {
            return None;
        }
        let rt = self.clone();
        Some(keeper::Keeper::new(move || {
            rt.note("Программа вышла вперёд, вернул фокус твоему окну")
        }))
    }
    /// A short general phrase about the current stage, for the light on the stage.
    fn now(&self, text: &str) {
        let text = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_end_matches(['.', '…'])
            .chars()
            .take(46)
            .collect::<String>();
        if !text.is_empty() {
            self.lock().doing.clone_from(&text);
            self.emit("now", json!(text))
        }
    }
    /// Says something to the user while the task goes on.
    fn tell(&self, text: &str) {
        let text: String = text.trim().chars().take(600).collect();
        if text.is_empty() {
            return;
        }
        self.emit("say", json!(tr(&text)));
        self.speak(&tr(&text));
        let main = self.app.get_webview_window("main");
        if main.is_some_and(|w| !w.is_focused().unwrap_or(true)) {
            let _ = self.notice("", &text, "");
        }
    }
    /// Hands a change over to the agent. With `now` it drops its current thought,
    /// otherwise it takes the change at the next step.
    fn steer(&self, text: &str, now: bool) -> Result<()> {
        let mut d = self.lock();
        ensure!(d.busy, "Задача уже завершена");
        ensure!(d.notes.len() < 10, "Слишком много уточнений подряд");
        d.urgent |= now;
        d.notes.push(text.into());
        Ok(())
    }
    /// Starts Harness ahead of the first command. The task waits for it if needed.
    fn warm(self: &Arc<Self>) {
        if self.straight() {
            return;
        }
        let rt = self.clone();
        thread::spawn(move || {
            let mut link = rt.link.lock().unwrap_or_else(|e| e.into_inner());
            let (model, session) = {
                let d = rt.lock();
                (s(&d.options, "model").to_owned(), d.session.clone())
            };
            if link.as_mut().is_some_and(|c| c.fits(&model, &session)) {
                return;
            }
            *link = None;
            // An error here is not shown. The task repeats the attempt and reports it.
            if let Ok(c) = acp::Client::open(&model, &session, &AtomicBool::new(false)) {
                let mut d = rt.lock();
                if d.session == session && d.options["model"] == model.as_str() {
                    d.session = c.sid.clone();
                    drop(d);
                    *link = Some(c);
                    rt.sync()
                }
            }
        });
    }
    /// Ends an idle Harness process so WSL can sleep.
    fn rest(&self) {
        if self.lock().mic.is_empty() {
            speech::rest()
        }
        let idle = {
            let d = self.lock();
            d.mic.is_empty() && !d.busy
        };
        let free = !self.lock().busy;
        for (link, idle) in [(&self.link, idle), (&self.side, free)] {
            if let Ok(mut link) = link.try_lock() {
                let old = |c: &acp::Client| c.used.elapsed() > Duration::from_secs(600);
                if idle && link.as_ref().is_some_and(old) {
                    *link = None
                }
            }
        }
    }
    fn reset(d: &mut State) {
        d.session = V::Null;
        d.talk.clear();
        d.usage = V::Null;
        d.chrome = id()
    }
    /// Sends the current look to every window.
    fn dress(&self) {
        let id = s(&self.lock().options, "theme").to_owned();
        let _ = self.app.emit("theme", themes::load(&id));
    }
    fn apply(&self, values: V) -> Result<V> {
        let values = validate(values)?;
        let mut d = self.lock();
        save(
            &home().join("settings.json"),
            &serde_json::to_vec_pretty(&values)?,
        )?;
        if d.options["model"] != values["model"] {
            if d.busy {
                // The task goes on with what it knows, only with another model.
                d.session = V::Null;
                d.usage = V::Null
            } else {
                Self::reset(&mut d)
            }
        }
        lang::set(&values);
        let dress = d.options["theme"] != values["theme"];
        let talk = (d.options["talk"] != values["talk"]).then(|| values["talk"] == true);
        d.options = values.clone();
        d.skin = false;
        d.ignore = Instant::now();
        drop(d);
        if values["duplex"] != true || values["talk"] != true || values["volume"] == "0" {
            self.silence()
        }
        self.sync();
        if dress {
            self.dress()
        }
        if let Some(on) = talk {
            let rt = self.app.state::<Core>().inner().clone();
            let source = rt.lock().source.clone();
            thread::spawn(move || {
                if let Err(e) = audio::attend(&rt, true, on, &source) {
                    rt.lock().options["talk"] = json!(false);
                    rt.sync();
                    rt.note(e)
                }
            });
        }
        Ok(values)
    }
    fn cancel(&self) {
        self.silence();
        self.spaces.revoke(self, None);
        let mut d = self.lock();
        if d.busy || d.ask.is_some() {
            self.stop.store(true, SeqCst);
            d.stopped = Some(Instant::now())
        }
        if d.mic == "record" {
            self.listen_stop.store(true, SeqCst)
        }
        d.ignore = Instant::now()
    }
    /// Shows a task as accepted. A stray phrase never gets this far.
    fn accept(&self, text: &str) {
        self.lock().stray = false;
        self.hide();
        self.clear_marks();
        self.sync();
        self.emit("task", json!(text))
    }
    /// With `stray` the phrase has no wake word, and the model decides first
    /// whether it was meant for Talking. Until then nothing changes on screen.
    fn start(self: &Arc<Self>, text: &str, voice: bool, stray: bool) -> Result<V> {
        self.start_checked(text, voice, stray, None, None)
    }
    fn start_checked(
        self: &Arc<Self>,
        text: &str,
        voice: bool,
        stray: bool,
        expected: Option<(bool, bool)>,
        route: Option<(V, bool)>,
    ) -> Result<V> {
        let text = text.trim().to_owned();
        ensure!(
            (1..=8000).contains(&text.chars().count()),
            "Введите от 1 до 8000 символов"
        );
        if self.drawn() && draw::wipe(&text) {
            self.clear_marks();
            self.note("Рисунок убран");
            let key = id();
            let mut d = self.lock();
            if d.jobs.len() >= 20 {
                if let Some(i) = d.jobs.iter().position(|(_, job)| job["state"] != "running") {
                    d.jobs.remove(i);
                }
            }
            let done = json!({"state":"done","text":tr("Рисунок убран"),"metrics":metrics::Metrics::default().summary(Duration::ZERO)});
            d.jobs.push_back((key.clone(), done));
            return Ok(json!({"task_id":key}));
        }
        let mut d = self.lock();
        ensure!(
            !d.busy && d.ask.is_none() && d.mic != "record",
            "Talking занят"
        );
        ensure!(
            !self.spaces.has_desktop(),
            "Дождись завершения параллельных задач"
        );
        let executing = route.as_ref().is_some_and(|(_, execute)| *execute);
        ensure!(!executing || !d.guide, "Сначала выключи подсказки");
        let guide = d.guide || route.is_some() && !executing;
        ensure!(
            expected.is_none_or(|value| value == (guide, d.walk)),
            "Режим изменился. Повтори команду"
        );
        if guide || executing {
            ensure!(
                d.mode != "ubuntu",
                "Подсказки доступны для окна Windows и активной вкладки Chrome"
            );
            ensure!(d.mode != "window" || d.target.is_some(), "Выбери окно");
        }
        let key = id();
        if route.is_some() {
            d.walk = true;
            d.guide = guide;
        }
        d.draft_route = None;
        d.busy = true;
        d.notes.clear();
        d.paused = false;
        d.urgent = false;
        d.web = false;
        d.crossed = None;
        d.drops.clear();
        d.task.clone_from(&text);
        d.trail = V::Null;
        d.action_checks.clear();
        d.doing.clear();
        d.step = 0;
        d.begun = Instant::now();
        d.metrics = Default::default();
        d.stray = stray;
        d.aloud = voice;
        self.stop.store(false, SeqCst);
        if d.jobs.len() >= 20 {
            d.jobs.pop_front();
        }
        d.jobs.push_back((key.clone(), json!({"state":"running"})));
        let mode = d.mode.clone();
        let target = d.target.clone();
        let options = d.options.clone();
        drop(d);
        self.silence();
        if stray {
            self.sync()
        } else {
            self.accept(&text)
        }
        if !guide && !executing {
            remarks::warm(self);
        }
        let rt = self.clone();
        let job_id = key.clone();
        let work = move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if guide || executing {
                    pc::guide::run(&rt, text, &mode, target, route)
                } else {
                    agent::run(&rt, text, voice, mode, target, options)
                }
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Ошибка рабочего потока")));
            // The user is still looking at a pointer shown on request.
            if !rt.presented() {
                rt.clear_pointer()
            }
            sandbox::close();
            let (state, msg) = match result {
                _ if rt.stop.load(SeqCst) => ("cancelled", "Отменено".into()),
                Ok(v) => ("done", v),
                Err(e) if e.is::<Stray>() => ("ignored", format!("{e:#}")),
                Err(e) => ("error", format!("{e:#}")),
            };
            let msg = tr(&msg);
            let review = state == "done"
                && rt.lock().action_checks.iter().any(|c| {
                    matches!(s(c, "outcome"), "unconfirmed" | "observed" | "error")
                        && matches!(
                            s(c, "action"),
                            "click"
                                | "fill"
                                | "enter"
                                | "type"
                                | "key"
                                | "terminal"
                                | "drag"
                                | "launch"
                                | "point"
                                | "right"
                                | "double"
                                | "reveal"
                        )
                });
            let warning =
                tr("Есть действия без подтверждённого результата. Проверь их перед повтором.");
            if review {
                rt.note(&warning);
            }
            if voice && state == "done" {
                if review {
                    rt.speak(&format!("{warning} {msg}"))
                } else {
                    rt.speak(&msg)
                }
            }
            let mut d = rt.lock();
            d.busy = false;
            if state != "done" {
                d.draft_route = None
            }
            let offer = d
                .draft_route
                .as_ref()
                .map(|v| json!({"route":v["route"],"place":v["place"],"how":v["how"]}));
            if (guide || executing) && state != "ignored" {
                d.guide = false;
                d.walk = false;
                d.guide_step = 0;
            }
            d.notes.clear();
            d.paused = false;
            d.skin = false;
            d.stray = false;
            // In a conversation the user may already be saying the next thing.
            if !audio::chatting(&d) {
                d.ignore = Instant::now()
            }
            let report = json!({"state":state,"text":msg,"metrics":d.metrics.summary(d.begun.elapsed()),"needs_review":review,"action_checks":std::mem::take(&mut d.action_checks)});
            // Removing a drawing can add a local job while this one runs.
            if let Some((_, job)) = d.jobs.iter_mut().find(|(id, _)| id == &job_id) {
                *job = report.clone();
            }
            drop(d);
            if guide && state != "done" && state != "ignored" {
                rt.clear_marks();
            }
            if state == "done"
                && rt
                    .app
                    .get_webview_window("main")
                    .is_some_and(|w| !w.is_focused().unwrap_or(true))
            {
                let _ = rt.popup(&msg, "");
            }
            rt.emit("result", report);
            if let Some(offer) = offer {
                rt.emit("route", offer)
            }
            rt.sync();
        };
        thread::Builder::new().name(AGENT.into()).spawn(work)?;
        Ok(json!({"task_id":key}))
    }
    fn tool(self: &Arc<Self>, name: &str, args: &V, internal: bool) -> Result<V> {
        match name {
            "status" => {
                return Ok(if internal {
                    self.agent_status()
                } else {
                    let mut v = self.status();
                    v["monitors"] = screens::describe(&screens::list());
                    v
                })
            }
            "list_tasks" if !internal => {
                let d = self.lock();
                let tasks: Vec<_> = d
                    .jobs
                    .iter()
                    .rev()
                    .map(|(key, v)| json!({"task_id":key,"state":v["state"]}))
                    .collect();
                return Ok(json!({"tasks":tasks}));
            }
            "task_result" => {
                return self
                    .lock()
                    .jobs
                    .iter()
                    .find(|(k, _)| k == s(args, "task_id"))
                    .map(|x| x.1.clone())
                    .context("Задача не найдена")
            }
            "cancel_task" => {
                self.cancel();
                return Ok(json!({"stop_requested":self.lock().busy}));
            }
            "run_task" => return self.start(s(args, "text"), false, false),
            "list_sources" | "search_sources" | "read_source" => {
                return sources::tool(self, name, args)
            }
            _ => (),
        }
        let mut d = self.lock();
        ensure!(
            (!d.busy || internal) && d.ask.is_none() && d.mic != "record",
            "Talking занят"
        );
        if !internal {
            self.stop.store(false, SeqCst)
        }
        if name == "new_session" {
            ensure!(
                !self.spaces.has_desktop(),
                "Дождись завершения параллельных задач"
            );
            Self::reset(&mut d);
            d.ignore = Instant::now();
            drop(d);
            self.sync();
            return Ok(json!({"started":true}));
        }
        let old = d.options.clone();
        drop(d);
        match name {
            "update_settings" => {
                let mut next = old.clone();
                for (k, v) in args["changes"].as_object().context("changes")? {
                    next[k] = v.clone()
                }
                let next = validate(next)?;
                if old == next {
                    return Ok(json!({"applied":false,"reason":tr("Значения уже установлены")}));
                }
                let diff = next
                    .as_object()
                    .unwrap()
                    .iter()
                    .filter(|(k, v)| old[*k] != **v)
                    .map(|(k, v)| format!("{k}   {} → {v}", old[k]))
                    .collect::<Vec<_>>()
                    .join("\n");
                ensure!(
                    self.ask(&format!("Изменить настройки Talking?\n{diff}"), None, false)?
                        == "yes",
                    "Отменено"
                );
                ensure!(self.lock().options == old, "Настройки уже изменились");
                Ok(json!({"applied":true,"settings":self.apply(next)?}))
            }
            "set_cursor" => self.set_cursor(args, &skin::obtain),
            // Only for the agent inside: another program looks at files by itself.
            "files" if internal => files::look(self, s(args, "text")),
            "reveal" if internal => files::reveal(self, s(args, "text")),
            "list_lessons" if internal => Ok(
                json!({"lessons":lessons::list().as_array().into_iter().flatten().filter(|v|v["route"].is_null()).collect::<Vec<_>>()}),
            ),
            "remember" if internal => {
                let (place, how) = (s(args, "where"), s(args, "how"));
                let place = lessons::site(place).unwrap_or_else(|| place.to_owned());
                let new = lessons::keep(self, vec![(place, how.to_owned())])?;
                Ok(json!({"remembered":new > 0}))
            }
            "forget" if internal => {
                lessons::forget(args["id"].as_u64().context("Такой записи в памяти нет")?)?;
                Ok(json!({"forgotten":true}))
            }
            "list_themes" | "read_theme" | "wear_theme" | "save_theme" => {
                themes::tool(self, name, args, internal)
            }
            "show_cursor" => Ok(json!({"shown_on": self.present(args)?})),
            "edit_source" | "restore_source" => {
                ensure!(old["no_edit"] != true, "Изменение файлов запрещено");
                sources::tool(self, name, args)
            }
            _ => bail!("Неизвестный инструмент"),
        }
    }
    /// Changes the look of the virtual pointer, also from a link or a file.
    fn set_cursor(&self, a: &V, obtain: &dyn Fn(&str) -> Result<skin::Found>) -> Result<V> {
        let (source, set) = (s(a, "source").trim(), s(a, "set").trim());
        // The picture or the set that is already here.
        let same = source == "file";
        let ready = same || matches!(source, "system" | "talking" | "off");
        ensure!(
            ready || !source.is_empty() && source.chars().count() <= 2000,
            "Укажи ссылку или файл"
        );
        let what = format!("{source} {set}");
        self.approve(&format!("Сменить курсор Talking?\n{}", what.trim()))?;
        if !ready {
            skin::store(&obtain(source)?)?
        }
        if !set.is_empty() && !matches!(source, "system" | "talking" | "off") {
            pack::choose(set)?
        }
        ensure!(
            !same || !skin::skin("file").is_null(),
            "Своего курсора ещё нет"
        );
        let mut next = self.lock().options.clone();
        next["cursor"] = json!(if ready { source } else { "file" });
        self.apply(next)?;
        let pack = if ready && !same {
            V::Null
        } else {
            pack::info()
        };
        match pack["pictures"].as_array() {
            Some(list) => self.note(format!(
                "Установлен набор курсоров «{}», видов: {}",
                s(&pack, "set"),
                list.len()
            )),
            None => self.note("Курсор Talking изменён"),
        }
        Ok(json!({"applied":true,"cursor":source,"installed":pack}))
    }
    fn ui(self: &Arc<Self>, op: &str, a: &V) -> Result<V> {
        match op {
            "output_start" => loopback::start(self, a)?,
            "output_stop" => loopback::stop(self),
            "output_state" => return Ok(loopback::snapshot(self)),
            "output_ask" => return loopback::answer(self, a),
            "silence" => self.silence(),
            "reply" => {
                let d = self.lock();
                let p = d.ask.as_ref().context("Диалог уже закрыт")?;
                ensure!(p.key == s(a, "key"), "Устаревший диалог");
                let text = s(a, "text");
                let listed = p.choices.iter().flatten().any(|v| v == text);
                if !listed && audio::halted(s(&d.options, "halt"), text) {
                    drop(d);
                    self.cancel();
                    return Ok(V::Null);
                }
                p.tx.send(s(a, "text").to_owned())?;
                return Ok(V::Null);
            }
            "submit" => {
                return self.start_checked(
                    s(a, "text"),
                    a["voice"] == true,
                    false,
                    a["guide"].as_bool().map(|g| (g, a["walk"] == true)),
                    None,
                )
            }
            // The stop word works in writing too.
            "steer" if audio::halted(s(&self.lock().options.clone(), "halt"), s(a, "text")) => {
                self.cancel()
            }
            "steer" => remarks::hear(self, s(a, "text"), true, false)?,
            "hold" => self.hold(),
            "resume" => self.resume(),
            "cancel" => self.cancel(),
            "release_spaces" => self.spaces.release_external(),
            "plan_folders" => return Ok(files::plan_folders()),
            "plan_list" | "plan_save" | "plan_forget" => return self.spaces.plans(op, s(a, "id")),
            "parallel_tabs" => return self.spaces.tabs(self),
            "parallel_start" => return self.spaces.launch(self, a),
            "parallel_stop" => self.spaces.stop_desktop(self, s(a, "key"))?,
            "reset" => return self.tool("new_session", a, false),
            "status" => return Ok(self.ui_status()),
            "windows" => return Ok(json!(pc::windows()?)),
            "listen" => {
                let on = a["on"] == true;
                audio::attend(self, a["what"] == "talk", on, s(a, "source"))?;
                if on {
                    self.warm()
                }
            }
            "audio" => {
                audio::toggle(self, s(a, "mode"), s(a, "source"))?;
                if s(a, "mode") != "off" {
                    self.warm()
                }
            }
            "addresses" | "devices" | "pair" | "connect" | "download" | "closeDownload" => {
                return phone::ui(self, op, a)
            }
            "findKeys" => return Ok(keys::search()),
            "addKeys" => {
                let rows = keys::adopt();
                let mut d = self.lock();
                if !d.busy {
                    Self::reset(&mut d)
                }
                drop(d);
                self.sync();
                return Ok(rows);
            }
            "key" => {
                let models = keys::store(s(a, "service"), s(a, "key"), s(a, "url"))?;
                let mut d = self.lock();
                if !d.busy {
                    Self::reset(&mut d)
                }
                drop(d);
                self.sync();
                return Ok(json!({ "models": models }));
            }
            "themes" => return Ok(themes::list()),
            "theme" => return Ok(themes::load(s(a, "id"))),
            "newTheme" => {
                let id = themes::create(s(a, "name"))?;
                themes::open(&id)?;
                return Ok(json!({ "id": id }));
            }
            "installTheme" => {
                return Ok(json!({"id": themes::install(s(a, "name"), s(a, "data"))?}))
            }
            "worn" => {
                let mut d = self.lock();
                if d.options["theme"] == a["id"] {
                    d.worn = Some(a["wrong"].clone())
                }
            }
            "openThemes" => themes::open(s(a, "id"))?,
            "skin" => return Ok(skin::skin(s(a, "kind"))),
            "cursor" => {
                skin::store(&skin::Found::One(skin::decode(s(a, "data"))?))?;
                self.lock().skin = false;
                return Ok(skin::skin("file"));
            }
            "terminal" => return Ok(json!({"ready":sandbox::ready()})),
            "terminalSetup" => return sandbox::setup(self),
            "terminalRemove" => return sandbox::remove(self),
            "trusted" => return Ok(trust::list()),
            "trust" => return trust::add(s(a, "place"), s(a, "what")),
            "distrust" => return trust::remove(a["id"].as_u64().context("id")?),
            "save_route" => {
                let draft = {
                    let d = self.lock();
                    ensure!(!d.busy, "Talking занят");
                    d.draft_route
                        .clone()
                        .filter(|v| v["route"] == a["route"])
                        .context("Подсказка уже изменилась")?
                };
                lessons::store_route(self, draft)?;
                let mut d = self.lock();
                if d.draft_route
                    .as_ref()
                    .is_some_and(|v| v["route"] == a["route"])
                {
                    d.draft_route = None
                }
                return Ok(V::Null);
            }
            "voice_offer" => return realtime::answer(a),
            "voice_outputs" => return duplex::outputs(),
            "voice_route" => {
                let name = s(a, "name");
                if !name.is_empty() {
                    if name.contains("VB-Audio Virtual Cable") {
                        let status = cable::status()?;
                        ensure!(
                            status["unsafeDefault"] != true && status["restart"] != true,
                            "Check Windows default devices and restart status"
                        );
                    }
                    ensure!(
                        duplex::outputs()?
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|v| v == name),
                        "Audio output unavailable"
                    );
                }
                let mut route = duplex::Route::new(name, a["micOnly"] == true)?;
                if let duplex::Route::Cable(_, gain) = &mut route {
                    *gain = a["gain"].as_u64().unwrap_or(100).min(100) as u16;
                }
                *self.cable.lock().unwrap() = route;
                self.silence();
                return Ok(V::Null);
            }
            "route_rules" => {
                lessons::configure(s(a, "route"), &a["rules"])?;
                return Ok(lessons::list());
            }
            "replay" | "execute_route" => {
                let mut route = lessons::saved_route(s(a, "route"))?;
                if op == "execute_route" && route.get("rules").is_some() {
                    ensure!(
                        route["rules"] == a["rules"],
                        "Параметры изменились. Открой память заново"
                    );
                    route["values"] = a["values"].clone();
                }
                let name = s(&route, "how").to_owned();
                return self.start_checked(
                    &name,
                    false,
                    false,
                    None,
                    Some((route, op == "execute_route")),
                );
            }
            "lessons" => return Ok(lessons::list()),
            "forget" => {
                lessons::remove(
                    a["id"].as_u64().context("Такой записи в памяти нет")?,
                    a["route"].as_str(),
                )?;
                return Ok(lessons::list());
            }
            "cursorSet" => {
                pack::choose(s(a, "name"))?;
                self.lock().skin = false;
                return Ok(skin::skin("file"));
            }
            "models" => return Ok(models::list(self)),
            "modelImage" => return Ok(models::image(s(a, "model"))),
            "setModelImage" => return models::store(s(a, "model"), s(a, "data")),
            "installSpeech" => install::toggle(self, s(a, "source"))?,
            "hexModels" => return hex::models(),
            "hexUse" => {
                let (model, language) = (s(a, "model").to_owned(), s(a, "language").to_owned());
                ensure!(
                    !model.is_empty() && hex::known(&model) && hex::known(&language),
                    "Выбери модель"
                );
                let rt = self.clone();
                install::start(self, move |stop, show| {
                    hex::prepare(&model, &language, stop, show)?;
                    let mut options = rt.lock().options.clone();
                    options["engine"] = json!("hex");
                    options["hex_model"] = json!(model);
                    options["hex_language"] = json!(language);
                    rt.apply(options).map(drop)
                })?
            }
            "dropSpeech" => install::restore(self)?,
            "health" => return Ok(health::report(self)),
            "chrome" => return pc::chrome(json!({"action":"ping"})),
            "register" => return pc::register(),
            "save" => {
                ensure!(self.lock().ask.is_none(), "Сначала ответь на вопрос");
                self.apply(a.clone())?;
            }
            "guide_next" => {
                let mut d = self.lock();
                ensure!(
                    d.busy
                        && d.walk
                        && d.guide_step > 0
                        && a["step"] == d.guide_step
                        && d.notes.is_empty(),
                    "Подсказка уже изменилась"
                );
                d.notes.push("дальше".into());
                d.urgent = true;
                drop(d);
                self.resume();
            }
            "guide" => {
                let mut d = self.lock();
                ensure!(
                    !d.busy && d.ask.is_none() && !self.spaces.has_desktop(),
                    "Talking занят"
                );
                ensure!(
                    d.mode != "ubuntu" || a["on"] != true,
                    "Подсказки доступны для окна Windows и активной вкладки Chrome"
                );
                d.guide = a["on"].as_bool().context("Режим")?;
                d.walk = d.guide && a["walk"] == true;
                d.ignore = Instant::now();
                drop(d);
                agent::forget(self);
            }
            "workspace" => {
                let mut d = self.lock();
                ensure!(d.ask.is_none(), "Сначала ответь на вопрос");
                if d.busy {
                    // The task stays where it is, but confirmations may be
                    // turned on and off at any moment.
                    ensure!(d.mode == s(a, "mode"), "Среду можно сменить после задачи");
                    d.auto = a["auto"] == true;
                    drop(d);
                    self.sync();
                    return Ok(V::Null);
                }
                ensure!(
                    matches!(s(a, "mode"), "computer" | "window" | "ubuntu"),
                    "Режим"
                );
                ensure!(
                    !d.guide || a["mode"] != "ubuntu",
                    "Подсказки доступны для окна Windows и активной вкладки Chrome"
                );
                d.mode = s(a, "mode").into();
                d.target = serde_json::from_value(a["target"].clone())?;
                d.auto = a["auto"] == true;
                d.ignore = Instant::now()
            }
            _ => bail!("Неизвестная команда"),
        }
        self.sync();
        Ok(V::Null)
    }
}
#[tauri::command]
async fn command(
    window: tauri::WebviewWindow,
    rt: tauri::State<'_, Core>,
    op: String,
    args: V,
) -> Result<V, String> {
    let rt = rt.inner().clone();
    if op == "hide" {
        rt.hide();
        return Ok(V::Null);
    }
    if op == "clearMarks" {
        rt.rest_hints();
        return Ok(V::Null);
    }
    if op == "open" {
        rt.hide();
        if let Some(w) = rt.app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
        return Ok(V::Null);
    }
    if op == "link" {
        return pc::browse(s(&args, "url"))
            .map(|_| V::Null)
            .map_err(|e| tr(&format!("{e:#}")));
    }
    if window.label() != "main" && op != "reply" {
        return Err(tr("Недоступно"));
    }
    // These local settings cannot be invoked by the task planner or MCP.
    tauri::async_runtime::spawn_blocking(move || {
        let result = match op.as_str() {
            "cable_gain" => {
                if let duplex::Route::Cable(_, gain) = &mut *rt.cable.lock().unwrap() {
                    *gain = args["gain"].as_u64().unwrap_or(100).min(100) as u16;
                }
                Ok(V::Null)
            }
            "edit_plan" => {
                let v = rt.spaces.edit_plan(&args);
                rt.sync();
                v
            }
            "cable_status" => cable::status(),
            "cable_install" if args["consent"] == true => cable::setup(),
            "cable_test" if args["consent"] == true => duplex::signal(&rt),
            _ => rt.ui(&op, &args),
        };
        match result {
            Ok(V::String(v)) => Ok(json!(tr(&v))),
            r => r.map_err(|e| tr(&format!("{e:#}"))),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
/// The state of an app that has just started.
fn fresh(app: AppHandle, options: V) -> Core {
    Arc::new(Runtime {
        output: Mutex::default(),
        cable: Default::default(),
        testing: AtomicBool::new(false),
        playback: Default::default(),
        spaces: Default::default(),
        app,
        state: Mutex::new(State {
            options,
            offer: V::Null,
            mode: "computer".into(),
            target: None,
            guide: false,
            walk: false,
            guide_step: 0,
            draft_route: None,
            auto: false,
            busy: false,
            session: V::Null,
            usage: V::Null,
            chrome: id(),
            jobs: VecDeque::new(),
            ask: None,
            mic: "".into(),
            source: "pc".into(),
            named: false,
            web: false,
            crossed: None,
            drops: vec![],
            stray: false,
            aloud: false,
            worn: None,
            urgent: false,
            remarks: vec![],
            judging: false,
            stopped: None,
            task: String::new(),
            trail: V::Null,
            action_checks: vec![],
            doing: String::new(),
            step: 0,
            metrics: Default::default(),
            begun: Instant::now(),
            ignore: Instant::now(),
            download: None,
            notes: vec![],
            paused: false,
            talk: vec![],
            blind: String::new(),
            skin: false,
            mouse: "",
        }),
        link: Mutex::new(None),
        side: Mutex::new(None),
        typed: Mutex::new(None),
        stop: Flag::default(),
        listen_stop: Flag::default(),
        early: Mutex::default(),
        ahead: Mutex::default(),
        finish: AtomicBool::new(false),
        board: Mutex::default(),
    })
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--install-vb-cable") {
        std::process::exit(cable::cli());
    }
    if let Some(h) = std::env::args()
        .nth(1)
        .and_then(|v| v.strip_prefix("--capture=")?.parse::<isize>().ok())
    {
        if pc::capture(h).is_err() {
            std::process::exit(1)
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--watch") {
        let _ = watch::serve();
        return;
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .setup(|app| {
            let p = home().join("settings.json");
            let (mut options, partly) = if p.exists() {
                recall(&fs::read(&p).unwrap_or_default())
            } else {
                (defaults(), false)
            };
            if partly {
                // The next change would write over what was not understood.
                let _ = fs::copy(&p, p.with_extension("old.json"));
            }
            // The microphone is off after a start, and the switch must not lie.
            options["talk"] = json!(false);
            lang::set(&options);
            thread::spawn(sandbox::sweep);
            let rt = fresh(app.handle().clone(), options);
            app.manage(rt.clone());
            pc::emergency(rt.clone());
            pc::prepare();
            let ep = talking::serve("mcp", move |q| {
                let name = s(&q, "name");
                if pc::workspace::handles(name) {
                    return rt.spaces.call(&rt, s(&q, "client"), name, &q["arguments"]);
                }
                rt.tool(name, &q["arguments"], false)
                    .map_err(|e| anyhow::anyhow!(tr(&format!("{e:#}"))))
            })?;
            app.manage(Mutex::new(Some(ep)));
            // Pages call the backend as soon as they load, so the state comes first.
            // The look is there before the first frame.
            let rt = app.state::<Core>().inner().clone();
            let look = themes::load(s(&rt.lock().options, "theme"));
            for config in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?
                    .initialization_script(format!("window.__LOOK__={look}"))
                    .build()?;
            }
            themes::watch(rt);
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if w.label() == "main" {
                    api.prevent_close();
                    let app = w.app_handle().clone();
                    let rt = app.state::<Core>().inner().clone();
                    rt.cancel();
                    rt.listen_stop.store(true, SeqCst);
                    loopback::stop(&rt);
                    let _ = w.hide();
                    thread::spawn(move || {
                        for _ in 0..120 {
                            let idle = {
                                let d = rt.lock();
                                !d.busy && d.mic.is_empty() && d.ask.is_none()
                            };
                            if idle {
                                break;
                            }
                            thread::sleep(Duration::from_millis(100));
                        }
                        app.exit(0);
                    });
                } else {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![command])
        .build(tauri::generate_context!())
        .expect("Не удалось запустить Talking");
    app.run(|app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            let rt = app.state::<Core>();
            rt.cancel();
            if let Ok(mut link) = rt.link.try_lock() {
                *link = None
            }
            rt.listen_stop.store(true, SeqCst);
            if let Some(stop) = &rt.lock().download {
                stop.store(true, SeqCst)
            }
            app.state::<Mutex<Option<talking::Endpoint>>>()
                .lock()
                .unwrap()
                .take();
        }
    });
}
#[cfg(test)]
mod waiting {
    use super::*;
    #[test]
    fn silence() {
        let stop = Flag::default();
        let (tx, rx) = mpsc::channel();
        assert_eq!(wait(&rx, &stop, Some(Duration::from_millis(150))), None);
        let late = tx.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(700));
            let _ = late.send("yes".into());
        });
        assert_eq!(wait(&rx, &stop, None).as_deref(), Some("yes"));
        let flag = stop.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            flag.store(true, SeqCst)
        });
        assert_eq!(wait(&rx, &stop, None), None);
    }
}
#[cfg(test)]
mod settings {
    use super::*;
    fn read(v: V) -> (V, bool) {
        recall(v.to_string().as_bytes())
    }
    #[test]
    fn start_with_any_file() {
        for raw in ["", "{", "[]", "null", "{\"wake\":"] {
            assert_eq!(recall(raw.as_bytes()), (defaults(), true), "{raw}")
        }
        let mut mine = defaults();
        mine["wake"] = json!("Комета");
        mine["volume"] = json!("35");
        mine["ask_new"] = json!(false);
        assert_eq!(read(mine.clone()), (mine.clone(), false));
        // A field of a newer version, a value it knows and a value of another kind.
        let mut newer = mine.clone();
        newer["later"] = json!({"a":1});
        newer["cursor"] = json!("hologram");
        newer["live"] = json!("yes");
        assert_eq!(read(newer), (mine, true));
        // The usual values alone would not let these two change places.
        let mut swapped = defaults();
        swapped["wake"] = defaults()["halt"].clone();
        swapped["halt"] = json!("Отбой");
        swapped["later"] = json!(1);
        let (v, _) = read(swapped);
        assert_eq!((s(&v, "wake"), s(&v, "halt")), ("Stop, DeepSeek", "Отбой"));
    }
    #[test]
    fn a_change_stays_strict() {
        let mut v = defaults();
        v["later"] = json!(true);
        assert!(validate(v).is_err());
    }
}
