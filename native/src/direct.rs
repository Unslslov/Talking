//! A straight connection to the model. It needs neither WSL nor Harness.
use super::*;
use keys::{Access, Kind};
use std::io::{BufRead, BufReader};
use ureq::tls::{RootCerts, TlsConfig};
/// The address, the name of the model there and the key.
fn endpoint(model: &str) -> Result<(Access, String)> {
    #[cfg(test)]
    if model == "Qwen2.5-1.5B-Instruct" {
        return Ok((
            Access {
                base: "http://127.0.0.1:18766/v1".into(),
                key: "local".into(),
                kind: Kind::Plain,
            },
            model.into(),
        ));
    }
    if let Some((service, id)) = keys::custom(model) {
        return Ok((service.access()?, id.into()));
    }
    let id = match MODELS.iter().position(|v| *v == model) {
        Some(0) => "deepseek-v4.1-flash",
        Some(1) => "mimo-v2.6-flash-free",
        Some(2) => "mimo-v2.6-flash",
        _ => bail!("Неизвестная модель"),
    };
    let free = model == MODELS[1];
    let mut access = if keys::ready() {
        keys::SERVICES[0].access()?
    } else {
        // The free model of OpenCode Zen works without an account, as in Harness.
        ensure!(
            free,
            "Для прямого подключения сохрани ключ OpenCode в разделе «Подключения»"
        );
        Access {
            base: String::new(),
            key: "public".into(),
            kind: Kind::Zen,
        }
    };
    if free {
        access.base = "https://opencode.ai/zen/v1".into()
    }
    Ok((access, id.into()))
}
/// Old screens are useless and slow, so only the text around them is kept.
fn shorten(prompt: &str) -> String {
    match prompt.split_once("\nСостояние: ") {
        Some((head, _)) => format!("{head}\nСостояние: (устарело)"),
        _ => prompt.into(),
    }
}
/// Whether the text already holds one complete JSON object.
fn complete(text: &str) -> bool {
    let t = text.trim_start().trim_start_matches("```json").trim_start();
    t.starts_with('{')
        && serde_json::Deserializer::from_str(t)
            .into_iter::<V>()
            .next()
            .is_some_and(|v| v.is_ok())
}
enum Event {
    Text(String),
    Usage(u64),
    End,
    Fail(u16, String),
}
#[allow(deprecated)]
pub fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::WebPki)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(!cfg!(test))
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(150)))
            .build()
            .into()
    })
}
/// Downloads a small file. The key is never sent here.
pub fn fetch(url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut response = agent()
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Talking",
        )
        .call()
        .context("Файл не скачался")?;
    let status = response.status().as_u16();
    ensure!(status == 200, "Сайт не отдал файл, ошибка {status}");
    response
        .body_mut()
        .with_config()
        .limit(limit as u64)
        .read_to_vec()
        .with_context(|| format!("Файл не скачался или больше {} МБ", limit >> 20))
}
/// A large file from byte `from`. There is no limit for the whole time, only
/// for silence of the server.
pub fn download(url: &str, from: u64) -> Result<ureq::http::Response<ureq::Body>> {
    let mut request = agent()
        .get(url)
        .config()
        .timeout_global(None)
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .header("User-Agent", "Talking");
    if from > 0 {
        request = request.header("Range", &format!("bytes={from}-"))
    }
    let response = request.call().context("Файл не скачался")?;
    let status = response.status().as_u16();
    ensure!(
        matches!(status, 200 | 206),
        "Сайт не отдал файл, ошибка {status}"
    );
    Ok(response)
}
/// Adds the key in the form that the service expects. A redirect is not
/// followed, so the key never leaves the address it was given for.
pub fn sign<T>(
    request: ureq::RequestBuilder<T>,
    url: &str,
    to: &Access,
) -> ureq::RequestBuilder<T> {
    let near = keys::near(url);
    let config = request
        .config()
        .max_redirects(0)
        .max_redirects_will_error(false);
    let mut request = if near {
        // A proxy of the system does not know servers of the home network.
        config.https_only(false).proxy(None).build()
    } else {
        config.build()
    };
    if to.key.is_empty() {
        return request;
    }
    if to.kind != Kind::Claude {
        request = request.header("Authorization", &format!("Bearer {}", to.key))
    }
    if matches!(to.kind, Kind::Claude | Kind::Zen) {
        request = request
            .header("x-api-key", &to.key)
            .header("anthropic-version", "2023-06-01")
    }
    request
}
/// The service has said that the key is wrong.
#[derive(Debug)]
pub struct Refused(String);
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Refused {}
/// The list of models of a service.
pub fn catalog(to: &Access) -> Result<V> {
    let url = match to.kind {
        Kind::Claude => format!("{}/models?limit=1000", to.base),
        _ => format!("{}/models", to.base),
    };
    let mut response = sign(agent().get(&url), &url, to)
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(20_000_000)
        .read_to_string()?;
    if status != 200 {
        let why = failure(status, &reason(&text));
        // Google answers 400 to a wrong key.
        let key = text.to_lowercase().contains("api key");
        if matches!(status, 401 | 403) || status == 400 && key {
            return Err(Refused(why).into());
        }
        bail!(why)
    }
    Ok(serde_json::from_str(&text)?)
}
/// The words of the server without the JSON around them.
fn reason(text: &str) -> String {
    let v: V = serde_json::from_str(text).unwrap_or(V::Null);
    let v = if v.is_array() { &v[0] } else { &v };
    let found = v["error"]["message"]
        .as_str()
        .or_else(|| v["message"].as_str())
        .or_else(|| v["error"].as_str());
    found.unwrap_or(text).trim().chars().take(400).collect()
}
fn failure(status: u16, why: &str) -> String {
    match status {
        401 => "Сервер не принял ключ. Проверь его в разделе «Подключения»".into(),
        403 => format!("Сервер отказал в доступе · {why}"),
        429 => format!("Лимит модели исчерпан · {why}"),
        0 => format!("Нет связи с моделью · {why}"),
        n => format!("Модель ответила ошибкой {n} · {why}"),
    }
}
fn listen(
    url: &str,
    to: &Access,
    body: &V,
    tx: &mpsc::Sender<Event>,
    record: impl Fn(u64),
) -> Result<()> {
    let mut response = sign(agent().post(url), url, to)
        .header("Content-Type", "application/json")
        .send(serde_json::to_string(body)?)?;
    let status = response.status().as_u16();
    if status != 200 {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        let _ = tx.send(Event::Fail(status, reason(&text)));
        return Ok(());
    }
    for line in BufReader::new(response.body_mut().as_reader()).lines() {
        let line = line?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            break;
        }
        let v: V = serde_json::from_str(data).unwrap_or(V::Null);
        if let Some(n) = v["usage"]["total_tokens"].as_u64() {
            record(n);
            let _ = tx.send(Event::Usage(n));
        }
        let part = &v["choices"][0]["delta"]["content"];
        if let Some(t) = part.as_str().or_else(|| v["delta"]["text"].as_str()) {
            // A closed channel means the answer is no longer needed.
            if tx.send(Event::Text(t.into())).is_err() {
                return Ok(());
            }
        }
    }
    let _ = tx.send(Event::End);
    Ok(())
}
/// Options that a model has refused once are not sent to it again.
static REFUSED: Mutex<Vec<(String, &str)>> = Mutex::new(vec![]);
/// Not every model knows these, and the answer is possible without them.
const EXTRAS: [&str; 5] = [
    "thinking",
    "reasoning_effort",
    "reasoning",
    "temperature",
    "stream_options",
];
/// Models that answer through /messages instead of /chat/completions.
static OTHER: Mutex<Vec<String>> = Mutex::new(vec![]);
#[allow(clippy::too_many_arguments)]
pub fn prompt(
    model: &str,
    talk: &mut Vec<V>,
    text: &str,
    image: Option<&String>,
    stop: &AtomicBool,
    cut: &dyn Fn() -> bool,
    sink: Option<&mut series::Sink>,
    metrics: &metrics::Metrics,
) -> Result<V> {
    let (to, name) = endpoint(model)?;
    exchange(&to, &name, talk, text, image, stop, cut, sink, metrics)
}
#[allow(clippy::too_many_arguments)]
fn exchange(
    to: &Access,
    name: &str,
    talk: &mut Vec<V>,
    text: &str,
    image: Option<&String>,
    stop: &AtomicBool,
    cut: &dyn Fn() -> bool,
    mut sink: Option<&mut series::Sink>,
    metrics: &metrics::Metrics,
) -> Result<V> {
    let id = format!("{} {name}", to.base);
    loop {
        let other = to.kind == Kind::Claude || OTHER.lock().unwrap().contains(&id);
        let content = match image {
            Some(png) if other => {
                json!([{"type":"text","text":text},{"type":"image","source":{"type":"base64","media_type":"image/png","data":png}}])
            }
            Some(png) => {
                json!([{"type":"text","text":text},{"type":"image_url","image_url":{"url":format!("data:image/png;base64,{png}")}}])
            }
            None => json!(text),
        };
        let mut messages = talk.clone();
        messages.push(json!({"role":"user","content":content}));
        let mut body = if other {
            json!({"model":name,"messages":messages,"stream":true,"max_tokens":8000})
        } else {
            json!({"model":name,"messages":messages,"stream":true,"stream_options":{"include_usage":true},"temperature":0})
        };
        let url = format!(
            "{}/{}",
            to.base,
            if other {
                "messages"
            } else {
                "chat/completions"
            }
        );
        let mut retry = false;
        // Long reasoning is the main delay for short steps.
        match to.kind {
            _ if other => (),
            Kind::Zen | Kind::Thinking => body["thinking"] = json!({"type":"disabled"}),
            Kind::Effort => body["reasoning_effort"] = json!("low"),
            Kind::Router => body["reasoning"] = json!({"effort":"low"}),
            Kind::Plain | Kind::Claude => (),
        }
        for (model, option) in REFUSED.lock().unwrap().iter() {
            if *model == id {
                body.as_object_mut().unwrap().remove(*option);
            }
        }
        let refused = |why: &str| {
            let why = why.to_lowercase();
            EXTRAS
                .into_iter()
                .find(|v| !body[*v].is_null() && why.contains(v))
        };
        let (tx, rx) = mpsc::channel();
        let attempt = metrics.begin("direct", image.is_some());
        let record = attempt.reader();
        let (u, k, b) = (url, to.clone(), body.clone());
        thread::spawn(move || {
            if let Err(e) = listen(&u, &k, &b, &tx, record) {
                let _ = tx.send(Event::Fail(0, e.to_string()));
            }
        });
        let mut answer = series::Series::default();
        let mut used = 0;
        loop {
            check(stop)?;
            if cut() {
                // The steps that already ran must reach the history.
                if answer.ran() {
                    break;
                }
                return Err(Cut.into());
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::Text(t)) => {
                    if !t.is_empty() {
                        attempt.first();
                    }
                    // The network thread keeps reading while a step runs here.
                    let more = match &mut sink {
                        Some(sink) => answer.feed(&t, *sink),
                        None => {
                            answer.push(&t);
                            true
                        }
                    };
                    if !more || t.contains('}') && complete(answer.text()) {
                        break;
                    }
                }
                Ok(Event::Usage(n)) => used = n,
                Ok(Event::End) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                // A request is never repeated after its first steps have run.
                Ok(Event::Fail(..)) if answer.ran() => break,
                Ok(Event::Fail(400 | 422, why)) if refused(&why).is_some() => {
                    REFUSED
                        .lock()
                        .unwrap()
                        .push((id.clone(), refused(&why).unwrap()));
                    retry = true;
                    break;
                }
                // Some models of the catalog speak only the second protocol.
                Ok(Event::Fail(400 | 404 | 405 | 415 | 422, why))
                    if !other
                        && to.kind == Kind::Zen
                        && !models::BUILT_IN.contains(&name)
                        && !(image.is_some() && why.to_lowercase().contains("image")) =>
                {
                    OTHER.lock().unwrap().push(id.clone());
                    retry = true;
                    break;
                }
                Ok(Event::Fail(status, why)) => bail!(failure(status, &why)),
                _ => (),
            }
        }
        if retry {
            continue;
        }
        let answer = answer.answer();
        ensure!(!answer.trim().is_empty(), "Пустой ответ модели");
        talk.push(json!({"role":"user","content":shorten(text)}));
        talk.push(json!({"role":"assistant","content":answer}));
        // The rules are repeated at least every 12 steps, so they always stay inside.
        if talk.len() > 28 {
            talk.drain(..talk.len() - 28);
        }
        if used == 0 {
            used = body.to_string().chars().count().min(3_000_000) as u64 / 3
        }
        // The window is known only for models of OpenCode.
        let size = if to.kind == Kind::Zen { 1_000_000 } else { 0 };
        return Ok(json!({"answer":answer,"usage":{"used":used,"size":size}}));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    fn zen(url: &str) -> Access {
        Access {
            base: url.into(),
            key: "test-key".into(),
            kind: Kind::Zen,
        }
    }
    fn read(c: &mut std::net::TcpStream) -> V {
        let mut data = vec![];
        let mut b = [0; 4096];
        loop {
            let n = c.read(&mut b).unwrap();
            data.extend(&b[..n]);
            let text = String::from_utf8_lossy(&data).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let size: usize = head
                    .to_lowercase()
                    .split("content-length: ")
                    .nth(1)
                    .map_or(0, |v| v.lines().next().unwrap().trim().parse().unwrap());
                if body.len() >= size {
                    assert!(head.contains("Bearer test-key"));
                    return serde_json::from_str(body).unwrap();
                }
            }
            assert!(n > 0)
        }
    }
    #[test]
    fn usage_after_complete_json() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.local_addr().unwrap());
        let (ready, wait) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut c = server.accept().unwrap().0;
            read(&mut c);
            let line = json!({"choices":[{"delta":{"content":r#"{"action":"done"}"#}}]});
            write!(
                c,
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {line}\n\n"
            )
            .unwrap();
            c.flush().unwrap();
            // The caller already has the JSON, but the provider reports usage later.
            wait.recv_timeout(Duration::from_secs(3)).unwrap();
            let usage = json!({"usage":{"total_tokens":150}});
            write!(c, "data: {usage}\n\ndata: {usage}\n\ndata: [DONE]\n\n").unwrap();
        });
        let m = metrics::Metrics::default();
        exchange(
            &zen(&url),
            "m",
            &mut vec![],
            "x",
            None,
            &AtomicBool::new(false),
            &|| false,
            None,
            &m,
        )
        .unwrap();
        assert!(m.summary(Duration::ZERO)["tokens"].is_null());
        ready.send(()).unwrap();
        worker.join().unwrap();
        let start = Instant::now();
        while m.summary(Duration::ZERO)["tokens"].is_null()
            && start.elapsed() < Duration::from_secs(2)
        {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(m.summary(Duration::ZERO)["tokens"], 150);
    }
    #[test]
    fn stream() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.local_addr().unwrap());
        thread::spawn(move || {
            const OK: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
            // The first request is refused because of an unknown option.
            let mut c = server.accept().unwrap().0;
            assert!(read(&mut c)["thinking"].is_object());
            let why = "unknown field: thinking";
            write!(
                c,
                "HTTP/1.1 400 Bad\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{why}",
                why.len()
            )
            .unwrap();
            drop(c);
            let mut c = server.accept().unwrap().0;
            let q = read(&mut c);
            assert!(
                q["thinking"].is_null() && q["messages"][0]["content"][1]["image_url"].is_object()
            );
            write!(c, "{OK}").unwrap();
            for part in ["{\\\"action\\\":", "\\\"done\\\",\\\"text\\\":\\\"ok\\\"}"] {
                write!(
                    c,
                    "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{part}\"}}}}]}}\n\n"
                )
                .unwrap();
                c.flush().unwrap()
            }
            // The connection stays open. The finished JSON must be enough.
            let keep = c;
            let mut c = server.accept().unwrap().0;
            let q = read(&mut c);
            assert_eq!(
                q["messages"][0]["content"],
                "Правила\nСостояние: (устарело)"
            );
            write!(c, "{OK}").unwrap();
            c.flush().unwrap();
            thread::sleep(Duration::from_secs(5));
            drop(keep)
        });
        let stop = AtomicBool::new(false);
        let mut talk = vec![];
        let png = "AAAA".to_owned();
        let begin = Instant::now();
        let metrics = metrics::Metrics::default();
        let v = exchange(
            &zen(&url),
            "m",
            &mut talk,
            "Правила\nСостояние: {}",
            Some(&png),
            &stop,
            &|| false,
            None,
            &metrics,
        )
        .unwrap();
        assert_eq!(metrics.summary(Duration::ZERO)["sent"], 2);
        assert_eq!(v["answer"], r#"{"action":"done","text":"ok"}"#);
        assert_eq!(talk.len(), 2);
        // A correction from the user interrupts an answer at once.
        let since = Instant::now();
        let cut = || since.elapsed().as_millis() > 300;
        let e = exchange(
            &zen(&url),
            "m",
            &mut talk,
            "x",
            None,
            &stop,
            &cut,
            None,
            &Default::default(),
        )
        .unwrap_err();
        assert!(e.is::<Cut>());
        assert_eq!(talk.len(), 2);
        assert!(begin.elapsed() < Duration::from_secs(4));
    }
    /// Serves one answer. Between its parts the server waits.
    fn serve(parts: &'static [(u64, &'static str)]) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.local_addr().unwrap());
        thread::spawn(move || {
            for mut c in server.incoming().map_while(Result::ok) {
                read(&mut c);
                write!(c, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").unwrap();
                for (pause, part) in parts {
                    thread::sleep(Duration::from_millis(*pause));
                    let line = json!({"choices":[{"delta":{"content":part}}]});
                    if write!(c, "data: {line}\n\n").and(c.flush()).is_err() {
                        break;
                    }
                }
            }
        });
        url
    }
    fn play(url: &str, talk: &mut Vec<V>, cut: &dyn Fn() -> bool, sink: &mut series::Sink) -> V {
        let stop = AtomicBool::new(false);
        exchange(
            &zen(url),
            "m",
            talk,
            "x",
            None,
            &stop,
            cut,
            Some(sink),
            &Default::default(),
        )
        .unwrap()
    }
    #[test]
    fn on_the_fly() {
        let url = serve(&[
            (0, r#"{"action":"batch","steps":[{"action":"click","id":1}"#),
            (500, r#",{"action":"click","id":2}"#),
            (500, r#",{"action":"click","id":3}]}"#),
        ]);
        // Steps run while the model is still writing, even if they are slow.
        let begin = Instant::now();
        let mut seen = vec![];
        let v = play(&url, &mut vec![], &|| false, &mut |_, step| {
            seen.push((begin.elapsed().as_millis(), step.to_owned()));
            thread::sleep(Duration::from_millis(400));
            true
        });
        assert_eq!(seen.len(), 3);
        assert!(
            seen[0].0 < 400 && begin.elapsed().as_millis() < 1900,
            "{seen:?}"
        );
        assert!(s(&v, "answer").ends_with(r#""id":3}]}"#));
        // A failed step drops the rest without waiting for it.
        let begin = Instant::now();
        let mut talk = vec![];
        let mut n = 0;
        play(&url, &mut talk, &|| false, &mut |_, _| {
            n += 1;
            n < 2
        });
        assert!(begin.elapsed().as_millis() < 950);
        let told: V = serde_json::from_str(s(&talk[1], "content")).unwrap();
        assert_eq!(told["steps"], json!([{"action":"click","id":1}]));
        // The user interrupts between the steps: what has run is kept.
        let ran = std::cell::Cell::new(false);
        let v = play(&url, &mut vec![], &|| ran.get(), &mut |_, _| {
            ran.set(true);
            true
        });
        let v: V = serde_json::from_str(s(&v, "answer")).unwrap();
        assert_eq!(v["steps"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn broken_line() {
        // The connection ends after one step. It must not run twice.
        let url = serve(&[(
            0,
            r#"{"action":"batch","steps":[{"action":"click","id":1},{"ac"#,
        )]);
        let mut n = 0;
        let v = play(&url, &mut vec![], &|| false, &mut |_, _| {
            n += 1;
            true
        });
        assert_eq!(n, 1);
        let v: V = serde_json::from_str(s(&v, "answer")).unwrap();
        assert_eq!(v["steps"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn second_protocol() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.local_addr().unwrap());
        thread::spawn(move || {
            // The first refusal may be about the option, the next about the protocol.
            loop {
                let mut c = server.accept().unwrap().0;
                let q = read(&mut c);
                if q["max_tokens"].is_u64() {
                    assert_eq!(q["messages"][0]["content"][1]["source"]["data"], "AAAA");
                    write!(c, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"text_delta\",\"text\":\"{{\\\"action\\\":\\\"x\\\"}}\"}}}}\n\n").unwrap();
                    return;
                }
                write!(
                    c,
                    "HTTP/1.1 404 No\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope"
                )
                .unwrap();
            }
        });
        let png = "AAAA".to_owned();
        let v = exchange(
            &zen(&url),
            "claude-test",
            &mut vec![],
            "x",
            Some(&png),
            &AtomicBool::new(false),
            &|| false,
            None,
            &Default::default(),
        )
        .unwrap();
        assert_eq!(v["answer"], r#"{"action":"x"}"#);
    }
    /// Every service gets its own headers and options. What a model refuses is dropped.
    #[test]
    fn services() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/api", server.local_addr().unwrap());
        let worker = thread::spawn(move || {
            let mut seen = vec![];
            for turn in 0..5 {
                let mut c = server.accept().unwrap().0;
                let mut data = vec![];
                let mut b = [0; 4096];
                let (head, body) = loop {
                    let n = c.read(&mut b).unwrap();
                    data.extend(&b[..n]);
                    let text = String::from_utf8_lossy(&data).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        if head.starts_with("GET") || serde_json::from_str::<V>(body).is_ok() {
                            break (head.to_lowercase(), body.to_owned());
                        }
                    }
                };
                let (status, answer) = match turn {
                    0 => ("400 Bad", r#"{"error":{"message":"Unsupported value: 'temperature' does not support 0"}}"#),
                    1 | 2 => ("200 OK", "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"action\\\":\\\"x\\\"}\"}}]}\n\n"),
                    3 => ("200 OK", "data: {\"delta\":{\"text\":\"{\\\"action\\\":\\\"y\\\"}\"}}\n\n"),
                    _ => ("401 No", r#"{"error":{"message":"bad"}}"#),
                };
                write!(
                    c,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                )
                .unwrap();
                seen.push((head, serde_json::from_str(&body).unwrap_or(V::Null)))
            }
            seen
        });
        let to = |kind, key: &str| Access {
            base: base.clone(),
            key: key.into(),
            kind,
        };
        let ask = |to: &Access| {
            exchange(
                to,
                "n",
                &mut vec![],
                "x",
                None,
                &AtomicBool::new(false),
                &|| false,
                None,
                &Default::default(),
            )
            .map(|v| s(&v, "answer").to_owned())
        };
        assert_eq!(ask(&to(Kind::Effort, "one")).unwrap(), r#"{"action":"x"}"#);
        ask(&to(Kind::Thinking, "")).unwrap();
        assert_eq!(ask(&to(Kind::Claude, "two")).unwrap(), r#"{"action":"y"}"#);
        assert!(catalog(&to(Kind::Claude, "two"))
            .unwrap_err()
            .is::<Refused>());
        let seen: Vec<(String, V)> = worker.join().unwrap();
        assert!(seen[0].0.starts_with("post /api/chat/completions"));
        assert!(
            seen[0].0.contains("authorization: bearer one") && !seen[0].0.contains("x-api-key")
        );
        assert_eq!(seen[0].1["reasoning_effort"], "low");
        assert!(seen[0].1["thinking"].is_null() && seen[0].1["temperature"] == 0);
        assert!(seen[1].1["temperature"].is_null() && seen[1].1["reasoning_effort"] == "low");
        assert!(!seen[2].0.contains("authorization") && seen[2].1["thinking"].is_object());
        assert!(seen[3].0.starts_with("post /api/messages"));
        assert!(seen[3].0.contains("x-api-key: two") && !seen[3].0.contains("authorization"));
        assert!(seen[4].0.starts_with("get /api/models?limit=1000"));
    }
    #[test]
    fn download() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/c.png", server.local_addr().unwrap());
        thread::spawn(move || {
            for (code, size) in [(200, 100), (200, 5000), (404, 1)] {
                let mut c = server.accept().unwrap().0;
                let _ = c.read(&mut [0; 4096]).unwrap();
                let _ = write!(
                    c,
                    "HTTP/1.1 {code} X\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n{}",
                    "a".repeat(size)
                );
            }
        });
        assert_eq!(fetch(&url, 1000).unwrap().len(), 100);
        assert!(fetch(&url, 1000).is_err());
        assert!(fetch(&url, 1000).unwrap_err().to_string().contains("404"));
    }
}
