use super::*;
use std::{
    ffi::OsStr,
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
};
pub fn cmd(exe: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(exe);
    c.current_dir(root()).creation_flags(0x08000000);
    c
}
pub fn wsl(mode: &str) -> Command {
    let mut c = cmd("wsl.exe");
    c.args(["-d", "Ubuntu", "--exec", "bash", "runner.sh", mode]);
    c
}
pub struct Proc(pub Child);
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub fn run(c: &mut Command, input: Vec<u8>, stop: &AtomicBool, secs: u64) -> Result<Vec<u8>> {
    check(stop)?;
    let mut child = Proc(
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?,
    );
    let mut stdin = child.0.stdin.take().unwrap();
    thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    fn read(mut r: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
        thread::spawn(move || {
            let mut b = vec![];
            let _ = r.read_to_end(&mut b);
            b
        })
    }
    let stdout = read(child.0.stdout.take().unwrap());
    let stderr = read(child.0.stderr.take().unwrap());
    let start = Instant::now();
    loop {
        check(stop)?;
        ensure!(start.elapsed().as_secs() < secs, "Время ожидания истекло");
        if let Some(status) = child.0.try_wait()? {
            let out = stdout.join().unwrap();
            let err = stderr.join().unwrap();
            if !status.success() {
                let msg = String::from_utf8_lossy(if err.is_empty() { &out } else { &err });
                bail!(
                    "Процесс {status} · {}",
                    msg.chars()
                        .rev()
                        .take(950)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                )
            }
            return Ok(out);
        }
        thread::sleep(Duration::from_millis(55))
    }
}
pub struct Desktop {
    p: Proc,
    rx: mpsc::Receiver<String>,
}
impl Desktop {
    pub fn new() -> Result<Self> {
        let mut p = Proc(
            wsl("desktop")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let (tx, rx) = mpsc::channel();
        let stdout = p.0.stdout.take().unwrap();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.starts_with('{') && tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self { p, rx })
    }
    pub fn step(&mut self, rt: &Runtime, a: &V) -> Result<V> {
        writeln!(self.p.0.stdin.as_mut().unwrap(), "{a}")?;
        let start = Instant::now();
        loop {
            check(&rt.stop)?;
            ensure!(start.elapsed().as_secs() < 145, "Нет ответа Ubuntu");
            match self.rx.recv_timeout(Duration::from_millis(150)) {
                Ok(l) => {
                    let mut v: V = serde_json::from_str(&l)?;
                    let saved = v["saved"].take();
                    rt.emit("frame", json!({"image":v["preview"].take(),"saved":saved}));
                    if let Some(t) = saved.as_str() {
                        v["Result.txt"] = json!(t.chars().take(2500).collect::<String>())
                    }
                    return Ok(v);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Ubuntu завершила работу"),
                _ => (),
            }
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        self.p.0.stdin.take();
        for _ in 0..120 {
            if self.p.0.try_wait().ok().flatten().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(100))
        }
    }
}
