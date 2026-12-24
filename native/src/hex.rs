//! Hex as a second way to recognize speech: Whisper, Parakeet and others. It is
//! a separate program. Talking runs its service as a child, and the model stays
//! in memory between phrases.
use super::*;
use keys::{Access, Kind};
use std::{
    io::{BufRead, BufReader, Read},
    process::{ChildStdin, Stdio},
};
struct Service {
    child: process::Proc,
    /// The service works while this pipe is open, so it never outlives Talking.
    _lease: ChildStdin,
    to: Access,
}
static SERVICE: Mutex<Option<Service>> = Mutex::new(None);
fn service() -> std::sync::MutexGuard<'static, Option<Service>> {
    SERVICE.lock().unwrap_or_else(|e| e.into_inner())
}
/// A copy in the "bin" folder comes first, then the installed Hex.
pub fn exe() -> Option<PathBuf> {
    let near = root().join("bin/hex.exe");
    if near.is_file() {
        return Some(near);
    }
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join("hex");
    let version = fs::read_to_string(dir.join("current-version")).ok()?;
    let version = version.trim();
    let plain = !version.starts_with('.') && !version.contains(['/', '\\', ':']);
    let path = dir.join("versions").join(version).join("hex.exe");
    (plain && path.is_file()).then_some(path)
}
/// "hex:<model>:<language>" stands for a device in the rest of the code.
pub fn parse(device: &str) -> Option<(&str, &str)> {
    device.strip_prefix("hex:")?.split_once(':')
}
pub fn known(model: &str) -> bool {
    model.len() <= 64
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
/// The first line of the service tells its address and a one-time key.
fn greeting(line: &str) -> Result<Access> {
    let v: V = serde_json::from_str(line).context("Hex ответил непонятно")?;
    let (base, key) = (s(&v, "url"), s(&v, "token"));
    let port = base.strip_prefix("http://127.0.0.1:");
    ensure!(
        port.is_some_and(|p| p.parse::<u16>().is_ok()) && !key.is_empty(),
        "Hex ответил непонятно"
    );
    Ok(Access {
        base: base.into(),
        key: key.into(),
        kind: Kind::Plain,
    })
}
fn access() -> Result<Access> {
    let mut service = service();
    if let Some(v) = &mut *service {
        if matches!(v.child.0.try_wait(), Ok(None)) {
            return Ok(v.to.clone());
        }
    }
    *service = None;
    let exe = exe().context("Hex не найден. Установи его или положи hex.exe в папку bin")?;
    let mut child = process::Proc(
        process::cmd(exe)
            .args(["service", "--embedded"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Hex не запустился")?,
    );
    let lease = child.0.stdin.take().unwrap();
    let mut out = BufReader::new(child.0.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let _ = out.read_line(&mut line);
        let _ = tx.send(line);
        let _ = std::io::copy(&mut out, &mut std::io::sink());
    });
    let line = rx
        .recv_timeout(Duration::from_secs(40))
        .ok()
        .filter(|l| !l.is_empty())
        .context("Hex не запустился. Возможно, нужна версия новее")?;
    let to = greeting(&line)?;
    *service = Some(Service {
        child,
        _lease: lease,
        to: to.clone(),
    });
    Ok(to)
}
pub fn stop() {
    if let Ok(mut v) = SERVICE.try_lock() {
        *v = None
    }
}
pub fn running() -> bool {
    SERVICE.try_lock().is_ok_and(|v| v.is_some())
}
fn words(code: &str) -> String {
    match code {
        "download-failed" => "Hex не смог скачать модель".into(),
        "verification-failed" => "Скачанная модель не прошла проверку Hex".into(),
        "load-failed" | "model-load-failed" => "Hex не смог загрузить модель".into(),
        "unsupported-model" | "unsupported-language" => "Эта модель не знает такого языка".into(),
        "model-not-ready" => {
            "Модель Hex ещё не готова. Выбери её заново в разделе «Подключения»".into()
        }
        "prepare-busy" | "queue-full" => "Hex занят другой работой".into(),
        "unknown-model" => "Hex не знает такой модели".into(),
        v => format!("Hex ответил ошибкой · {v}"),
    }
}
fn problem(text: &str) -> String {
    let v: V = serde_json::from_str(text).unwrap_or(V::Null);
    let code = v["error"]["code"].as_str().or_else(|| v["code"].as_str());
    words(code.unwrap_or(text.trim()))
}
/// What Hex can run. Starts the service, but loads no model.
pub fn models() -> Result<V> {
    if exe().is_none() {
        return Ok(json!({"found":false,"models":[]}));
    }
    let to = access()?;
    let url = format!("{}/models", to.base);
    let mut response = direct::sign(direct::agent().get(&url), &url, &to).call()?;
    let text = response.body_mut().read_to_string()?;
    ensure!(response.status().as_u16() == 200, problem(&text));
    let v: V = serde_json::from_str(&text)?;
    let list = if v.is_array() { &v } else { &v["models"] };
    let list = list.as_array().context("Hex ответил непонятно")?;
    Ok(json!({
        "found": true,
        "models": list
            .iter()
            .filter(|m| known(s(m, "id")))
            .map(|m| json!({
                "id": m["id"],
                "name": m["name"],
                "installed": m["installed"],
                "bytes": m["downloadBytes"],
                "languages": m["languages"],
                "auto": m["supportsLanguageDetection"],
            }))
            .collect::<Vec<_>>()
    }))
}
/// Downloads the model if needed and loads it into memory.
pub fn prepare(model: &str, language: &str, stop: &AtomicBool, show: &dyn Fn(u64)) -> Result<()> {
    let to = access()?;
    follow(&to, model, language, stop, show)
}
fn follow(
    to: &Access,
    model: &str,
    language: &str,
    stop: &AtomicBool,
    show: &dyn Fn(u64),
) -> Result<()> {
    let url = format!("{}/models/{model}/prepare?language={language}", to.base);
    let mut response = direct::sign(direct::agent().post(&url), &url, to)
        .config()
        .timeout_global(None)
        .build()
        .send_empty()?;
    if response.status().as_u16() != 200 {
        bail!(problem(&response.body_mut().read_to_string()?))
    }
    // A closed connection cancels the download on the side of Hex.
    for line in BufReader::new(response.body_mut().as_reader()).lines() {
        check(stop)?;
        let line = line?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let v: V = serde_json::from_str(data)?;
        match s(&v, "type") {
            "downloading" => {
                let have = v["downloadedBytes"].as_u64().unwrap_or(0);
                show(have * 100 / v["totalBytes"].as_u64().unwrap_or(0).max(have).max(1))
            }
            "ok" => return Ok(()),
            "error" => bail!(problem(data)),
            _ => (),
        }
    }
    bail!("Связь прервалась")
}
/// A sound file of 16 bit, mono, in memory.
fn wav(pcm: &[i16]) -> Vec<u8> {
    let size = pcm.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(speech::RATE.to_le_bytes());
    out.extend((speech::RATE * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(size.to_le_bytes());
    out.extend(pcm.iter().flat_map(|v| v.to_le_bytes()));
    out
}
fn send(to: &Access, model: &str, language: &str, sound: &[u8]) -> Result<(u16, String)> {
    let url = format!(
        "{}/transcriptions?model={model}&language={language}",
        to.base
    );
    let mut response = direct::sign(direct::agent().post(&url), &url, to)
        .header("Content-Type", "audio/wav")
        .send(sound)?;
    let mut text = String::new();
    response
        .body_mut()
        .as_reader()
        .take(1 << 20)
        .read_to_string(&mut text)?;
    Ok((response.status().as_u16(), text))
}
fn answer(status: u16, text: &str) -> Result<String> {
    ensure!(status == 200, problem(text));
    let v: V = serde_json::from_str(text).context("Hex ответил непонятно")?;
    Ok(s(&v, "transcript").trim().to_owned())
}
pub fn read(model: &str, language: &str, pcm: &[i16]) -> Result<String> {
    let sound = wav(pcm);
    let (status, text) = match send(&access()?, model, language, &sound) {
        Ok(v) => v,
        Err(_) => {
            // The service may have closed. A new one gets the phrase again.
            *service() = None;
            send(&access()?, model, language, &sound)?
        }
    };
    answer(status, &text)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
    };
    #[test]
    fn names() {
        assert_eq!(
            parse("hex:whisper_large_v3_turbo:ru"),
            Some(("whisper_large_v3_turbo", "ru"))
        );
        assert_eq!(parse("auto"), None);
        assert!(known("custom-00ff") && !known("a/b") && !known("a?b"));
        let ready = r#"{"type":"ready","url":"http://127.0.0.1:49731","token":"hex_a"}"#;
        assert_eq!(greeting(ready).unwrap().base, "http://127.0.0.1:49731");
        for bad in [
            "",
            "{}",
            r#"{"url":"http://127.0.0.1:1@evil.com","token":"a"}"#,
        ] {
            assert!(greeting(bad).is_err(), "{bad}")
        }
    }
    #[test]
    fn sound() {
        let mut r = hound::WavReader::new(std::io::Cursor::new(wav(&[1, -2, 300]))).unwrap();
        assert_eq!((r.spec().sample_rate, r.spec().channels), (16000, 1));
        let back: Vec<i16> = r.samples().map(|v| v.unwrap()).collect();
        assert_eq!(back, [1, -2, 300]);
    }
    /// Reads one request and returns its first line and the length of the body.
    fn request(c: &mut TcpStream) -> (String, usize) {
        let mut r = BufReader::new(c);
        let (mut first, mut size, mut signed) = (String::new(), 0, false);
        r.read_line(&mut first).unwrap();
        loop {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let line = line.trim().to_lowercase();
            signed |= line == "authorization: bearer hex_a";
            if let Some(v) = line.strip_prefix("content-length: ") {
                size = v.parse().unwrap()
            }
            if line.is_empty() {
                break;
            }
        }
        assert!(signed);
        let mut body = vec![0; size];
        r.read_exact(&mut body).unwrap();
        (first, size)
    }
    #[test]
    fn protocol() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = Access {
            base: format!("http://{}", server.local_addr().unwrap()),
            key: "hex_a".into(),
            kind: Kind::Plain,
        };
        let worker = thread::spawn(move || {
            let mut seen = vec![];
            for body in [
                "data: {\"type\":\"downloading\",\"downloadedBytes\":5,\"totalBytes\":10}\n\ndata: {\"type\":\"loading\"}\n\ndata: {\"type\":\"ok\"}\n\n",
                "data: {\"type\":\"error\",\"error\":{\"code\":\"load-failed\"}}\n\n",
                "{\"transcript\":\" Привет. \",\"durationMs\":1}",
            ] {
                let mut c = server.accept().unwrap().0;
                seen.push(request(&mut c));
                write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap()
            }
            seen
        });
        let go = AtomicBool::new(false);
        let shown = std::cell::RefCell::new(vec![]);
        let show = |v| shown.borrow_mut().push(v);
        follow(&to, "m", "ru", &go, &show).unwrap();
        assert_eq!(*shown.borrow(), [50]);
        let e = follow(&to, "m", "ru", &go, &show).unwrap_err();
        assert_eq!(e.to_string(), "Hex не смог загрузить модель");
        let e = answer(404, r#"{"code":"unknown-model"}"#).unwrap_err();
        assert_eq!(e.to_string(), "Hex не знает такой модели");
        let (status, text) = send(&to, "m", "ru", &wav(&[0; 10])).unwrap();
        assert_eq!(answer(status, &text).unwrap(), "Привет.");
        let seen = worker.join().unwrap();
        assert!(seen[0].0.starts_with("POST /models/m/prepare?language=ru "));
        assert!(seen[2]
            .0
            .starts_with("POST /transcriptions?model=m&language=ru "));
        assert_eq!(seen[2].1, 64);
    }
}
