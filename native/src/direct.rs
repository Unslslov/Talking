//! A straight connection to the model. It needs neither WSL nor Harness.
use super::*;
use std::io::{BufRead, BufReader};
use ureq::tls::{RootCerts, TlsConfig};
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::*,
};
fn endpoint(model: &str) -> Result<(&'static str, &str)> {
    const GO: &str = "https://opencode.ai/zen/go/v1/chat/completions";
    const ZEN: &str = "https://opencode.ai/zen/v1/chat/completions";
    if let Some(id) = models::custom(model) {
        return Ok((GO, id));
    }
    Ok(match MODELS.iter().position(|v| *v == model) {
        Some(0) => (GO, "deepseek-v4.1-flash"),
        Some(1) => (ZEN, "mimo-v2.6-flash-free"),
        Some(2) => (GO, "mimo-v2.6-flash"),
        _ => bail!("Неизвестная модель"),
    })
}
fn file() -> PathBuf {
    home().join("key.bin")
}
/// Windows encrypts the key for the current user.
fn protect(data: &[u8], seal: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if seal {
            CryptProtectData(
                &input,
                windows::core::PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )?
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )?
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(v)
    }
}
pub fn store(key: &str) -> Result<()> {
    let key = key.trim();
    if key.is_empty() {
        if file().exists() {
            fs::remove_file(file())?
        }
        return Ok(());
    }
    ensure!(
        key.len() <= 500 && key.chars().all(|c| c.is_ascii_graphic()),
        "Ключ содержит лишние символы"
    );
    save(&file(), &protect(key.as_bytes(), true)?)
}
pub fn ready() -> bool {
    file().is_file()
}
fn secret(model: &str) -> Result<String> {
    if ready() {
        return Ok(String::from_utf8(
            protect(&fs::read(file())?, false).context("Введи ключ заново")?,
        )?);
    }
    // The free model of OpenCode Zen works without an account, as in Harness.
    ensure!(
        model == MODELS[1],
        "Для прямого подключения сохрани ключ OpenCode в разделе «Подключения»"
    );
    Ok("public".into())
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
fn agent() -> &'static ureq::Agent {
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
        .context("Файл не скачался или больше 2 МБ")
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
fn listen(url: &str, key: &str, body: &V, tx: &mpsc::Sender<Event>) -> Result<()> {
    let mut response = agent()
        .post(url)
        .header("Authorization", &format!("Bearer {key}"))
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .header("Content-Type", "application/json")
        .send(serde_json::to_string(body)?)?;
    let status = response.status().as_u16();
    if status != 200 {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        let _ = tx.send(Event::Fail(status, text.chars().take(400).collect()));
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
/// Options that the server has refused once are not sent again.
static PLAIN: AtomicBool = AtomicBool::new(false);
/// Models that answer through /messages instead of /chat/completions.
static OTHER: Mutex<Vec<String>> = Mutex::new(vec![]);
pub fn prompt(
    model: &str,
    talk: &mut Vec<V>,
    text: &str,
    image: Option<&String>,
    stop: &AtomicBool,
    cut: &dyn Fn() -> bool,
    sink: Option<&mut series::Sink>,
) -> Result<V> {
    let (url, name) = endpoint(model)?;
    let key = secret(model)?;
    exchange(url, name, &key, talk, text, image, stop, cut, sink)
}
#[allow(clippy::too_many_arguments)]
fn exchange(
    url: &str,
    name: &str,
    key: &str,
    talk: &mut Vec<V>,
    text: &str,
    image: Option<&String>,
    stop: &AtomicBool,
    cut: &dyn Fn() -> bool,
    mut sink: Option<&mut series::Sink>,
) -> Result<V> {
    loop {
        let other = OTHER.lock().unwrap().iter().any(|m| m == name);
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
            json!({"model":name,"messages":messages,"stream":true,"max_tokens":4000})
        } else {
            json!({"model":name,"messages":messages,"stream":true,"stream_options":{"include_usage":true},"temperature":0})
        };
        let url = if other {
            url.replace("/chat/completions", "/messages")
        } else {
            url.to_owned()
        };
        let plain = PLAIN.load(SeqCst) || other;
        let mut retry = false;
        if plain {
            body.as_object_mut().unwrap().remove("thinking");
        } else {
            // Long reasoning is the main delay for short steps.
            body["thinking"] = json!({"type":"disabled"})
        }
        let (tx, rx) = mpsc::channel();
        let (u, k, b) = (url, key.to_owned(), body.clone());
        thread::spawn(move || {
            if let Err(e) = listen(&u, &k, &b, &tx) {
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
                Ok(Event::Fail(400 | 422, why))
                    if !plain && why.to_lowercase().contains("thinking") =>
                {
                    PLAIN.store(true, SeqCst);
                    retry = true;
                    break;
                }
                // Some models of the catalog speak only the second protocol.
                Ok(Event::Fail(400 | 404 | 405 | 415 | 422, why))
                    if !other
                        && !MODELS
                            .iter()
                            .any(|m| endpoint(m).is_ok_and(|e| e.1 == name))
                        && !(image.is_some() && why.to_lowercase().contains("image")) =>
                {
                    OTHER.lock().unwrap().push(name.into());
                    retry = true;
                    break;
                }
                Ok(Event::Fail(status, why)) => bail!(match status {
                    401 | 403 =>
                        "Сервер не принял ключ. Проверь его в разделе «Подключения»".into(),
                    429 => format!("Лимит модели исчерпан · {why}"),
                    0 => format!("Нет связи с моделью · {why}"),
                    n => format!("Модель ответила ошибкой {n} · {why}"),
                }),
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
        return Ok(json!({"answer":answer,"usage":{"used":used,"size":1_000_000}}));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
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
        let v = exchange(
            &url,
            "m",
            "test-key",
            &mut talk,
            "Правила\nСостояние: {}",
            Some(&png),
            &stop,
            &|| false,
            None,
        )
        .unwrap();
        assert_eq!(v["answer"], r#"{"action":"done","text":"ok"}"#);
        assert_eq!(talk.len(), 2);
        // A correction from the user interrupts an answer at once.
        let since = Instant::now();
        let cut = || since.elapsed().as_millis() > 300;
        let e = exchange(
            &url, "m", "test-key", &mut talk, "x", None, &stop, &cut, None,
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
            url,
            "m",
            "test-key",
            talk,
            "x",
            None,
            &stop,
            cut,
            Some(sink),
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
        let url = format!(
            "http://{}/v1/chat/completions",
            server.local_addr().unwrap()
        );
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
            &url,
            "claude-test",
            "test-key",
            &mut vec![],
            "x",
            Some(&png),
            &AtomicBool::new(false),
            &|| false,
            None,
        )
        .unwrap();
        assert_eq!(v["answer"], r#"{"action":"x"}"#);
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
    #[test]
    fn key() {
        let sealed = protect(b"secret-key", true).unwrap();
        assert!(!sealed.windows(10).any(|w| w == b"secret-key"));
        assert_eq!(protect(&sealed, false).unwrap(), b"secret-key");
    }
}
