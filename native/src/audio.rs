use super::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use regex::Regex;
use webrtc_vad::{Vad, VadMode};
pub type Packet = Result<(Instant, u32, Vec<i16>)>;
pub type Output = mpsc::SyncSender<Packet>;
fn capture<T: SizedSample + Sample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    out: Output,
) -> Result<cpal::Stream>
where
    i16: FromSample<T>,
{
    let channels = config.channels as usize;
    let rate = config.sample_rate.0;
    let err = out.clone();
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mono = data
                .chunks_exact(channels)
                .map(|f| {
                    (f.iter().map(|&x| i16::from_sample(x) as i32).sum::<i32>() / channels as i32)
                        as i16
                })
                .collect();
            let _ = out.try_send(Ok((Instant::now(), rate, mono)));
        },
        move |e| {
            let _ = err.try_send(Err(e.into()));
        },
        None,
    )?)
}
fn local(out: Output) -> Result<cpal::Stream> {
    let dev = cpal::default_host()
        .default_input_device()
        .context("Нет микрофона")?;
    let format = dev.default_input_config()?;
    let cfg = format.config();
    let stream = match format.sample_format() {
        cpal::SampleFormat::F32 => capture::<f32>(&dev, &cfg, out)?,
        cpal::SampleFormat::I16 => capture::<i16>(&dev, &cfg, out)?,
        cpal::SampleFormat::I32 => capture::<i32>(&dev, &cfg, out)?,
        cpal::SampleFormat::U16 => capture::<u16>(&dev, &cfg, out)?,
        _ => bail!("Неподдерживаемый формат микрофона"),
    };
    stream.play()?;
    Ok(stream)
}
struct Phrases {
    vad: Vad,
    phase: u32,
    sum: i64,
    count: i64,
    frame: Vec<i16>,
    before: VecDeque<Vec<i16>>,
    recent: VecDeque<bool>,
    phrase: Vec<i16>,
    voiced: usize,
    quiet: usize,
    start: Instant,
}
impl Phrases {
    fn new() -> Self {
        Self {
            vad: Vad::new_with_rate_and_mode(
                webrtc_vad::SampleRate::Rate16kHz,
                VadMode::Aggressive,
            ),
            phase: 0,
            sum: 0,
            count: 0,
            frame: vec![],
            before: VecDeque::new(),
            recent: VecDeque::new(),
            phrase: vec![],
            voiced: 0,
            quiet: 0,
            start: Instant::now(),
        }
    }
    fn take(&mut self) -> Vec<i16> {
        self.quiet = 0;
        self.voiced = 0;
        std::mem::take(&mut self.phrase)
    }
    /// Speech so far, once the speaker has been quiet for 300 ms.
    fn draft(&self) -> Option<&[i16]> {
        (self.quiet >= 10 && self.voiced >= 7).then_some(self.phrase.as_slice())
    }
    fn feed(&mut self, rate: u32, data: &[i16], stamp: Instant) -> Vec<(Instant, Vec<i16>)> {
        let mut done = vec![];
        for &x in data {
            self.phase += 16000;
            self.sum += i64::from(x);
            self.count += 1;
            if self.phase < rate {
                continue;
            }
            let sample = (self.sum / self.count) as i16;
            self.sum = 0;
            self.count = 0;
            while self.phase >= rate {
                self.phase -= rate;
                self.frame.push(sample);
                if self.frame.len() != 480 {
                    continue;
                }
                let block = std::mem::take(&mut self.frame);
                let speech = self.vad.is_voice_segment(&block).unwrap_or(false);
                if self.phrase.is_empty() {
                    self.before.push_back(block);
                    if self.before.len() > 10 {
                        self.before.pop_front();
                    }
                    self.recent.push_back(speech);
                    if self.recent.len() > 6 {
                        self.recent.pop_front();
                    }
                    self.voiced = self.recent.iter().filter(|x| **x).count();
                    if self.voiced >= 4 {
                        self.phrase = self.before.drain(..).flatten().collect();
                        self.recent.clear();
                        self.start = stamp - Duration::from_millis(120)
                    }
                } else {
                    self.phrase.extend(block);
                    self.voiced += speech as usize;
                    self.quiet = if speech { 0 } else { self.quiet + 1 };
                    if self.quiet >= 28 || self.phrase.len() >= 16000 * 45 {
                        if self.voiced >= 7 {
                            done.push((self.start, std::mem::take(&mut self.phrase)))
                        } else {
                            self.phrase.clear()
                        }
                        self.quiet = 0;
                        self.voiced = 0
                    }
                }
            }
        }
        done
    }
}
fn transcribe(data: &[i16], rate: u32, stop: &AtomicBool) -> Result<String> {
    ensure!(!data.is_empty(), "Пустая запись");
    let dir = tempfile::tempdir()?;
    let wav = dir.path().join("speech.wav");
    let mut writer = hound::WavWriter::create(
        &wav,
        hound::WavSpec {
            sample_rate: rate,
            bits_per_sample: 16,
            channels: 1,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for v in data {
        writer.write_sample(*v)?
    }
    writer.finalize()?;
    let mut cmd = process::cmd(root().join("bin/hex.exe"));
    let out = process::run(
        cmd.args(["transcribe", "--model", "gigaam_v3", "--language", "ru"])
            .arg(wav),
        vec![],
        stop,
        150,
    )?;
    Ok(String::from_utf8(out)?.trim().to_owned())
}
/// Recognition started during a pause, before the end of the phrase is certain.
struct Draft {
    voiced: usize,
    len: usize,
    stop: Flag,
    text: Arc<Mutex<Option<Result<String, String>>>>,
}
impl Draft {
    fn new(pcm: Vec<i16>, voiced: usize) -> Self {
        let d = Self {
            voiced,
            len: pcm.len(),
            stop: Flag::default(),
            text: Default::default(),
        };
        let (stop, text) = (d.stop.clone(), d.text.clone());
        thread::spawn(move || {
            let r = transcribe(&pcm, 16000, &stop).map_err(|e| format!("{e:#}"));
            *text.lock().unwrap() = Some(r)
        });
        d
    }
    /// The phrase ended without new speech, so only silence was added.
    fn covers(&self, len: usize) -> bool {
        len >= self.len && len - self.len <= 480 * 20
    }
    fn peek(&self) -> Option<String> {
        self.text.lock().unwrap().as_ref()?.as_ref().ok().cloned()
    }
    fn wait(&self, stop: &AtomicBool) -> Result<String> {
        loop {
            check(stop)?;
            if let Some(r) = self.text.lock().unwrap().take() {
                return r.map_err(anyhow::Error::msg);
            }
            thread::sleep(Duration::from_millis(15))
        }
    }
}
impl Drop for Draft {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst)
    }
}
/// The stop phrase or a plain "open X" does not need the rest of the pause.
fn complete(rt: &Runtime, text: &str) -> bool {
    let d = rt.lock();
    if halted(s(&d.options, "halt"), text) {
        return true;
    }
    if d.ask.is_some() {
        return false;
    }
    match activate(s(&d.options, "wake"), text, false, d.busy) {
        // Every moment counts while the agent acts.
        Action::Hold => true,
        Action::Task(cmd) => !d.busy && d.mode == "computer" && pc::known(&cmd),
        _ => false,
    }
}
const TRIM: &str = " \t\r\n.,:;!?…—–-»\"";
#[derive(Debug, PartialEq)]
enum Action {
    None,
    Ready,
    /// Only the wake word during a task.
    Hold,
    Task(String),
}
/// A pattern for a spoken phrase. Punctuation and spelling of the default wake word may vary.
fn spoken(phrase: &str) -> String {
    phrase
        .to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "дипсик" | "deepseek" => {
                r"(?:дип[\s-]*с[ие]к|deep[\s-]*seek|dip[\s-]*si[ck])".into()
            }
            "стоп" | "stop" => "(?:стоп|stop)".into(),
            _ => regex::escape(w),
        })
        .collect::<Vec<_>>()
        .join(r"[^\p{L}\p{N}]+")
}
const GO: [&str; 8] = [
    "continue",
    "продолжай",
    "продолжить",
    "продолжаем",
    "дальше",
    "ничего",
    "все нормально",
    "работай",
];
/// Bare words that end a paused task. Outside a pause only the stop phrase does.
const NO: [&str; 7] = [
    "stop",
    "стоп",
    "отмена",
    "отмени",
    "остановись",
    "хватит",
    "не надо",
];
fn word(text: &str, list: &[&str]) -> bool {
    let text = text.to_lowercase().replace('ё', "е");
    list.contains(&text.trim_matches(|c: char| !c.is_alphanumeric()))
}
/// The user's own stop phrase must be the whole utterance.
fn halted(halt: &str, text: &str) -> bool {
    let pattern = spoken(halt);
    !pattern.is_empty()
        && Regex::new(&format!(
            r"(?i)^[^\p{{L}}\p{{N}}]*{pattern}[^\p{{L}}\p{{N}}]*$"
        ))
        .unwrap()
        .is_match(&text.replace(['ё', 'Ё'], "е"))
}
fn activate(wake: &str, text: &str, ready: bool, busy: bool) -> Action {
    let pattern = spoken(wake);
    let re = Regex::new(&format!(r#"(?i)^[\s«"“„]*{pattern}(?:$|[\s,.:;!?…—–-])"#)).unwrap();
    let trim = |c| TRIM.contains(c);
    let command = match re.find(&text.replace(['ё', 'Ё'], "е")) {
        Some(m) => text[m.end()..].trim_start_matches(trim),
        None if ready && !busy => text.trim(),
        _ => return Action::None,
    };
    match command.trim_matches(trim) {
        "" if busy => Action::Hold,
        "" => Action::Ready,
        _ => Action::Task(command.into()),
    }
}
fn choice(text: &str, options: &[String]) -> Option<String> {
    let x = text
        .to_lowercase()
        .trim_matches(|c| TRIM.contains(c))
        .replace('ё', "е");
    let x = Regex::new(r"^(?:нет )?(?:я сказал[а]?|я имел в виду|я имела в виду|выбираю|вариант) ")
        .unwrap()
        .replace(&x, "");
    if matches!(
        &*x,
        "стоп" | "отмена" | "отмени" | "остановись" | "не надо" | "stop"
    ) {
        return Some(String::new());
    }
    if options.is_empty() {
        return Some(text.trim().to_owned());
    }
    for (i, words) in [
        "один первый первое раз 1",
        "два второй второе 2",
        "три третий третье 3",
    ]
    .into_iter()
    .enumerate()
    {
        if words
            .split_whitespace()
            .any(|w| w == x.trim_end_matches(" вариант"))
        {
            return options.get(i).cloned();
        }
    }
    if options == ["WSL", "Excel"] {
        return match x.replace(' ', "").as_str() {
            "wsl"
            | "даблюэсэл"
            | "даблъюэсэл"
            | "даблъюэсл"
            | "всл"
            | "даблюэсэль"
            | "даблъюэсэль"
            | "дубльвээсэль"
            | "вээсэль" => Some("WSL".into()),
            "именноexcel" | "именноэксель" | "таблицы" | "таблица" => {
                Some("Excel".into())
            }
            _ => None,
        };
    }
    options
        .iter()
        .find(|v| v.to_lowercase().replace('ё', "е") == x)
        .cloned()
}
/// Nearby talk must not become an answer: a listed option is accepted as is,
/// anything else needs the wake word.
fn answer(wake: &str, text: &str, options: &[String]) -> Option<String> {
    if !options.is_empty() {
        if let Some(v) = choice(text, options) {
            return Some(v);
        }
    }
    match activate(wake, text, false, false) {
        Action::Task(v) if options.is_empty() => Some(v),
        Action::Task(v) => choice(&v, options).or(Some(v)),
        _ => None,
    }
}
struct Transport(Flag, Option<thread::JoinHandle<()>>);
impl Drop for Transport {
    fn drop(&mut self) {
        if let Some(worker) = self.1.take() {
            self.0.store(true, SeqCst);
            let _ = worker.join();
        }
    }
}
fn listen(rt: &Core, record: bool, source: &str) -> Result<()> {
    let mut transport = Transport(rt.listen_stop.clone(), None);
    let (tx, rx) = mpsc::sync_channel(180);
    let _stream = if source == "pc" {
        Some(local(tx)?)
    } else {
        let r = rt.clone();
        let source = source.to_owned();
        transport.1 = Some(thread::spawn(move || {
            if let Err(e) = phone::stream(&r, &source, &tx) {
                let _ = tx.send(Err(e));
            }
        }));
        None
    };
    let start = Instant::now();
    let mut phrases = Phrases::new();
    let mut data = vec![];
    let mut rate = 16000;
    let mut last = None;
    let mut ready: Option<Instant> = None;
    let mut draft: Option<Draft> = None;
    loop {
        check(&rt.listen_stop)?;
        if record && (rt.finish.load(SeqCst) || start.elapsed().as_secs() >= 90) {
            rt.emit("listening", json!("Распознаю локально…"));
            drop(_stream);
            drop(rx);
            let text = transcribe(&data, rate, &rt.listen_stop)?;
            check(&rt.listen_stop)?;
            rt.emit("dictation", json!(text));
            return Ok(());
        }
        let (stamp, hz, chunk) = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(pkt) => pkt?,
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Микрофон отключён"),
            _ => continue,
        };
        if last.is_none() {
            rt.emit("paired", V::Null)
        }
        if record {
            data.extend(chunk);
            rate = hz;
            last = Some(stamp);
            continue;
        }
        if last.is_some_and(|x| stamp.duration_since(x) > Duration::from_millis(450)) {
            phrases = Phrases::new()
        }
        last = Some(stamp);
        if stamp.elapsed() > Duration::from_secs(3) {
            continue;
        }
        let mut finished = phrases.feed(hz, &chunk, stamp);
        if finished.is_empty() {
            match phrases.draft() {
                Some(pcm) => {
                    // Longer speech after a pause makes the earlier draft useless.
                    if draft.as_ref().is_none_or(|d| d.voiced != phrases.voiced) {
                        draft = Some(Draft::new(pcm.to_vec(), phrases.voiced))
                    }
                    let whole = draft
                        .as_ref()
                        .and_then(Draft::peek)
                        .is_some_and(|text| complete(rt, &text));
                    if whole {
                        finished.push((phrases.start, phrases.take()))
                    }
                }
                None if phrases.phrase.is_empty() => draft = None,
                None => (),
            }
        }
        for (began, pcm) in finished {
            rt.emit("listening", json!("Распознаю локально…"));
            let known = draft.take().filter(|d| d.covers(pcm.len()));
            let text = match known
                .map(|d| d.wait(&rt.listen_stop))
                .unwrap_or_else(|| transcribe(&pcm, 16000, &rt.listen_stop))
            {
                Err(e)
                    if ["no speech", "no-speech"]
                        .iter()
                        .any(|v| e.to_string().to_lowercase().contains(v)) =>
                {
                    String::new()
                }
                r => r?,
            };
            check(&rt.listen_stop)?;
            rt.emit("listening", V::Null);
            let d = rt.lock();
            if began < d.ignore || text.is_empty() {
                continue;
            }
            if halted(s(&d.options, "halt"), &text) {
                drop(d);
                ready = None;
                rt.cancel();
                rt.note("Голосовая отмена");
                continue;
            }
            if let Some(p) = &d.ask {
                if let Some(options) = &p.choices {
                    if began >= p.since {
                        let reply = if p.free {
                            answer(s(&d.options, "wake"), &text, options)
                        } else {
                            choice(&text, options)
                        };
                        if let Some(v) = reply {
                            let _ = p.tx.send(v);
                        }
                    }
                    continue;
                }
            }
            let paused = d.busy && d.paused && d.ask.is_none();
            // After a call during a task there is more time to think.
            let window = Duration::from_secs(if paused { 30 } else { 8 });
            let active = ready.is_some_and(|t| t >= d.ignore && began <= t + window);
            let action = activate(
                s(&d.options, "wake"),
                &text,
                active,
                (d.busy || d.ask.is_some()) && !paused,
            );
            let asking = d.ask.is_some();
            drop(d);
            match action {
                Action::Ready => {
                    ready = Some(Instant::now());
                    rt.emit("ready", V::Null)
                }
                Action::Hold if asking => (),
                Action::Hold => {
                    rt.hold();
                    ready = Some(Instant::now())
                }
                Action::Task(cmd) if paused && word(&cmd, &GO) => {
                    ready = None;
                    rt.note("Продолжаю");
                    rt.resume()
                }
                Action::Task(cmd) if paused && word(&cmd, &NO) => {
                    ready = None;
                    rt.cancel();
                    rt.note("Голосовая отмена")
                }
                Action::Task(cmd) => {
                    ready = None;
                    let result = if rt.lock().busy {
                        rt.steer(&cmd)
                    } else {
                        rt.start(&cmd, true).map(drop)
                    };
                    if let Err(e) = result {
                        rt.note(e)
                    }
                }
                Action::None => (),
            }
        }
    }
}
pub fn toggle(rt: &Core, mode: &str, source: &str) -> Result<()> {
    let mut d = rt.lock();
    if mode == "off" {
        rt.listen_stop.store(true, SeqCst);
        return Ok(());
    }
    if d.mic == "record" && mode == "record" {
        rt.finish.store(true, SeqCst);
        return Ok(());
    }
    ensure!(
        d.mic.is_empty() && d.ask.is_none() && !d.busy,
        "Заверши текущую операцию"
    );
    ensure!(matches!(mode, "record" | "voice"), "Режим записи");
    ensure!(
        health::speech(),
        "Для голоса нужен bin\\hex.exe. Команды можно вводить текстом"
    );
    d.mic = mode.into();
    d.source = source.into();
    d.ignore = Instant::now();
    rt.listen_stop.store(false, SeqCst);
    rt.finish.store(false, SeqCst);
    let r = rt.clone();
    let source = source.to_owned();
    let record = mode == "record";
    thread::spawn(move || {
        let result = listen(&r, record, &source);
        if let Err(e) = result {
            if e.to_string() != "Отменено" {
                r.note(format!("Микрофон · {e:#}"))
            }
        }
        r.listen_stop.store(true, SeqCst);
        r.lock().mic.clear();
        r.emit("listening", V::Null);
        r.emit("paired", V::Null);
        r.sync()
    });
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wake() {
        assert_eq!(
            activate("Мой Ёж", "мой еж, Привет", false, false),
            Action::Task("Привет".into())
        );
        assert_eq!(activate("Мой Ёж", "мой ежик", false, false), Action::None);
        assert_eq!(
            activate("Дипсик", "DeepSeek, стоп!", false, true),
            Action::Task("стоп!".into())
        );
        assert_eq!(activate("Дипсик", "Привет", true, true), Action::None);
        assert_eq!(activate("Дипсик", "Дипсик", false, true), Action::Hold);
        assert_eq!(activate("DeepSeek", "Дипсик!", false, true), Action::Hold);
        assert_eq!(
            activate("Дипсик", "Дипсик, лучше в Блокноте", false, true),
            Action::Task("лучше в Блокноте".into())
        );
        assert_eq!(activate("Дипсик", "Dipsic.", false, false), Action::Ready);
        assert_eq!(choice("Эксель", &["WSL".into(), "Excel".into()]), None);
    }
    #[test]
    fn answers() {
        let options = ["Попробовать ещё раз".into(), "Остановить".into()];
        for (text, list, expected) in [
            (
                "Попробовать еще раз.",
                &options[..],
                Some("Попробовать ещё раз"),
            ),
            ("второй", &options, Some("Остановить")),
            ("Дипсик, первый", &options, Some("Попробовать ещё раз")),
            (
                "Дипсик, открой через поиск",
                &options,
                Some("открой через поиск"),
            ),
            ("Пойдём обедать", &options, None),
            ("Пойдём обедать", &[], None),
            (
                "Дипсик, мой второй аккаунт",
                &[],
                Some("мой второй аккаунт"),
            ),
        ] {
            assert_eq!(answer("Дипсик", text, list).as_deref(), expected, "{text}")
        }
    }
    #[test]
    fn paused_words() {
        assert!(word("Продолжай.", &GO) && word("Всё нормально", &GO));
        assert!(word("Стоп!", &NO) && !word("Стоп музыку", &NO));
        assert!(!word("Продолжай, но в Блокноте", &GO));
        // During the pause the next phrase needs no wake word.
        assert_eq!(
            activate("Дипсик", "Лучше открой почту", true, false),
            Action::Task("Лучше открой почту".into())
        );
    }
    #[test]
    fn stop_phrase() {
        for (halt, text, expected) in [
            ("Стоп, Дипсик", "Стоп Дипсик.", true),
            ("Стоп, Дипсик", "стоп, DeepSeek!", true),
            ("Стоп, Дипсик", "Стоп, Дипсик, это не то", false),
            ("Стоп, Дипсик", "Стоп", false),
            // The English defaults understand the same Russian speech.
            ("Stop, DeepSeek", "Стоп, Дипсик.", true),
            ("Stop, DeepSeek", "Стоп", false),
            ("Всё, хватит", "все хватит", true),
            ("Комета, отбой", "Комета отбой", true),
            ("", "", false),
        ] {
            assert_eq!(halted(halt, text), expected, "{halt} / {text}")
        }
        assert_eq!(
            activate(
                "Привет, Комета",
                "Привет Комета, открой почту",
                false,
                false
            ),
            Action::Task("открой почту".into())
        );
    }
    #[test]
    #[ignore = "uses local WAV and GigaAM"]
    fn recordings() -> Result<()> {
        for n in 1..=4 {
            let mut reader = hound::WavReader::open(root().join(format!("bin/wake{n}.wav")))?;
            let rate = reader.spec().sample_rate;
            let mut samples = vec![0; rate as usize / 2];
            samples.extend(reader.samples::<i16>().collect::<Result<Vec<_>, _>>()?);
            samples.extend(vec![0; rate as usize * 3 / 2]);
            let mut p = Phrases::new();
            let events = samples
                .chunks(662)
                .flat_map(|b| p.feed(rate, b, Instant::now()))
                .collect::<Vec<_>>();
            assert_eq!(events.len(), 1);
            let text = transcribe(&events[0].1, 16000, &AtomicBool::new(false))?;
            assert!(matches!(
                (n, activate("Дипсик", &text, false, false)),
                (1, Action::Ready) | (2..=4, Action::Task(_))
            ))
        }
        Ok(())
    }
}
