use super::*;
#[path = "progress.rs"]
mod progress;
use regex::Regex;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;
struct Unique(V);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Decode;
        impl<'de> Visitor<'de> for Decode {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
                let mut out = json!({});
                while let Some((k, Unique(v))) = map.next_entry::<String, Unique>()? {
                    if out.get(&k).is_some() {
                        return Err(de::Error::custom("Повтор поля"));
                    }
                    out[k] = v;
                }
                Ok(Unique(out))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Unique, A::Error> {
                let mut out = vec![];
                while let Some(Unique(v)) = seq.next_element()? {
                    out.push(v)
                }
                Ok(Unique(V::Array(out)))
            }
            fn visit_str<E>(self, v: &str) -> Result<Unique, E> {
                Ok(Unique(json!(v)))
            }
            fn visit_bool<E>(self, v: bool) -> Result<Unique, E> {
                Ok(Unique(json!(v)))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Unique, E> {
                Ok(Unique(json!(v)))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Unique, E> {
                Ok(Unique(json!(v)))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Unique, E> {
                Ok(Unique(json!(v)))
            }
            fn visit_unit<E>(self) -> Result<Unique, E> {
                Ok(Unique(V::Null))
            }
        }
        d.deserialize_any(Decode)
    }
}
/// One object, whatever it is about.
pub fn object(raw: &str) -> Result<V> {
    let input = raw
        .trim()
        .trim_start_matches("```json")
        .trim_matches('`')
        .trim();
    let mut it = serde_json::Deserializer::from_str(input).into_iter::<Unique>();
    let Unique(a) = it.next().context("Пустой ответ")??;
    ensure!(
        a.is_object() && matches!(input[it.byte_offset()..].trim(), "" | "}"),
        "Некорректное действие"
    );
    Ok(a)
}
/// An object that names an action.
pub fn parse(raw: &str) -> Result<V> {
    let a = object(raw)?;
    ensure!(!s(&a, "action").trim().is_empty(), "Некорректное действие");
    ensure!(
        a.get("text").is_none_or(V::is_string)
            && (!matches!(s(&a, "action"), "done" | "answer" | "ask")
                || !s(&a, "text").trim().is_empty()),
        "Пустой текст"
    );
    Ok(a)
}
const FORMAT: &str = "Неверный формат ответа модели";
/// Whether a repeated request to the model can help.
fn passing(e: &anyhow::Error) -> bool {
    let text = e.to_string();
    e.to_string() != FORMAT
        && !e.is::<Cut>()
        && !limited(e)
        && !text.contains("ключ")
        && !e.to_string().contains("Неизвестная модель")
}
/// Repeats a request after a lost connection or a timeout. An answer only
/// describes the next step, so asking again does not repeat any action.
/// With a sink the finished steps of a series are handed over at once.
fn turn(
    rt: &Runtime,
    purpose: &'static str,
    prompt: &str,
    image: Option<&String>,
    mut sink: Option<&mut series::Sink>,
) -> Result<V> {
    for pause in [1, 4] {
        match request(rt, purpose, prompt, image, again(&mut sink)) {
            Err(e) if passing(&e) && !rt.stop.load(SeqCst) => {
                rt.note(format!("Модель не ответила, повторяю · {e:#}"));
                wait(rt, pause)?
            }
            r => return r,
        }
    }
    request(rt, purpose, prompt, image, sink)
}
fn again<'a>(sink: &'a mut Option<&mut series::Sink>) -> Option<&'a mut series::Sink<'a>> {
    match sink {
        Some(sink) => Some(&mut **sink),
        None => None,
    }
}
fn wait(rt: &Runtime, seconds: u64) -> Result<()> {
    let begin = Instant::now();
    while begin.elapsed().as_secs() < seconds {
        check(&rt.stop)?;
        thread::sleep(Duration::from_millis(50))
    }
    check(&rt.stop)
}
fn request(
    rt: &Runtime,
    purpose: &'static str,
    prompt: &str,
    image: Option<&String>,
    mut sink: Option<&mut series::Sink>,
) -> Result<V> {
    let image = image.filter(|_| !rt.blind());
    let raw = match send(rt, purpose, prompt, image, again(&mut sink)) {
        // Some models read only text. The task goes on by elements.
        Err(e) if image.is_some() && pictures(&e) => {
            {
                let mut d = rt.lock();
                d.blind = s(&d.options, "model").to_owned()
            }
            rt.note("Эта модель не принимает изображения, работаю по элементам окна");
            send(rt, purpose, prompt, None, sink)?
        }
        r => r?,
    };
    check(&rt.stop)?;
    parse(&raw).context(FORMAT)
}
fn pictures(e: &anyhow::Error) -> bool {
    let text = format!("{e:#}").to_lowercase();
    ["image", "vision", "multimodal", "изображен"]
        .iter()
        .any(|v| text.contains(v))
}
fn send(
    rt: &Runtime,
    purpose: &'static str,
    prompt: &str,
    image: Option<&String>,
    sink: Option<&mut series::Sink>,
) -> Result<String> {
    // A pause lets the thought come to its end, only new words interrupt it.
    let cut = || rt.overruled();
    let metrics = rt.lock().metrics.for_request(purpose);
    if rt.straight() {
        let (model, mut talk) = {
            let d = rt.lock();
            (s(&d.options, "model").to_owned(), d.talk.clone())
        };
        let v = direct::prompt(
            &model, &mut talk, prompt, image, &rt.stop, &cut, sink, &metrics,
        )?;
        {
            let mut d = rt.lock();
            d.talk = talk;
            if d.options["model"] == model.as_str() {
                d.usage = v["usage"].clone()
            }
        }
        rt.sync();
        return Ok(s(&v, "answer").into());
    }
    // Warming up may hold the connection, so waiting must react to a stop.
    let mut link = loop {
        check(&rt.stop)?;
        match rt.link.try_lock() {
            Ok(v) => break v,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            _ => thread::sleep(Duration::from_millis(20)),
        }
    };
    let (model, session) = {
        let d = rt.lock();
        (s(&d.options, "model").to_owned(), d.session.clone())
    };
    if !link.as_mut().is_some_and(|c| c.fits(&model, &session)) {
        *link = None;
        *link = Some(acp::Client::open(&model, &session, &rt.stop).context(
            "Harness в WSL не запустился. Можно обойтись без него: сохрани ключ в разделе «Подключения»",
        )?);
    }
    let client = link.as_mut().unwrap();
    let sid = client.sid.clone();
    let result = client.prompt(prompt, image, &rt.stop, &cut, &metrics);
    let clean = client.clean && result.as_ref().is_err_and(|e| e.is::<Cut>());
    if result.is_err() && !clean {
        // An unfinished answer would mix with the next one.
        *link = None
    }
    {
        let mut d = rt.lock();
        // Another model may have been chosen meanwhile, and it starts anew.
        if d.options["model"] == model.as_str() {
            d.session = sid;
            if let Ok(v) = &result {
                d.usage = v["usage"].clone()
            }
        }
    }
    rt.sync();
    Ok(s(&result?, "answer").into())
}
/// Expands one answer into the steps to run in a row.
fn steps(a: &V, mode: &str) -> Result<Vec<V>> {
    let mut list = if a["action"] == "batch" {
        let list = a["steps"].as_array().context("steps")?.clone();
        ensure!((1..=8).contains(&list.len()), "В серии от 1 до 8 шагов");
        for v in &list {
            serial(v, mode)?
        }
        list
    } else {
        vec![a.clone()]
    };
    for v in &mut list {
        clean(v)?
    }
    Ok(list)
}
/// Whether the step may be a part of a series.
fn serial(a: &V, mode: &str) -> Result<()> {
    let op = s(a, "action");
    ensure!(
        match mode {
            "chrome" => matches!(op, "click" | "fill" | "enter" | "right" | "hover"),
            "computer" | "window" => {
                pc::pointing(op) || matches!(op, "click" | "fill" | "focus" | "type" | "key")
            }
            _ => false,
        },
        "Действие недоступно в серии"
    );
    Ok(())
}
fn clean(a: &mut V) -> Result<()> {
    let a = a.as_object_mut().context("Некорректный шаг")?;
    // Only Talking may mark a step as confirmed.
    if let Some(label) = a.get("expect") {
        ensure!(
            label
                .as_str()
                .is_some_and(|v| (1..=145).contains(&v.trim().chars().count())),
            "Invalid expected label"
        );
    }
    a.remove("confirmed");
    a.remove("under");
    Ok(())
}
/// One step of a series that is still being written goes through the same
/// checks as a finished answer.
fn single(raw: &str, mode: &str, state: &V, options: &V) -> Result<V> {
    let mut a = parse(raw)?;
    serial(&a, mode)?;
    clean(&mut a)?;
    let mut list = vec![a];
    bind(&mut list, mode, state)?;
    policy::allowed(options, mode, &list[0], state)?;
    Ok(list.remove(0))
}
/// Asks for the user's consent where the step needs it.
fn consent(
    rt: &Runtime,
    mode: &str,
    state: &V,
    pc: Option<&pc::Computer>,
    a: &mut V,
) -> Result<()> {
    let op = s(a, "action").to_owned();
    let detail = s(a, "text").to_owned();
    if mode == "ubuntu" && (op == "terminal" || op == "launch" && detail == "terminal") {
        rt.approve(&format!("Терминал Ubuntu · {detail}"))?
    }
    // It will be refused anyway, so there is nothing to ask about.
    if pc.is_some_and(|p| p.barred(a).is_err()) {
        return Ok(());
    }
    let row = policy::row(state, a)
        .map(V::to_string)
        .or_else(|| a["under"].as_str().map(str::to_owned));
    // The user may have turned the question off during this very task.
    let options = rt.lock().options.clone();
    let here = trust::here(mode, state, pc.and_then(|p| p.place()));
    let trust = here.as_deref().map(trust::of).unwrap_or_default();
    if let Some(reason) = policy::pause(&options, trust, mode, a, state) {
        let place = state["url"].as_str().unwrap_or(s(state, "title"));
        let what = match reason {
            policy::SEND => "send",
            policy::DELETE => "delete",
            _ => "",
        };
        let offer = match &here {
            Some(place) if !what.is_empty() => {
                json!({"place":place,"what":what,"site":mode == "chrome"})
            }
            _ => V::Null,
        };
        let answer = rt.permit(
            &format!(
                "{reason} · {place}\n{op} {}\n{detail}",
                row.as_deref().unwrap_or_default()
            ),
            offer.clone(),
        )?;
        match (answer.as_str(), &here) {
            ("yes", _) => (),
            ("always" | "all", Some(place)) if offer.is_object() => {
                let what = if answer == "all" { "all" } else { what };
                trust::add(place, what)?;
                rt.note(format!(
                    "Больше не спрашиваю · {place}. Убрать это можно в настройках"
                ))
            }
            _ => return Err(Denied.into()),
        }
        a["confirmed"] = json!(true)
    } else if trust.all
        || policy::pause(&options, trust::Trust::default(), mode, a, state).is_some()
    {
        a["confirmed"] = json!(true)
    }
    if mode == "chrome" && matches!(op.as_str(), "click" | "fill" | "enter" | "right") {
        let row = row.context("Устаревший элемент")?;
        rt.approve_step(a, &format!("Chrome · {op} {row}\n{detail}"))?
    }
    Ok(())
}
/// A series that runs while the model is still writing it.
struct Live {
    run: pc::Run,
    acts: Vec<V>,
    spent: Duration,
    _keep: Option<keeper::Keeper>,
}
/// Checks a series against the current view before anything runs. A step that
/// refers to a missing element cuts the series there, so the valid beginning
/// still runs. A series without a valid beginning goes back to the model.
fn bind(list: &mut Vec<V>, mode: &str, state: &V) -> Result<()> {
    let mut last = V::Null;
    for i in 0..list.len() {
        let a = &mut list[i];
        if let Some(expected) = a["expect"].as_str() {
            let col = if matches!(mode, "chrome" | "ubuntu") {
                1
            } else {
                2
            };
            ensure!(
                matches!(
                    s(a, "action"),
                    "click"
                        | "enter"
                        | "right"
                        | "hover"
                        | "scroll"
                        | "point"
                        | "double"
                        | "drag"
                        | "type"
                        | "key"
                        | "launch"
                ) && !state["controls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|r| r[col] == expected.trim()),
                "Expected a new label after action"
            );
        }
        if let Some(n) = a["id"].as_str().and_then(|v| v.trim().parse::<u64>().ok()) {
            a["id"] = json!(n)
        }
        let op = s(a, "action").to_owned();
        ensure!(
            match mode {
                "window" => {
                    pc::pointing(&op)
                        || matches!(
                            op.as_str(),
                            "done"
                                | "ask"
                                | "inspect"
                                | "fill"
                                | "click"
                                | "type"
                                | "key"
                                | "screenshot"
                        )
                }
                "ubuntu" => matches!(
                    op.as_str(),
                    "done" | "ask" | "inspect" | "click" | "key" | "type" | "terminal" | "launch"
                ),
                "chrome" => matches!(
                    op.as_str(),
                    "done"
                        | "ask"
                        | "switch"
                        | "inspect"
                        | "open"
                        | "find"
                        | "active"
                        | "go"
                        | "click"
                        | "fill"
                        | "enter"
                        | "right"
                        | "hover"
                        | "scroll"
                        | "tab"
                        | "images"
                        | "cursor"
                        | "files"
                        | "reveal"
                        | "terminal"
                ),
                _ => true,
            },
            "Действие «{op}» здесь недоступно"
        );
        // Enter right after filling a field means the same field.
        if op == "enter" && a["id"].is_null() {
            a["id"] = last.clone()
        }
        let precise = matches!(op.as_str(), "click" | "fill" | "enter")
            || mode == "chrome" && matches!(op.as_str(), "right" | "hover");
        if precise && policy::row(state, a).is_none() {
            ensure!(
                i > 0,
                "Для «{op}» нужен id из controls текущего состояния, а «{}» там нет",
                a["id"]
            );
            list.truncate(i);
            break;
        }
        if op == "fill" {
            last = a["id"].clone()
        }
    }
    Ok(())
}
/// A site that does not open or a page that is stuck is not a reason to stop: the
/// model learns about it and tries something else.
fn seen(mut state: V) -> V {
    if let Some(text) = state["problem"].as_str().map(str::to_owned) {
        state["error"] = json!(text)
    }
    state
}
/// An action in Windows that has failed unexpectedly. The model gets a fresh view
/// with the reason, and only if there is no view the user is asked.
fn retry(rt: &Core, engine: &mut pc::Computer, e: anyhow::Error) -> Result<V> {
    let text = format!("{e:#}");
    if ends(rt, &e) || e.is::<Cut>() || text.contains("Остановился") {
        return Err(e);
    }
    match engine.step(rt, &[json!({"action":"inspect"})]) {
        Ok(mut state) => {
            state["error"] = json!(text);
            Ok(state)
        }
        Err(_) => Err(e),
    }
}
/// Reports a failed page action to the model. If the user has closed the tab,
/// or Chrome does not answer at all, the task still ends.
fn chrome_step(rt: &Runtime, sid: &str, q: V) -> Result<V> {
    let error = match pc::chrome_step(rt, q) {
        Ok(v) => return Ok(seen(v)),
        Err(e) => e,
    };
    check(&rt.stop)?;
    let text = format!("{error:#}");
    if text.contains("Вкладка закрыта") {
        return Err(error);
    }
    for pause in [0, 2, 5] {
        wait(rt, pause)?;
        if let Ok(state) = pc::chrome_step(rt, json!({"session":sid,"action":"inspect"})) {
            let mut state = seen(state);
            state["error"] = json!(text);
            return Ok(state);
        }
    }
    blind(&text).ok_or(error)
}
/// No page can be seen at all. The model may still open another address, but without
/// Chrome itself there is nothing it could do.
fn blind(text: &str) -> Option<V> {
    let lost = [
        "Проверь расширение",
        "Связь с Chrome",
        "Выбери обычное окно",
    ];
    (!lost.iter().any(|l| text.contains(l)))
        .then(|| json!({"title":"","url":"","controls":[],"text":"","error":text}))
}
fn remember(history: &mut VecDeque<V>, a: &V) {
    if history.len() == 8 {
        history.pop_front();
    }
    history.push_back(a.clone())
}
/// The first step that route suggested together with the type of the request.
fn opening(intent: &V, mode: &str) -> Option<V> {
    let next = &intent["next"];
    let text = s(next, "text").trim();
    let fits = match mode {
        "computer" => next["action"] == "search" && text.chars().count() <= 60,
        "chrome" => {
            next["action"] == "active"
                || next["action"] == "find" && text.chars().count() <= 100
                || next["action"] == "open"
                    && (text.starts_with("https://") || text.starts_with("http://"))
        }
        _ => false,
    };
    (fits && (!text.is_empty() || next["action"] == "active"))
        .then(|| json!({"action":next["action"],"text":text}))
}
/// "Turn on the song" is done only when something plays. Finding it is not enough.
fn silent(task: &str, state: &V) -> bool {
    static RE: std::sync::OnceLock<[Regex; 2]> = std::sync::OnceLock::new();
    let [verb, what] = RE.get_or_init(|| {
        [
            r"(?i)\b(?:включи|включить|включай|поставь|запусти|воспроизведи|сыграй|врубай|вруби|play|put on)\b",
            r"(?i)\b(?:песн|трек|музык|альбом|плейлист|видео|клип|подкаст|радио|song|track|music|album|playlist|video|podcast|radio)|spotify|спотифай|youtube|ютуб",
        ]
        .map(|p| Regex::new(p).unwrap())
    });
    let place = Regex::new(r"(?i)spotify|youtube|music\.|soundcloud|deezer|zvuk").unwrap();
    verb.is_match(task)
        && (what.is_match(task) || state["media"].is_object() || place.is_match(s(state, "url")))
        && state["media"]["playing"] != true
}
fn local_question(task: &str) -> Option<V> {
    let excel = Regex::new(r"(?i)\b(?:excel|[эе]кс[еэ]л(?:ь|е|я|ем)?)\b").unwrap();
    let has = |p: &str| Regex::new(&format!("(?i){p}")).unwrap().is_match(task);
    let mut matches = excel.find_iter(task);
    let frag = matches.next()?.as_str();
    if matches.next().is_none()
        && has(include_str!("../prompts/tech.txt"))
        && !has(include_str!("../prompts/sheet.txt"))
    {
        Some(
            json!({"action":"clarify","fragment":frag,"text":"Ты имел в виду WSL или Excel?","choices":["WSL","Excel"]}),
        )
    } else {
        None
    }
}
/// A program opened while the user was still speaking.
pub struct Early {
    task: String,
    /// The result, once there is one. An empty one means that nothing was opened.
    done: Mutex<Option<String>>,
}
impl Early {
    fn note(&self) -> String {
        match &*self.done.lock().unwrap() {
            Some(v) if v.is_empty() => String::new(),
            _ => format!(
                "\nПока пользователь говорил, Talking уже выполнил начало команды: {}. Не повторяй его.",
                self.task
            ),
        }
    }
}
pub fn forget(rt: &Runtime) {
    *rt.early.lock().unwrap() = None;
    *rt.ahead.lock().unwrap() = None
}
/// Opens a program from the beginning of a command that is still being spoken.
/// Without automatic mode this would interrupt the user with a question.
pub fn early(rt: &Core, task: &str) {
    let options = {
        let d = rt.lock();
        if d.guide || d.busy || d.ask.is_some() || !d.auto || rt.spaces.has_desktop() {
            return;
        }
        rt.stop.store(false, SeqCst);
        d.options.clone()
    };
    let early = Arc::new(Early {
        task: task.into(),
        done: Mutex::new(None),
    });
    *rt.early.lock().unwrap() = Some(early.clone());
    let rt = rt.clone();
    thread::spawn(move || {
        let _keep = rt.keep();
        let result = pc::quick(&rt, &early.task, &options);
        let text = result.ok().flatten().unwrap_or_default();
        if !text.is_empty() {
            rt.note(&text)
        }
        *early.done.lock().unwrap() = Some(text)
    });
}
type Reply = Result<(V, Vec<V>)>;
/// The type of a request, asked for before the phrase was certainly over.
pub struct Ahead {
    metrics: metrics::Metrics,
    model: String,
    prompt: String,
    stop: Flag,
    reply: Arc<Mutex<Option<Reply>>>,
}
impl Drop for Ahead {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst)
    }
}
impl Ahead {
    fn wait(self, rt: &Runtime) -> Option<V> {
        loop {
            if rt.stop.load(SeqCst) || rt.overruled() {
                return None;
            }
            if let Some(reply) = self.reply.lock().unwrap().take() {
                rt.lock().metrics.adopt(&self.metrics);
                let (v, talk) = reply.ok()?;
                let a = parse(s(&v, "answer")).ok()?;
                let mut d = rt.lock();
                d.talk = talk;
                d.usage = v["usage"].clone();
                drop(d);
                rt.sync();
                return Some(a);
            }
            thread::sleep(Duration::from_millis(10))
        }
    }
}
pub fn ahead(rt: &Core, task: &str, stray: bool) {
    let mut task = task.trim().to_owned();
    // Such commands do not need the model. Harness answers one request at a time.
    if rt.lock().guide
        || rt.spaces.has_desktop()
        || !rt.straight()
        || pc::known(&task)
        || local_question(&task).is_some()
        || rt.drawn() && draw::wipe(&task)
    {
        return;
    }
    if let Some(early) = &*rt.early.lock().unwrap() {
        task += &early.note()
    }
    let prompt = inquiry(rt, &task, true, stray, &[]);
    let (model, mut talk) = {
        let d = rt.lock();
        (s(&d.options, "model").to_owned(), d.talk.clone())
    };
    let metrics = metrics::Metrics::default().for_request("early");
    let new = Ahead {
        metrics: metrics.clone(),
        model: model.clone(),
        prompt: prompt.clone(),
        stop: Flag::default(),
        reply: Arc::default(),
    };
    let (stop, reply) = (new.stop.clone(), new.reply.clone());
    *rt.ahead.lock().unwrap() = Some(new);
    thread::spawn(move || {
        let v = direct::prompt(
            &model,
            &mut talk,
            &prompt,
            None,
            &stop,
            &|| false,
            None,
            &metrics,
        );
        *reply.lock().unwrap() = Some(v.map(|v| (v, talk)))
    });
}
fn inquiry(rt: &Runtime, task: &str, voice: bool, stray: bool, resolved: &[String]) -> String {
    let mut prompt = include_str!("../prompts/route.txt").to_owned();
    if voice {
        prompt += include_str!("../prompts/voice.txt")
    }
    if stray {
        prompt += include_str!("../prompts/chat.txt")
    }
    prompt += &rt.myself();
    prompt += lang::speech();
    prompt += &format!(
        " Уже уточнено {resolved:?}. Оцени только этот запрос: {}",
        json!(task)
    );
    prompt
}
pub(super) fn route(rt: &Runtime, task: &mut String, voice: bool) -> Result<V> {
    let mut resolved = vec![];
    let mut local = if voice { local_question(task) } else { None };
    loop {
        let stray = rt.lock().stray;
        let mut prompt = inquiry(rt, task, voice, stray, &resolved);
        let mut intent = local.take();
        if intent.is_none() {
            let ready = rt.ahead.lock().unwrap().take();
            let mut ready = ready
                .filter(|a| a.prompt == prompt && a.model == s(&rt.lock().options, "model"))
                .and_then(|a| a.wait(rt));
            for _ in 0..2 {
                let reply = match ready.take() {
                    Some(v) => Ok(v),
                    None => turn(rt, "route", &prompt, None, None),
                };
                match reply {
                    Ok(a)
                        if matches!(
                            s(&a, "action"),
                            "task" | "web" | "group" | "answer" | "talking" | "discord"
                        ) || voice && a["action"] == "clarify"
                            || stray && a["action"] == "ignore" =>
                    {
                        intent = Some(a);
                        break;
                    }
                    Err(e) if e.to_string() != FORMAT => return Err(e),
                    _ => prompt += " Верни ровно один JSON без пояснений.",
                }
            }
        }
        // An unclear type is not a reason to stop, the agent can switch later.
        let a = intent.unwrap_or_else(|| json!({"action":"task"}));
        if a["action"] != "clarify" {
            return Ok(a);
        }
        let frag = s(&a, "fragment");
        ensure!(
            resolved.len() < 3
                && !frag.trim().is_empty()
                && task.matches(frag).count() == 1
                && !resolved.iter().any(|x| x == frag),
            "Уточни команду целиком"
        );
        let choices = a["choices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .filter(|x| !x.is_empty() && x.chars().count() <= 64)
            .take(3)
            .map(str::to_owned)
            .collect();
        let reply = rt.ask(
            &format!(
                "{}\n«{frag}»",
                s(&a, "text").chars().take(280).collect::<String>()
            ),
            Some(choices),
            false,
        )?;
        *task = task.replacen(frag, &reply, 1);
        resolved.push(reply);
    }
}
/// How the work with Talking itself ends: with an answer, or in another tool.
enum After {
    Said(String),
    Go(String),
}
fn control(rt: &Core, task: &str) -> Result<After> {
    let mut tools = talking::tools();
    tools.as_array_mut().unwrap().retain(|v| {
        matches!(
            s(v, "name"),
            "status"
                | "update_settings"
                | "set_cursor"
                | "show_cursor"
                | "list_themes"
                | "read_theme"
                | "wear_theme"
                | "save_theme"
                | "list_sources"
                | "search_sources"
                | "read_source"
                | "edit_source"
                | "restore_source"
        )
    });
    let text = json!({"type":"object","properties":{"text":{"type":"string"}}});
    for name in ["files", "reveal"] {
        let list = tools.as_array_mut().unwrap();
        list.push(json!({"name":name,"inputSchema":text}))
    }
    // The memory of what works on sites and in programs.
    for (name, keys) in [
        ("list_lessons", ""),
        ("remember", "where how"),
        ("forget", "id"),
    ] {
        let list = tools.as_array_mut().unwrap();
        list.push(json!({"name":name,"arguments":keys}))
    }
    let mut result = rt.agent_status();
    let mut last = (V::Null, 0);
    let mut failed = 0;
    let mut task = task.to_owned();
    for step in 1..=350 {
        rt.idle()?;
        for note in rt.heed() {
            task += &format!("\nУточнение пользователя, оно важнее прежнего: {note}")
        }
        rt.lock().step = step;
        let prompt = format!(
            "{}{}{}{tools}\nЗапрос: {}\nРезультат MCP: {result}",
            lang::speech(),
            include_str!("../prompts/files.txt"),
            include_str!("../prompts/self.txt"),
            json!(task)
        );
        let a = match turn(rt, "control", &prompt, None, None) {
            Err(e) if e.is::<Cut>() => continue,
            r => r?,
        };
        rt.now(s(&a, "now"));
        if a["action"] == "done" {
            return Ok(After::Said(s(&a, "text").into()));
        }
        if a["action"] == "switch" && matches!(s(&a, "text"), "chrome" | "computer") {
            return Ok(After::Go(s(&a, "text").into()));
        }
        let name = s(&a, "tool");
        ensure!(
            a["action"] == "call" && tools.as_array().unwrap().iter().any(|v| v["name"] == name),
            "Недоступный инструмент"
        );
        // The same call again and again means that the model is lost.
        let same = json!([name, a["arguments"]]);
        last = if last.0 == same {
            (same, last.1 + 1)
        } else {
            (same, 0)
        };
        ensure!(last.1 < 3, "Не получается: {}", name);
        rt.note(format!("Talking MCP · {name}"));
        check(&rt.stop)?;
        // A wrong path or value is a reason to correct it, not to give up.
        result = match rt.tool(name, &a["arguments"], true) {
            Err(e) if ends(rt, &e) || failed >= 5 => return Err(e),
            Err(e) => {
                failed += 1;
                rt.note(format!("Не вышло, пробую иначе · {e:#}"));
                json!({"error":format!("{e:#}")})
            }
            Ok(v) => {
                failed = 0;
                v
            }
        };
    }
    bail!("Достигнут предел шагов")
}
pub(super) fn connect(rt: &Runtime, mode: &str) -> Result<()> {
    rt.approve(match mode{
        "computer"=>"Передать модели названия программ и заголовки окон всех мониторов?",
        "chrome"=>"Разрешить доступ к вкладкам личного Chrome, в том числе уже открытым? На страницах могут быть рабочие данные.",
        "window"=>"Передать модели текст выбранного окна?",
        _=>return Ok(())
    })
}
pub fn run(
    rt: &Core,
    mut task: String,
    voice: bool,
    mut mode: String,
    target: Option<pc::Target>,
    options: V,
) -> Result<String> {
    let unified = mode == "computer";
    ensure!(mode != "window" || target.is_some(), "Выбери окно");
    let early = rt.early.lock().unwrap().take().filter(|_| voice);
    if let Some(early) = &early {
        // The rest of the phrase added nothing.
        while pc::simple(&task).is_some_and(|v| Some(v) == pc::simple(&early.task)) {
            check(&rt.stop)?;
            match &*early.done.lock().unwrap() {
                Some(v) if v.is_empty() => break,
                Some(v) => return Ok(v.clone()),
                None => (),
            }
            thread::sleep(Duration::from_millis(20))
        }
    }
    if unified && !(voice && local_question(&task).is_some()) {
        let _keep = rt.keep();
        match pc::quick(rt, &task, &options) {
            Ok(Some(text)) => {
                if rt.lock().stray {
                    rt.accept(&task)
                }
                return Ok(text);
            }
            Ok(None) => (),
            Err(e) if ends(rt, &e) => return Err(e),
            // The model finds another way to open the program.
            Err(e) => rt.note(format!("{e:#}")),
        }
    }
    if let Some(early) = early {
        task += &early.note()
    }
    let mut turns = 0;
    let intent = loop {
        turns += 1;
        rt.note(format!(
            "Определяю тип запроса · {}",
            s(&rt.lock().options, "model")
        ));
        let intent = match route(rt, &mut task, voice) {
            Ok(v) => v,
            Err(e) => {
                rescue(rt, &mut task, e)?;
                continue;
            }
        };
        let notes = rt.heed();
        if notes.is_empty() {
            break intent;
        }
        // The request changed while its type was being decided.
        task += &format!("\nУточнение пользователя: {}", notes.join("\n"));
        if turns > 2 {
            break intent;
        }
    };
    if intent["action"] == "ignore" {
        return Err(Stray.into());
    }
    if rt.lock().stray {
        rt.accept(&task)
    }
    rt.now(s(&intent, "now"));
    match s(&intent, "action") {
        "answer" => return Ok(s(&intent, "text").into()),
        "group" | "talking" if !unified => bail!("Выбери «Мой компьютер»"),
        "group" => loop {
            let _keep = rt.keep();
            match pc::group(rt, &intent, &task) {
                Err(e) => rescue(rt, &mut task, e)?,
                r => return r,
            }
        },
        "talking" => loop {
            match control(rt, &task) {
                Err(e) => rescue(rt, &mut task, e)?,
                Ok(After::Said(text)) => return Ok(text),
                Ok(After::Go(to)) => {
                    mode = to;
                    break;
                }
            }
        },
        "web" | "discord" if unified => mode = "chrome".into(),
        _ => (),
    }
    connect(rt, &mode)?;
    let mut first = if unified {
        opening(&intent, &mode)
    } else {
        None
    };
    // A failure does not end the task. The user answers and the work goes on.
    let mut progress = progress::Progress::default();
    loop {
        match work(
            rt,
            &mut task,
            &mut mode,
            unified,
            &target,
            first.take(),
            &mut progress,
        ) {
            Err(e) if e.is::<progress::Halt>() => return Err(e),
            Err(e) => {
                rescue(rt, &mut task, e)?;
                progress.revised();
            }
            r => return r,
        }
    }
}
/// Only a stop and the user's refusal end the task without a question.
fn ends(rt: &Runtime, e: &anyhow::Error) -> bool {
    rt.stop.load(SeqCst) || e.is::<Denied>()
}
fn limited(e: &anyhow::Error) -> bool {
    let text = format!("{e:#}").to_lowercase();
    ["лимит", "limit", "429", "quota"]
        .iter()
        .any(|v| text.contains(v))
}
/// Asks the user what to do about a failure and adds the answer to the task.
fn rescue(rt: &Runtime, task: &mut String, e: anyhow::Error) -> Result<()> {
    const AGAIN: &str = "Попробовать ещё раз";
    const STOP: &str = "Остановить";
    const MODEL: &str = "Перейти на ";
    if ends(rt, &e) {
        return Err(e);
    }
    if e.is::<Cut>() {
        rt.idle()?;
        let notes = rt.heed();
        if !notes.is_empty() {
            *task += &format!("\nУточнение пользователя: {}", notes.join("\n"))
        }
        return Ok(());
    }
    let mut choices = vec![AGAIN.to_owned()];
    if limited(&e) {
        let current = rt.lock().options["model"].clone();
        choices.extend(
            MODELS
                .iter()
                .filter(|m| current != **m)
                .map(|m| format!("{MODEL}{m}")),
        )
    }
    choices.push(STOP.into());
    let reply = rt.help(
        &format!("Возникла проблема: {e:#}\nВыбери вариант или напиши, как поступить."),
        choices,
    )?;
    if reply == STOP {
        return Err(Denied.into());
    }
    if let Some(m) = reply.strip_prefix(MODEL).filter(|m| MODELS.contains(m)) {
        let mut next = rt.lock().options.clone();
        next["model"] = json!(m);
        rt.apply(next)?;
        return Ok(());
    }
    *task += &format!("\nВозникла проблема: {e:#}. Уже сделанное не повторяй.");
    if reply != AGAIN {
        *task += &format!(" Указание пользователя: {reply}")
    }
    Ok(())
}
/// What one round of the task has shown.
struct View {
    state: V,
    /// How the current tool is used.
    rules: &'static str,
    image: Option<String>,
    /// How long the actions took.
    acted: Duration,
}
/// The part of a task between two questions to the user about a failure.
struct Work<'a> {
    // A running series is dropped before the tools it uses.
    live: Option<Live>,
    pc: Option<pc::Computer>,
    desktop: Option<process::Desktop>,
    rt: &'a Core,
    task: &'a mut String,
    mode: &'a mut String,
    unified: bool,
    target: &'a Option<pc::Target>,
    options: V,
    /// The page of the task in Chrome.
    sid: String,
    step: u32,
    /// Where the task has been and what it was reminded of there.
    places: Vec<String>,
    shown: Vec<u64>,
    history: VecDeque<V>,
    acts: Vec<V>,
    faults: u32,
    progress: &'a mut progress::Progress,
    stamp: V,
    /// What the next state has to tell besides the view.
    carry: Option<(&'static str, V)>,
    fresh: bool,
    reminded: bool,
}
const STEPS: u32 = 350;
fn work(
    rt: &Core,
    task: &mut String,
    mode: &mut String,
    unified: bool,
    target: &Option<pc::Target>,
    first: Option<V>,
    progress: &mut progress::Progress,
) -> Result<String> {
    let (options, sid) = {
        let d = rt.lock();
        (d.options.clone(), d.chrome.clone())
    };
    if mode == "chrome" {
        pc::refresh(rt)?
    }
    Work {
        live: None,
        pc: None,
        desktop: None,
        rt,
        task,
        mode,
        unified,
        target,
        options,
        sid,
        step: 0,
        places: vec![],
        shown: vec![],
        history: VecDeque::new(),
        acts: vec![first.unwrap_or_else(look)],
        faults: 0,
        progress,
        stamp: V::Null,
        carry: None,
        fresh: true,
        reminded: false,
    }
    .run()
}
fn look() -> V {
    json!({"action":"inspect"})
}
impl Work<'_> {
    fn run(mut self) -> Result<String> {
        let rt = self.rt;
        let mut audit = progress::Audit::default();
        let mut served = None;
        for step in 1..=STEPS {
            self.step = step;
            check(&rt.stop)?;
            rt.idle()?;
            if rt.overruled() {
                // The prepared steps belong to the previous wording.
                self.acts = vec![look()]
            }
            if std::mem::take(&mut self.progress.waiting) {
                rt.note("Проверяю, изменился ли интерфейс");
                wait(rt, 1)?;
            }
            self.tune();
            let mut view = self.act()?;
            rt.lock().step = step;
            self.recall(&mut view.state);
            let executed: Option<Vec<V>> = served.take();
            audit.record(
                self.mode,
                executed.as_deref().unwrap_or(&self.acts),
                &mut view.state,
            );
            // Keep the initial failure even if verification times out or is cancelled.
            // Only action names and evidence types leave the planner.
            let record_from = {
                let mut d = rt.lock();
                if self.mode == "ubuntu" && view.state["pasteSaved"] == true {
                    if let Some(last) = d
                        .action_checks
                        .last_mut()
                        .filter(|v| v["mode"] == "ubuntu" && v["action"] == "type")
                    {
                        last["outcome"] = json!("verified");
                        last["evidence"] = json!("saved_text_readback");
                    }
                }
                let start = d.action_checks.len();
                if let Some(checks) = view.state["verification"]["steps"].as_array() {
                    for check in checks {
                        d.action_checks.push(json!({
                            "mode":self.mode, "action":check["action"],
                            "outcome":check["outcome"], "evidence":check["evidence"]
                        }));
                    }
                }
                start
            };
            if let Some(name) = audit.missing.clone() {
                ensure!(
                    !view.state["error"].is_string(),
                    progress::Halt(format!(
                        "Не удалось подтвердить результат. Ожидался элемент «{name}»"
                    ))
                );
                wait(rt, 1)?;
                self.acts = vec![look()];
                let previous = view.state["verification"].clone();
                view = self.act()?;
                self.recall(&mut view.state);
                audit.record(self.mode, &self.acts, &mut view.state);
                ensure!(
                    audit.missing.is_none() && !view.state["error"].is_string(),
                    progress::Halt(format!(
                        "Не удалось подтвердить результат. Ожидался элемент «{name}»"
                    ))
                );
                view.state["verification"] = previous;
                view.state["verification"]["outcome"] = json!("verified");
                view.state["verification"]["waiting_for"] = V::Null;
                if let Some(last) = view.state["verification"]["steps"]
                    .as_array_mut()
                    .and_then(|v| v.last_mut())
                {
                    last["outcome"] = json!("verified");
                    last["evidence"] = json!("new_label");
                    if let Some(entry) = rt.lock().action_checks[record_from..].last_mut() {
                        entry["outcome"] = last["outcome"].clone();
                        entry["evidence"] = last["evidence"].clone();
                    }
                }
            }
            self.progress.observed(&view.state);
            self.count(&view.state)?;
            let intro = self.brief(view.rules);
            rt.lock().trail = json!({
                "place": view.state["url"].as_str().unwrap_or(s(&view.state, "title")),
                "actions": self.history, "error": view.state["error"],
            });
            let thought = Instant::now();
            self.acts = self.think(&view, &intro)?;
            check(&rt.stop)?;
            rt.note(format!(
                "Шаг {step}/350 · {} · действие {:.1} с · модель {:.1} с",
                view.state["url"]
                    .as_str()
                    .unwrap_or(s(&view.state, "title")),
                view.acted.as_secs_f32(),
                thought.elapsed().as_secs_f32()
            ));
            if let Some(n) = self.live.as_ref().map(|v| v.run.done) {
                rt.note(format!("Шагов на лету: {n}"));
                for a in &self.acts {
                    remember(&mut self.history, a)
                }
                continue;
            }
            if self.acts[0]["action"] == "done" {
                if let Some(text) = self.finish() {
                    return Ok(text);
                }
                continue;
            }
            if step == STEPS {
                break;
            }
            if self.acts[0]["action"] == "ask" {
                self.ask()?;
                continue;
            }
            if rt.overruled() {
                self.acts = vec![look()];
                continue;
            }
            let past = self.history.clone();
            if self.unified
                && self.mode != "ubuntu"
                && matches!(s(&self.acts[0], "action"), "terminal" | "reveal")
                && !self.progress.allow(
                    self.mode,
                    &view.state,
                    &self.acts[0],
                    self.pc.as_ref().and_then(pc::Computer::identity),
                )?
            {
                self.acts = vec![look()];
                continue;
            }
            if self.serve(&view.state)? {
                served = Some(vec![self.acts[0].clone()]);
                remember(&mut self.history, &self.acts[0]);
                self.acts = vec![look()];
                continue;
            }
            let past: Vec<&V> = past.iter().collect();
            let (mode, pc) = (&*self.mode, self.pc.as_ref());
            // A read-back of each field is available before the next write.
            // Every other action needs a new observation before another decision.
            if let Some(i) = self.acts.iter().position(|a| a["action"] != "fill") {
                self.acts.truncate(i + 1);
            }
            risk::vet(rt, mode, &view.state, pc, &past, &mut self.acts)?;
            let mut accepted = 0;
            for a in &mut self.acts {
                if rt.overruled()
                    || !self.progress.allow(
                        mode,
                        &view.state,
                        a,
                        pc.and_then(pc::Computer::identity),
                    )?
                {
                    break;
                }
                consent(rt, mode, &view.state, pc, a)?;
                if mode != "chrome" {
                    remember(&mut self.history, a);
                }
                accepted += 1;
                // A submission may navigate or change the meaning of the next step.
                if self.progress.once || a["expect"].is_string() {
                    break;
                }
            }
            self.acts.truncate(accepted);
            if self.acts.is_empty() {
                self.acts.push(look())
            }
        }
        bail!("Достигнут предел в 350 шагов")
    }
    /// Settings may be changed in the middle of a task, and the rules that follow
    /// from them are told again.
    fn tune(&mut self) {
        let now = self.rt.lock().options.clone();
        if now != self.options {
            if let Some(pc) = &mut self.pc {
                pc.tune(&self.options, &now)
            }
            self.options = now;
            self.fresh = true
        }
    }
    /// Does the prepared steps and looks at what has come of them.
    fn act(&mut self) -> Result<View> {
        let (rt, acts) = (self.rt, &self.acts);
        let began = Instant::now();
        // Only around the actions: at other times the user may be opening a
        // program, and its window must come forward as usual.
        let mut spent = Duration::ZERO;
        let guard = match &mut self.live {
            Some(live) => {
                spent = live.spent;
                live._keep.take()
            }
            None if acts[0]["action"] != "inspect" => match self.pc.as_mut() {
                Some(pc) if !matches!(self.mode.as_str(), "chrome" | "ubuntu") => {
                    pc.prepare_input(rt, acts)
                }
                _ => rt.keep(),
            },
            None => None,
        };
        let mut image = None;
        let (mut state, rules) = match self.mode.as_str() {
            "chrome" => {
                let sid = &self.sid;
                rt.lock().web = true;
                // Validate and approve the entire plan together, but retain control
                // between writes. Only the extension can attest the old DOM is pinned.
                let mut state = V::Null;
                let mut completed = 0;
                for (i, a) in acts.iter().enumerate() {
                    rt.idle()?;
                    if rt.overruled() {
                        state = chrome_step(rt, sid, json!({"session":sid,"action":"inspect"}))?;
                        break;
                    }
                    let more = i + 1 < acts.len();
                    let mut q = json!({"session":sid,"action":a["action"],"id":a["id"],"text":s(a,"text"),"new":a["new"] == true,"real":a["real"] == true,"accept":a["accept"] == true});
                    if matches!(
                        s(a, "action"),
                        "click" | "fill" | "enter" | "right" | "hover" | "scroll" | "go"
                    ) {
                        q["expectedView"] = self.stamp.clone();
                        q["once"] = json!(self.progress.once || more);
                        q["more"] = json!(more);
                    }
                    if a["action"] != "inspect" {
                        remember(&mut self.history, a)
                    }
                    state = chrome_step(rt, sid, q)?;
                    if state["error"].is_string() {
                        break;
                    }
                    if a["action"] == "fill" && state["valueVerified"] != true {
                        if state["partial"] == true {
                            state =
                                chrome_step(rt, sid, json!({"session":sid,"action":"inspect"}))?;
                        }
                        state["error"] = json!("Поле не подтвердило ввод");
                        break;
                    }
                    completed += 1;
                    if !more || state["partial"] != true {
                        break;
                    }
                }
                state["completed_steps"] = json!(completed);
                self.stamp = state
                    .as_object_mut()
                    .and_then(|v| v.remove("viewStamp"))
                    .unwrap_or_default();
                (state, include_str!("../prompts/chrome.txt"))
            }
            "ubuntu" => {
                if self.desktop.is_none() {
                    self.desktop = Some(process::Desktop::new()?)
                }
                let desktop = self.desktop.as_mut().context("Нет действия")?;
                (
                    desktop.step(rt, &acts[0])?,
                    include_str!("../prompts/ubuntu.txt"),
                )
            }
            _ => {
                if self.pc.is_none() {
                    self.pc = Some(pc::Computer::new(
                        self.target.clone().filter(|_| !self.unified),
                        &self.options,
                    )?)
                }
                let engine = self.pc.as_mut().context("Нет действия")?;
                let done = match self.live.take() {
                    // Its steps have already run, only the view is needed.
                    Some(live) => engine.finish(rt, live.run),
                    None => engine.step(rt, acts),
                };
                let state = match done {
                    Err(e) => retry(rt, engine, e)?,
                    r => r?,
                };
                image = engine.image.take();
                (state, self.manual())
            }
        };
        check(&rt.stop)?;
        drop(guard);
        if image.is_some() {
            state["freshFrame"] = json!(true);
        }
        Ok(View {
            state,
            rules,
            image,
            acted: began.elapsed() + spent,
        })
    }
    /// How windows are worked with.
    fn manual(&self) -> &'static str {
        if self.unified {
            concat!(
                include_str!("../prompts/pc.txt"),
                include_str!("../prompts/hand.txt"),
                include_str!("../prompts/keys.txt")
            )
        } else if self.options["background"] == true {
            concat!(
                include_str!("../prompts/window.txt"),
                include_str!("../prompts/hand.txt")
            )
        } else {
            include_str!("../prompts/window.txt")
        }
    }
    /// Adds to the state what is waiting for it and what is known of this place.
    fn recall(&mut self, state: &mut V) {
        if let Some((key, value)) = self.carry.take() {
            state[key] = value
        }
        let place = match self.mode.as_str() {
            "chrome" => lessons::site(s(state, "url")),
            "ubuntu" => None,
            _ => self.pc.as_ref().and_then(|p| p.place()),
        };
        if let Some(place) = place {
            let known = lessons::about(&place, self.task);
            self.shown
                .extend(known.iter().filter_map(|v| v[0].as_u64()));
            if !known.is_empty() {
                state["lessons"] = json!(known)
            }
            state["place"] = json!(place);
            self.places.retain(|p| *p != place);
            self.places.push(place)
        }
    }
    /// Six failures in a row: the user decides instead of an endless loop.
    fn count(&mut self, state: &V) -> Result<()> {
        if state["error"].is_string() {
            self.faults += 1;
            (self.rt).note(format!("Не вышло, пробую иначе · {}", s(state, "error")));
            ensure!(self.faults < 6, "Не получается: {}", s(state, "error"))
        } else {
            self.faults = 0
        }
        Ok(())
    }
    fn other(&self) -> &'static str {
        if *self.mode == "chrome" {
            "computer"
        } else {
            "chrome"
        }
    }
    /// The rules for the model. Its session remembers them, so they are repeated
    /// only sometimes.
    fn brief(&mut self, rules: &str) -> String {
        let (mode, options) = (&*self.mode, &self.options);
        let swapped = self.rt.lock().options["model"] != options["model"];
        if !std::mem::take(&mut self.fresh) && !swapped && !self.step.is_multiple_of(12) {
            return "Продолжай по тем же правилам, ответ строго один JSON.".into();
        }
        let mut limits = policy::rules(options, mode);
        if self.unified {
            let other = self.other();
            limits += &format!(
                r#"{} Сейчас {mode}. Для перехода к другому инструменту верни {{"action":"switch","text":"{other}"}}. Для сайтов используй Chrome, для Windows computer. Не переноси данные между приложениями без запроса. "#,
                include_str!("../prompts/files.txt")
            );
            limits += if options["no_launch"] == true {
                " Терминал запрещён в настройках, не вызывай его. "
            } else if sandbox::ready() {
                include_str!("../prompts/terminal.txt")
            } else {
                " Терминала для команд Windows сейчас нет. Если без него задачу не сделать, скажи пользователю, что его можно включить в разделе «Подключения», «Терминал агента». "
            }
        }
        let batch = if mode == "ubuntu" {
            ""
        } else {
            include_str!("../prompts/batch.txt")
        };
        format!("Ты управляешь одним интерфейсом. Не вызывай инструменты Harness. Ответ строго один JSON с action, id и text. Добавляй в него первым полем now: общая фраза для пользователя, чем ты сейчас занят, 2–4 слова от первого лица, например \"Ищу песню в Spotify\". Без кнопок, id и технических слов, меняй её только при новом этапе. Действия: {rules}{batch}{} {limits}{} Выполняй только текущую задачу, не повторяй сделанное. Бери id только из текущего состояния. Когда после нажатия, ввода, прокрутки, наведения, перетаскивания или запуска ожидается новая подпись, укажи её точный текст в expect. В Ubuntu это одно слово OCR. verification.steps[].evidence подтверждает только указанное наблюдение. Код выхода 0 не подтверждает внешний эффект. verification.observed означает изменение, unconfirmed — нет доказательства. Не выдавай их за подтверждение и не повторяй запись вслепую.",include_str!("../prompts/end.txt"),lang::speech())
    }
    /// Asks the model for the next steps. A series in Windows runs while it is
    /// still being written and stays in `live`.
    fn think(&mut self, view: &View, intro: &str) -> Result<Vec<V>> {
        let (rt, state) = (self.rt, &view.state);
        let mut hint = String::new();
        let mut attempt = 0;
        loop {
            for note in rt.heed() {
                self.progress.revised();
                *self.task += &format!("\nУточнение пользователя, оно важнее прежнего: {note}")
            }
            let (task, history) = (&*self.task, json!(self.history));
            let prompt = format!(
                "{intro}{hint} Задача: {task}\nШаг {}/350\nПоследние действия: {history}\nСостояние: {state}",
                self.step
            );
            // The first error of a running series: a mistake of the model before
            // anything ran, or a reason to end the task.
            let mut wrong = None;
            let mut broken = None;
            let mut early = |head: &V, raw: &str| -> bool {
                // A ban works from the moment it is saved.
                let limits = rt.lock().options.clone();
                let a = match single(raw, self.mode, state, &limits) {
                    Err(e) if self.live.is_none() => {
                        wrong = Some(e);
                        return false;
                    }
                    a => a,
                };
                let result = (self.pc.as_mut().context("Нет действия")).and_then(|pc| {
                    fly(
                        rt,
                        pc,
                        &mut self.live,
                        self.progress,
                        self.mode,
                        state,
                        &self.history,
                        head,
                        a,
                    )
                });
                result.unwrap_or_else(|e| {
                    broken = Some(e);
                    false
                })
            };
            // Only Direct on Windows can run steps while the answer arrives.
            let engaged = matches!(self.mode.as_str(), "computer" | "window");
            let answer = turn(
                rt,
                "step",
                &prompt,
                view.image.as_ref(),
                engaged.then_some(&mut early as &mut series::Sink),
            );
            if let Some(e) = broken {
                return Err(e);
            }
            check(&rt.stop)?;
            if let Some(live) = &self.live {
                return Ok(live.acts.clone());
            }
            let refused = wrong.is_some();
            let answer = match wrong {
                Some(e) => Err(e),
                None => answer,
            };
            rt.idle()?;
            if rt.overruled() || answer.as_ref().is_err_and(|e| e.is::<Cut>()) {
                rt.note("Учитываю уточнение");
                // A correction may refer to a different window or a replaced page.
                return Ok(vec![look()]);
            }
            let answer = match answer {
                Err(e) if !refused && e.to_string() != FORMAT => return Err(e),
                v => v,
            };
            if let Ok(v) = &answer {
                rt.now(s(v, "now"))
            }
            match answer.and_then(|v| self.accept(&v, state)) {
                Err(e) if attempt < 5 && !e.to_string().contains("запрещено действие") =>
                {
                    attempt += 1;
                    rt.note("Уточняю ответ без повтора действия");
                    hint = format!(
                        " Прошлый ответ не выполнялся. {e}. Верни один разрешённый JSON или done."
                    )
                }
                r => return r,
            }
        }
    }
    /// The steps of a whole answer, checked against the view and the rules.
    fn accept(&mut self, answer: &V, state: &V) -> Result<Vec<V>> {
        let mut list = steps(answer, self.mode)?;
        bind(&mut list, self.mode, state)?;
        let limits = self.rt.lock().options.clone();
        for a in &list {
            policy::allowed(&limits, self.mode, a, state)?
        }
        if self.mode == "chrome"
            && !self.reminded
            && list[0]["action"] == "done"
            && silent(self.task, state)
        {
            self.reminded = true;
            bail!("Пользователь просил включить, а звука нет. Нажми воспроизведение у нужного результата. Если это не про звук или его нельзя включить, скажи об этом честно")
        }
        Ok(list)
    }
    /// The result, unless the user has added something at the last moment.
    fn finish(&mut self) -> Option<String> {
        let (rt, done) = (self.rt, &self.acts[0]);
        let late = rt.heed();
        if !late.is_empty() {
            self.progress.revised();
            *self.task += &format!("\nУточнение пользователя: {}", late.join("\n"));
            self.acts = vec![look()];
            return None;
        }
        if !self.progress.needs_review() {
            lessons::take(rt, done, &self.places, &self.shown);
        }
        rt.note(format!("Задача завершена · шагов {}", self.step));
        Some(s(done, "text").into())
    }
    /// The question of the agent itself.
    fn ask(&mut self) -> Result<()> {
        let text = s(&self.acts[0], "text")
            .chars()
            .take(500)
            .collect::<String>();
        let choices = self.acts[0]["choices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .filter(|x| !x.trim().is_empty() && x.chars().count() <= 64)
            .take(3)
            .map(str::to_owned)
            .collect();
        let reply = self.rt.help(&text, choices)?;
        self.progress.revised();
        *self.task += &format!("\nТвой вопрос: {text}\nОтвет пользователя: {reply}");
        self.acts = vec![look()];
        Ok(())
    }
    /// What Talking does itself, without the current page or window: files, the
    /// terminal, its cursor and the change of the tool. False for the other steps.
    fn serve(&mut self, state: &V) -> Result<bool> {
        let rt = self.rt;
        let step = self.acts[0].clone();
        let (op, text) = (s(&step, "action"), s(&step, "text"));
        let own = self.unified && *self.mode != "ubuntu";
        let leaves = match op {
            "files" | "reveal" => true,
            "switch" => text == "computer",
            "terminal" => *self.mode != "ubuntu",
            _ => false,
        };
        if self.unified && leaves && !rt.cross(s(state, "url"))? {
            self.carry = Some(("error", json!("Пользователь не разрешил этой задаче работать с файлами и программами компьютера. Не проси снова: сделай что можно на сайтах или заверши и честно скажи, что осталось")));
            return Ok(true);
        }
        let done = match op {
            "terminal" if own => sandbox::step(rt, &step).map(|v| {
                // The output is seen once, so what matters stays in the task.
                let first: String = text.chars().take(120).collect();
                *self.task += &format!("\nВ терминале выполнено «{first}», код {}", v["code"]);
                ("terminal", v)
            }),
            "files" | "reveal" if self.unified => {
                let found = if op == "files" {
                    files::look(rt, text)
                } else {
                    files::reveal(rt, text)
                };
                found.map(|v| {
                    // The state is soon forgotten, but the paths are needed later.
                    let paths = v["found"].as_array().into_iter().flatten().take(3);
                    let paths: Vec<_> = paths.filter_map(|f| f[0].as_str()).collect();
                    if !paths.is_empty() {
                        *self.task +=
                            &format!("\nНайдено на компьютере по «{text}»: {}", paths.join(", "))
                    }
                    ("files", v)
                })
            }
            "cursor" => {
                let a = json!({"source":step["text"],"set":step["set"]});
                let obtain = |link: &str| pc::bring(rt, &self.sid, link);
                match rt.set_cursor(&a, &obtain) {
                    Ok(v) => Ok((
                        "note",
                        json!({"cursor":"Курсор Talking установлен","applied":v["applied"],"installed":v["installed"]}),
                    )),
                    Err(e) if ends(rt, &e) => Err(e),
                    Err(e) => Ok(("error", json!(format!("Курсор не установлен. {e:#}")))),
                }
            }
            "switch" => {
                self.switch(text)?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.carry = Some(match done {
            Ok(v) => v,
            Err(e) if ends(rt, &e) => return Err(e),
            Err(e) => ("error", json!(format!("{e:#}"))),
        });
        Ok(true)
    }
    fn switch(&mut self, to: &str) -> Result<()> {
        let (rt, other) = (self.rt, self.other());
        ensure!(self.unified && to == other, "Переключение недоступно");
        // The question about leaving Chrome has just been about the same thing.
        if other == "chrome" || rt.lock().crossed != Some(true) {
            connect(rt, other)?
        }
        if other == "chrome" {
            pc::refresh(rt)?
        }
        *self.mode = other.into();
        self.pc = None;
        self.fresh = true;
        Ok(())
    }
}
/// Runs one step of a series that the model is still writing. False ends the
/// series: the rest needs a new view.
#[allow(clippy::too_many_arguments)]
fn fly(
    rt: &Core,
    pc: &mut pc::Computer,
    live: &mut Option<Live>,
    progress: &mut progress::Progress,
    mode: &str,
    state: &V,
    history: &VecDeque<V>,
    head: &V,
    a: Result<V>,
) -> Result<bool> {
    if live.is_some() && progress.once {
        return Ok(false);
    }
    if live.is_none() {
        rt.now(s(head, "now"));
        *live = Some(Live {
            run: pc.begin(true)?,
            acts: vec![],
            spent: Duration::ZERO,
            _keep: rt.keep(),
        })
    }
    let live = live.as_mut().context("Нет действия")?;
    let begin = Instant::now();
    let result = (|| {
        let mut a = match a {
            Ok(a) => a,
            Err(e) => {
                live.run.fault = Some(format!("{e:#}"));
                return Ok(false);
            }
        };
        let past: Vec<&V> = history.iter().chain(&live.acts).collect();
        risk::vet(
            rt,
            mode,
            state,
            Some(pc),
            &past,
            std::slice::from_mut(&mut a),
        )?;
        if rt.overruled() || !progress.allow(mode, state, &a, pc.identity())? {
            return Ok(false);
        }
        consent(rt, mode, state, Some(pc), &mut a)?;
        if pc::pointing(s(&a, "action")) || matches!(s(&a, "action"), "key" | "type") {
            live._keep.take();
            live._keep = pc.prepare_input(rt, std::slice::from_ref(&a));
        }
        let go = pc.advance(rt, &mut live.run, &a)?;
        if go || live.run.fault.is_some() {
            live.acts.push(a)
        }
        Ok(go && live.acts.last().is_some_and(|a| a["action"] == "fill"))
    })();
    live.spent += begin.elapsed();
    result
}
pub(crate) fn isolated(
    purpose: &'static str,
    rt: &Runtime,
    prompt: &str,
    stop: &AtomicBool,
    model: &str,
) -> Result<V> {
    contextual(purpose, rt, prompt, stop, model, None)
}
pub(crate) fn contextual(
    purpose: &'static str,
    rt: &Runtime,
    prompt: &str,
    stop: &AtomicBool,
    model: &str,
    image: Option<&String>,
) -> Result<V> {
    if image.is_some() {
        ensure!(
            rt.lock().options["no_image"] != true,
            "Screenshots disabled"
        );
    }
    ensure!(rt.lock().options["model"] == model, "Model changed");
    let metrics = metrics::Metrics::default().for_request(purpose);

    check(stop)?;
    let reply = if rt.straight() {
        direct::prompt(
            model,
            &mut vec![],
            prompt,
            image,
            stop,
            &|| false,
            None,
            &metrics,
        )?
    } else {
        acp::Client::open(model, &V::Null, stop)?.prompt(
            prompt,
            image,
            stop,
            &|| false,
            &metrics,
        )?
    };
    check(stop)?;
    let value = agent::parse(s(&reply, "answer"))?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_object() {
        // Answers to side questions have no action of their own.
        assert_eq!(object(r#"{"keep":[1]}"#).unwrap()["keep"][0], 1);
        assert!(parse(r#"{"keep":[1]}"#).is_err());
        for raw in ["", "[1]", "3", r#"{"a":1} {"b":2}"#, r#"{"a":1,"a":2}"#] {
            assert!(object(raw).is_err(), "{raw}")
        }
        assert!(parse(r#"{"action":"done","text":""}"#).is_err());
    }
    #[test]
    fn dead_page_is_not_a_question() {
        let state = seen(json!({"controls":[],"problem":"Страница зависла"}));
        assert_eq!(state["error"], "Страница зависла");
        assert!(seen(json!({"controls":[]}))["error"].is_null());
        let state = blind("Страница не ответила.").unwrap();
        assert_eq!(state["error"], "Страница не ответила.");
        assert!(blind("Связь с Chrome прервана").is_none());
        assert!(blind("Проверь расширение Talking в Chrome").is_none());
    }
    #[test]
    fn ambiguous() {
        for raw in [
            r#"{"action":"click","action":"click"}"#,
            r#"{"action":"click"}{}"#,
            r#"{"action":"done"}"#,
            r#"{"action":"call","arguments":{"a":1,"a":2}}"#,
        ] {
            assert!(parse(raw).is_err())
        }
        assert!(parse(r#"{"action":"done","text":"ok"}}"#).is_ok());
    }
    #[test]
    fn clarify() {
        assert!(local_question("открой Excel в Windows").is_some());
        assert!(local_question("формула Excel в Windows").is_none())
    }
    #[test]
    fn series() {
        let a = json!({"action":"batch","steps":[{"action":"fill","id":1,"text":"a","confirmed":true},{"action":"click","id":2}]});
        let list = steps(&a, "computer").unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].get("confirmed").is_none());
        for bad in [
            json!({"action":"batch","steps":[]}),
            json!({"action":"batch","steps":[{"action":"launch","id":1}]}),
        ] {
            assert!(steps(&bad, "computer").is_err())
        }
        assert!(steps(&a, "ubuntu").is_err());
    }
    /// A song that was only found is not turned on.
    #[test]
    fn songs() {
        let page =
            |media: V| json!({"url":"https://open.spotify.com/search","title":"","media":media});
        let on = || page(json!({"playing":true}));
        let off = || page(json!({"playing":false}));
        assert!(silent("Включи овердоз тёмный принц", &off()));
        assert!(silent("включи песню овердоз", &page(V::Null)));
        assert!(silent("Play some music", &off()));
        assert!(!silent("Включи овердоз тёмный принц", &on()));
        assert!(!silent("Найди песню овердоз", &off()));
        let site = json!({"url":"http://127.0.0.1:3080/","title":""});
        assert!(!silent("Включи тёмную тему", &site));
    }
    /// Every step of a running series is checked on its own.
    #[test]
    fn one_by_one() {
        let state = json!({"title":"x","controls":[[7,"Button","OK",["click"]]]});
        let free = json!({});
        let check = |raw: &str, options: &V| single(raw, "computer", &state, options);
        let a = check(r#"{"action":"click","id":"7","confirmed":true}"#, &free).unwrap();
        assert_eq!(a, json!({"action":"click","id":7}));
        for bad in [
            r#"{"action":"click","id":8}"#,
            r#"{"action":"click","id":7,"id":8}"#,
            r#"{"action":"launch","id":7}"#,
            r#"{"action":"done","text":"x"}"#,
        ] {
            assert!(check(bad, &free).is_err(), "{bad}")
        }
        let strict = json!({"no_send":true});
        assert!(check(r#"{"action":"click","id":7,"effects":["send"]}"#, &strict).is_err());
        assert!(check(r#"{"action":"click","id":7}"#, &strict).is_err());
        assert!(check(r#"{"action":"click","id":7,"effects":[]}"#, &strict).is_ok());
    }
    #[test]
    fn retries() {
        assert!(!passing(&Cut.into()) && pictures(&anyhow::anyhow!("400 image input")));
        for (text, expected) in [
            ("Harness не отвечает", true),
            ("Harness завершил работу · ", true),
            (FORMAT, false),
            ("Лимит MiMo Free исчерпан. Выбери другую модель.", false),
            ("Harness · 429 Too Many Requests", false),
        ] {
            assert_eq!(passing(&anyhow::anyhow!(text)), expected, "{text}")
        }
    }
    #[test]
    fn missing_element() {
        let state = json!({"controls":[[3,"INPUT Что хочешь включить?"],[4,"BUTTON Поиск"]]});
        let run = |list: V| {
            let mut list = list.as_array().unwrap().clone();
            bind(&mut list, "chrome", &state).map(|_| list)
        };
        // Enter without an id uses the field that was just filled.
        let list = run(json!([{"action":"fill","id":3,"text":"a"},{"action":"enter"}])).unwrap();
        assert_eq!(list[1]["id"], 3);
        // The valid beginning runs, the rest waits for a new view.
        let list = run(json!([{"action":"fill","id":"3"},{"action":"click","id":99}])).unwrap();
        assert_eq!((list.len(), &list[0]["id"]), (1, &json!(3)));
        assert!(run(json!([{"action":"click","id":99}])).is_err());
        assert!(run(json!([{"action":"launch","text":"x"}])).is_err());
        assert!(run(json!([{"action":"done","text":"x"}])).is_ok());
    }
    #[test]
    fn menu_needs_a_fresh_view() {
        for mode in ["window", "chrome"] {
            let menu = json!({"action":"click","id":1});
            let item = json!({"action":"click","id":2});
            let closed = json!({"controls":[[1,"BUTTON Menu"]]});
            let mut steps = vec![menu.clone(), item.clone()];
            bind(&mut steps, mode, &closed).unwrap();
            assert_eq!(steps, [menu]);
            let mut pending = vec![item];
            assert!(bind(&mut pending, mode, &closed).is_err());
            let open = json!({"controls":[[1,"BUTTON Menu"],[2,"BUTTON Preferences"]]});
            bind(&mut pending, mode, &open).unwrap();
            assert!(bind(&mut pending, mode, &closed).is_err());
        }
    }
    #[test]
    fn first_step() {
        let web = json!({"next":{"action":"open","text":"https://example.com"}});
        assert_eq!(opening(&web, "chrome").unwrap()["action"], "open");
        assert!(opening(&web, "computer").is_none());
        for next in [
            json!({"action":"open","text":"file:///c:/"}),
            json!({"action":"click","id":1}),
            V::Null,
        ] {
            assert!(opening(&json!({"next":next}), "chrome").is_none())
        }
    }
}
