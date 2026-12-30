use super::*;
use process::{cmd, Proc};
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;
pub struct Client {
    child: Proc,
    rx: mpsc::Receiver<String>,
    start: Instant,
    pub used: Instant,
    model: String,
    pub sid: V,
    answer: String,
    usage: V,
    seq: u32,
    /// After an interruption: whether Harness has confirmed it.
    pub clean: bool,
    errors: Arc<Mutex<VecDeque<String>>>,
}
impl Client {
    fn new(model: &str) -> Result<Self> {
        let (provider, name) = match MODELS.iter().position(|v| *v == model) {
            Some(0) => ("opencode-go", "deepseek-v4.1-flash"),
            Some(1) => ("opencode", "mimo-v2.6-flash-free"),
            Some(2) => ("opencode-go", "mimo-v2.6-flash"),
            #[cfg(test)]
            _ if model == "Qwen2.5-1.5B-Instruct" => ("talking-local", model),
            _ => bail!("Неизвестная модель"),
        };
        let mut patch = vec![];
        for id in ["agent-default-model", "acp"] {
            patch.push(json!({"id":id,"config":{"provider":provider,"model":name}}))
        }
        #[cfg(test)]
        if provider == "talking-local" {
            patch.push(
                json!({"id":"llm-pi-ai","config":{"providers":{"talking-local":{
                    "apiKeyEnv":"TALKING_LOCAL_KEY","api":"openai-completions",
                    "baseURL":"http://127.0.0.1:18766/v1",
                    "models":[{"id":model,"contextWindow":32768,"maxTokens":256}]
                }}}}),
            );
        }
        if provider == "opencode" {
            patch.push(json!({"id":"llm-pi-ai","config":{"providers":{"opencode":{"apiKeyEnv":"OPENCODE_API_KEY"}}}}))
        }
        let mut child = Proc(
            cmd("wsl.exe")
                .args([
                    "-d",
                    "Ubuntu",
                    "--exec",
                    "bash",
                    "native/acp.sh",
                    provider,
                    &serde_json::to_string(&patch)?,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?,
        );
        let (tx, rx) = mpsc::channel();
        let lines = child.0.stdout.take().unwrap();
        thread::spawn(move || {
            for line in BufReader::new(lines).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let errors = Arc::new(Mutex::new(VecDeque::new()));
        let log = errors.clone();
        let err = child.0.stderr.take().unwrap();
        thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let mut queue = log.lock().unwrap();
                if queue.len() == 3 {
                    queue.pop_front();
                }
                queue.push_back(line.chars().take(240).collect());
            }
        });
        Ok(Self {
            child,
            rx,
            start: Instant::now(),
            used: Instant::now(),
            model: model.into(),
            sid: V::Null,
            answer: String::new(),
            usage: json!({}),
            seq: 0,
            clean: false,
            errors,
        })
    }
    fn line(&self, stop: &AtomicBool, cut: &dyn Fn() -> bool) -> Result<String> {
        loop {
            check(stop)?;
            if cut() {
                return Err(Cut.into());
            }
            ensure!(self.start.elapsed().as_secs() < 145, "Harness не отвечает");
            match self.rx.recv_timeout(Duration::from_millis(25)) {
                Ok(l) => return Ok(l),
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!(
                    "Harness завершил работу · {}",
                    self.errors
                        .lock()
                        .unwrap()
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
                _ => (),
            }
        }
    }
    fn send(&mut self, v: V) -> Result<()> {
        let input = self.child.0.stdin.as_mut().unwrap();
        writeln!(input, "{v}")?;
        input.flush()?;
        Ok(())
    }
    fn call(&mut self, stop: &AtomicBool, method: &str, params: V) -> Result<V> {
        self.request(stop, method, params, &|| false, None)
    }
    fn request(
        &mut self,
        stop: &AtomicBool,
        method: &str,
        params: V,
        cut: &dyn Fn() -> bool,
        attempt: Option<&metrics::Attempt>,
    ) -> Result<V> {
        check(stop)?;
        self.start = Instant::now();
        self.seq += 1;
        let id = self.seq;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        loop {
            let line = match self.line(stop, cut) {
                Err(e) if e.is::<Cut>() => {
                    self.clean = self.interrupt(id, stop);
                    return Err(e);
                }
                r => r?,
            };
            let msg: V = serde_json::from_str(&line).context("Протокол Harness")?;
            if msg.get("method").is_some() {
                if let Some(key) = msg.get("id") {
                    self.send(json!({"jsonrpc":"2.0","id":key,"error":{"code":-32601,"message":"Not allowed"}}))?
                } else if msg["method"] == "session/update" {
                    let u = &msg["params"]["update"];
                    match s(u, "sessionUpdate") {
                        "usage_update" => self.usage = json!({"used":u["used"],"size":u["size"]}),
                        "agent_message_chunk" => {
                            let text = s(&u["content"], "text");
                            if !text.is_empty() {
                                if let Some(a) = attempt {
                                    a.first();
                                }
                            }
                            self.answer += text
                        }
                        _ => (),
                    }
                }
            } else if msg["id"] == id {
                if let Some(err) = msg.get("error") {
                    let message = err.to_string();
                    if message.contains("FreeUsageLimitError") {
                        bail!("Лимит MiMo Free исчерпан. Выбери другую модель.")
                    }
                    bail!(
                        "Harness · {}",
                        message.chars().take(500).collect::<String>()
                    )
                }
                return Ok(msg["result"].clone());
            }
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.child.0.stdin.take();
        for _ in 0..20 {
            if self.child.0.try_wait().ok().flatten().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(40))
        }
    }
}
impl Client {
    pub fn open(model: &str, session: &V, stop: &AtomicBool) -> Result<Self> {
        let mut client = Client::new(model)?;
        let cwd = client.line(stop, &|| false)?;
        ensure!(cwd.starts_with('/'), "Нет каталога Harness в Ubuntu");
        client.call(
            stop,
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{}}),
        )?;
        client.sid = if session.is_string() {
            client.call(
                stop,
                "session/resume",
                json!({"sessionId":session,"cwd":cwd,"mcpServers":[]}),
            )?;
            session.clone()
        } else {
            client.call(stop, "session/new", json!({"cwd":cwd,"mcpServers":[]}))?["sessionId"]
                .clone()
        };
        ensure!(client.sid.is_string(), "Harness не создал сессию");
        Ok(client)
    }
    /// The process stays usable only for the same model and conversation.
    pub fn fits(&mut self, model: &str, session: &V) -> bool {
        self.model == model && self.sid == *session && matches!(self.child.0.try_wait(), Ok(None))
    }
    /// A new instruction asks Harness to cancel. If it does so quickly, the
    /// process keeps running. Otherwise the caller starts another one.
    fn interrupt(&mut self, id: u32, stop: &AtomicBool) -> bool {
        let sid = self.sid.clone();
        let sent = self
            .send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":sid}}));
        let begin = Instant::now();
        while sent.is_ok() && begin.elapsed() < Duration::from_millis(1500) {
            if stop.load(SeqCst) {
                return false;
            }
            if let Ok(line) = self.rx.recv_timeout(Duration::from_millis(25)) {
                if serde_json::from_str::<V>(&line)
                    .is_ok_and(|v| v["id"] == id && v["method"].is_null())
                {
                    return true;
                }
            }
        }
        false
    }
    pub fn prompt(
        &mut self,
        text: &str,
        image: Option<&String>,
        stop: &AtomicBool,
        cut: &dyn Fn() -> bool,
        metrics: &metrics::Metrics,
    ) -> Result<V> {
        self.answer.clear();
        let mut blocks = vec![json!({"type":"text","text":text})];
        if let Some(data) = image {
            blocks.push(json!({"type":"image","mimeType":"image/png","data":data}))
        }
        let sid = self.sid.clone();
        self.request(
            stop,
            "session/prompt",
            json!({"sessionId":sid,"prompt":blocks}),
            cut,
            Some(&metrics.begin("harness", image.is_some())),
        )?;
        ensure!(!self.answer.is_empty(), "Нет ответа Harness");
        self.used = Instant::now();
        Ok(json!({"answer":self.answer,"usage":self.usage}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses WSL Harness without prompting the model"]
    fn create_resume() -> Result<()> {
        let stop = AtomicBool::new(false);
        let mut first = Client::open(MODELS[0], &V::Null, &stop)?;
        let sid = first.sid.clone();
        assert!(first.fits(MODELS[0], &sid));
        assert!(!first.fits(MODELS[1], &sid) && !first.fits(MODELS[0], &V::Null));
        drop(first);
        assert_eq!(Client::open(MODELS[0], &sid, &stop)?.sid, sid);
        Ok(())
    }
}
