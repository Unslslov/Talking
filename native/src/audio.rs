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
    capture_device(dev, out)
}
pub(crate) fn capture_device(dev: cpal::Device, out: Output) -> Result<cpal::Stream> {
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
/// Any microphone rate becomes 16 kHz. Sounds above 8 kHz are filtered out:
/// otherwise they would turn into noise inside the speech.
struct Resampler {
    rate: u32,
    /// Weights for every position of an output sample between input samples.
    table: Vec<Vec<f32>>,
    line: VecDeque<f32>,
    phase: usize,
}
impl Resampler {
    fn new(rate: u32) -> Self {
        let common = {
            let (mut a, mut b) = (rate, speech::RATE);
            while b > 0 {
                (a, b) = (b, a % b)
            }
            a
        };
        let steps = (speech::RATE / common) as usize;
        let cut = 0.94 * f64::from(speech::RATE.min(rate)) / f64::from(rate);
        let half = (16. / cut).ceil();
        let table = (0..steps)
            .map(|step| {
                let shift = step as f64 / steps as f64;
                let row: Vec<f64> = (0..2 * half as usize)
                    .map(|i| {
                        let x = i as f64 - half + 1. - shift;
                        let angle = std::f64::consts::PI * x * cut;
                        let wave = if x == 0. { 1. } else { angle.sin() / angle };
                        wave * (0.5 + 0.5 * (std::f64::consts::PI * x / (half + 1.)).cos())
                    })
                    .collect();
                let sum: f64 = row.iter().sum();
                row.iter().map(|v| (v / sum) as f32).collect()
            })
            .collect::<Vec<Vec<f32>>>();
        Self {
            rate,
            line: vec![0.; 2 * half as usize].into(),
            table,
            phase: 0,
        }
    }
    fn feed(&mut self, data: &[i16]) -> Vec<i16> {
        if self.rate == speech::RATE {
            return data.to_vec();
        }
        let steps = self.table.len();
        let step = self.rate as usize * steps / speech::RATE as usize;
        let mut out = vec![];
        for &x in data {
            self.line.pop_front();
            self.line.push_back(f32::from(x));
            // The phase is counted in parts of one input sample.
            while self.phase < steps {
                let sum: f32 = self
                    .line
                    .iter()
                    .zip(&self.table[self.phase])
                    .map(|(a, b)| a * b)
                    .sum();
                out.push(sum.round() as i16);
                self.phase += step
            }
            self.phase -= steps
        }
        out
    }
}
pub(crate) struct Phrases {
    limit: usize,
    vad: Vad,
    input: Resampler,
    frame: Vec<i16>,
    before: VecDeque<Vec<i16>>,
    recent: VecDeque<bool>,
    phrase: Vec<i16>,
    voiced: usize,
    quiet: usize,
    start: Instant,
}
impl Phrases {
    pub(crate) fn captions() -> Self {
        Self {
            limit: 16000 * 8,
            ..Self::new()
        }
    }
    pub(crate) fn new() -> Self {
        Self {
            limit: 16000 * 45,
            vad: Vad::new_with_rate_and_mode(
                webrtc_vad::SampleRate::Rate16kHz,
                VadMode::Aggressive,
            ),
            input: Resampler::new(speech::RATE),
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
    pub(crate) fn feed(
        &mut self,
        rate: u32,
        data: &[i16],
        stamp: Instant,
    ) -> Vec<(Instant, Vec<i16>)> {
        let mut done = vec![];
        if self.input.rate != rate {
            self.input = Resampler::new(rate)
        }
        for sample in self.input.feed(data) {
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
                if self.quiet >= 28 || self.phrase.len() >= self.limit {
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
        done
    }
}
/// Recognition started during a pause, before the end of the phrase is certain.
struct Draft {
    voiced: usize,
    len: usize,
    stop: Flag,
    text: Arc<Mutex<Option<Result<String, String>>>>,
    /// Its text has already been looked at.
    seen: bool,
}
impl Draft {
    fn new(device: String, pcm: Vec<i16>, voiced: usize) -> Self {
        let d = Self {
            voiced,
            len: pcm.len(),
            stop: Flag::default(),
            text: Default::default(),
            seen: false,
        };
        let (stop, text) = (d.stop.clone(), d.text.clone());
        thread::spawn(move || {
            if stop.load(SeqCst) {
                return;
            }
            let r = speech::read(&device, &pcm).map_err(|e| format!("{e:#}"));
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
        return d.busy || d.ask.is_some();
    }
    if d.ask.is_some() {
        return false;
    }
    match meaning(&d, text, false, d.busy) {
        // Every moment counts while the agent acts.
        Action::Hold => true,
        Action::Task(cmd) | Action::Chat(cmd) => !d.busy && d.mode == "computer" && pc::known(&cmd),
        _ => false,
    }
}
/// Whether a phrase without the wake word may be meant for Talking. It is so for
/// as long as Conversation is on: a switch that is on must never be deaf.
pub fn chatting(d: &State) -> bool {
    d.options["talk"] == true && d.mic == "voice"
}
/// Changes one of the two reasons to listen and tells whether the microphone may
/// be turned off. The other reason stays as it was.
fn enough(mic: &str, named: &mut bool, talk: &mut bool, about_talk: bool, on: bool) -> bool {
    *(if about_talk { &mut *talk } else { &mut *named }) = on;
    mic == "voice" && !*named && !*talk
}
/// Turns on or off one of the two reasons to listen: the wake word or a
/// conversation. The microphone is on while there is at least one of them.
pub fn attend(rt: &Core, talk: bool, on: bool, source: &str) -> Result<()> {
    if on {
        let begin = Instant::now();
        loop {
            let (mic, closing) = (rt.lock().mic.clone(), rt.listen_stop.load(SeqCst));
            if mic == "voice" && !closing {
                break;
            }
            if mic.is_empty() {
                toggle(rt, "voice", source)?;
                break;
            }
            // The previous recording needs a moment to end.
            ensure!(
                (closing || mic == "answer") && begin.elapsed() < Duration::from_secs(6),
                "Заверши текущую операцию"
            );
            rt.listen_stop.store(true, SeqCst);
            thread::sleep(Duration::from_millis(20))
        }
    }
    let mut d = rt.lock();
    let (mut named, mut chat) = (d.named, d.options["talk"] == true);
    if enough(&d.mic, &mut named, &mut chat, talk, on) {
        rt.listen_stop.store(true, SeqCst)
    }
    d.named = named;
    d.options["talk"] = json!(chat);
    drop(d);
    if !chat {
        if loopback::sharing(rt) {
            loopback::stop(rt)
        }
        rt.silence()
    }
    rt.sync();
    Ok(())
}
const TRIM: &str = " \t\r\n.,:;!?…—–-»\"";
#[derive(Debug, PartialEq)]
enum Action {
    None,
    Ready,
    /// Only the wake word during a task.
    Hold,
    Task(String),
    /// Words in an open conversation, without the wake word.
    Chat(String),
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
const GO: [&str; 16] = [
    "continue",
    "go on",
    "go ahead",
    "keep going",
    "carry on",
    "proceed",
    "never mind",
    "nothing",
    "it's fine",
    "продолжай",
    "продолжить",
    "продолжаем",
    "дальше",
    "ничего",
    "все нормально",
    "работай",
];
/// Bare words that end a paused task. Outside a pause only the stop phrase does.
/// Sounds of thinking and nodding.
const HUM: [&str; 18] = [
    "um", "uh", "hmm", "mm", "mhm", "well", "so", "ну", "э", "эм", "мм", "хм", "угу", "ага", "так",
    "а", "и", "вот",
];
/// In a conversation this makes the agent wait. It does not end the task.
const WAIT: [&str; 14] = [
    "wait",
    "wait a second",
    "hold on",
    "pause",
    "stop",
    "one moment",
    "стоп",
    "стой",
    "подожди",
    "погоди",
    "пауза",
    "секунду",
    "стоп подожди",
    "стоп, подожди",
];
/// Ends the conversation when there is no task.
const BYE: [&str; 16] = [
    "thanks",
    "thank you",
    "that's all",
    "bye",
    "goodbye",
    "спасибо",
    "спасибо большое",
    "все спасибо",
    "все, спасибо",
    "это все",
    "это все, спасибо",
    "на этом все",
    "пока",
    "хватит",
    "закончили",
    "отбой",
];
const NO: [&str; 12] = [
    "stop",
    "stop it",
    "cancel",
    "cancel it",
    "enough",
    "that's enough",
    "стоп",
    "отмена",
    "отмени",
    "остановись",
    "хватит",
    "не надо",
];
/// Words that stop, words that only ask to wait, and what people say around them.
const STOPS: [&str; 19] = [
    "стоп",
    "стой",
    "стопе",
    "стопни",
    "стопай",
    "остановись",
    "остановитесь",
    "остановка",
    "хватит",
    "прекрати",
    "прекращай",
    "перестань",
    "отмена",
    "отмени",
    "отбой",
    "stop",
    "cancel",
    "enough",
    "halt",
];
const WAITS: [&str; 11] = [
    "подожди",
    "погоди",
    "обожди",
    "пауза",
    "секунду",
    "секундочку",
    "минуту",
    "минутку",
    "wait",
    "pause",
    "hold",
];
const AROUND: [&str; 24] = [
    "короче",
    "все",
    "блин",
    "блять",
    "бля",
    "сука",
    "слушай",
    "пожалуйста",
    "говорю",
    "я",
    "ты",
    "же",
    "да",
    "нет",
    "ой",
    "ок",
    "окей",
    "okay",
    "ok",
    "please",
    "just",
    "it",
    "on",
    "a",
];
pub(crate) fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
/// "Стоп, так, стоп, короче" is a stop, "стоп музыку" is a request. True means
/// that the user wants it to end, false that it should only wait.
fn brake(text: &str) -> Option<bool> {
    let all = tokens(text);
    let stop = |w: &&String| STOPS.contains(&w.as_str());
    let pause = |w: &&String| WAITS.contains(&w.as_str());
    let (stops, waits) = (
        all.iter().filter(stop).count(),
        all.iter().filter(pause).count(),
    );
    let rest: Vec<_> = all.iter().filter(|w| !stop(w) && !pause(w)).collect();
    let empty = |w: &&String| HUM.contains(&w.as_str()) || AROUND.contains(&w.as_str());
    if stops + waits > 0 && rest.iter().all(empty) {
        // "Стоп, подожди" asks to wait.
        return Some(stops > 0 && waits == 0);
    }
    word(text, &WAIT).then_some(false)
}
fn word(text: &str, list: &[&str]) -> bool {
    let text = text.to_lowercase().replace('ё', "е").replace('’', "'");
    list.contains(&text.trim_matches(|c: char| !c.is_alphanumeric()))
}
/// The user's stop word or phrase stops the task wherever it is in what has been
/// said, whatever the other words are.
pub fn halted(halt: &str, text: &str) -> bool {
    let pattern = spoken(halt);
    let edge = r"[^\p{L}\p{N}]";
    !pattern.is_empty()
        && Regex::new(&format!("(?i)(^|{edge}){pattern}($|{edge})"))
            .unwrap()
            .is_match(&text.replace(['ё', 'Ё'], "е"))
}
/// The same while the phrase is still going on: the last word may be only a
/// beginning of a longer one.
fn halting(halt: &str, text: &str) -> bool {
    let known = text.trim_end().rsplit_once(|c: char| !c.is_alphanumeric());
    known.is_some_and(|(head, _)| halted(halt, head))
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
/// Speech recognition hears one of these as the other, so the word alone does not
/// confirm anything.
const MIXED: [&str; 2] = ["WSL", "Excel"];
fn choice(text: &str, options: &[String]) -> Option<String> {
    let x = text
        .to_lowercase()
        .trim_matches(|c| TRIM.contains(c))
        .replace('ё', "е");
    let x = Regex::new(
        r"^(?:(?:нет|no),? )?(?:я сказал[а]?|я имел в виду|я имела в виду|выбираю|вариант|i said|i meant|i mean|i choose|option|the) ",
    )
    .unwrap()
        .replace(&x, "");
    if matches!(
        &*x,
        "стоп" | "отмена" | "отмени" | "остановись" | "не надо" | "stop" | "cancel"
    ) {
        return Some(String::new());
    }
    if options.is_empty() {
        return Some(text.trim().to_owned());
    }
    // The option itself comes before its number: "3" may be the second one.
    let same = |v: &str| squash(v) == squash(&x);
    // The user may read the options in another language.
    let listed = options.iter().find(|v| same(v) || same(&tr(v)));
    if let Some(v) = listed.filter(|_| options != MIXED) {
        return Some(v.clone());
    }
    for (i, words) in [
        "один первый первое первую первая раз 1 one first",
        "два второй второе вторую вторая 2 two second",
        "три третий третье третью третья 3 three third",
    ]
    .into_iter()
    .enumerate()
    {
        if words.split_whitespace().any(|w| {
            w == x
                .trim_end_matches(" вариант")
                .trim_end_matches(" option")
                .trim_end_matches(" one")
        }) {
            return options.get(i).cloned();
        }
    }
    if options == MIXED {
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
    None
}
/// Only letters and digits: "18 24" is the same as "1824".
fn squash(text: &str) -> String {
    let text = text.to_lowercase().replace('ё', "е");
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}
/// An option inside a longer answer: "let it be 18 24". Two different options in
/// one phrase, or a "not", are for the model to understand.
fn within(text: &str, options: &[String]) -> Option<String> {
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric())
        .map(squash)
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() > 12
        || words
            .iter()
            .any(|w| matches!(w.as_str(), "не" | "not" | "кроме" | "except"))
    {
        return None;
    }
    let holds = |option: &str| {
        let whole = squash(option);
        !whole.is_empty()
            && (0..words.len())
                .any(|i| (i + 1..=words.len()).any(|j| words[i..j].concat() == whole))
    };
    let mut found = options.iter().filter(|v| holds(v) || holds(&tr(v)));
    found.next().filter(|_| found.next().is_none()).cloned()
}
/// The question has just been asked and Talking listens for the answer, so the
/// next words are the answer whatever they are.
fn expects(d: &State, asked: Instant) -> bool {
    chatting(d) || d.mic == "answer" || d.aloud && asked.elapsed() < Duration::from_secs(30)
}
/// A reply in any words, except for humming.
fn reply(wake: &str, text: &str, options: &[String]) -> Option<String> {
    if let Some(v) = answer(wake, text, options) {
        return Some(v);
    }
    if options == MIXED {
        return None;
    }
    within(text, options).or_else(|| remark(text))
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
    let mut spoke = start;
    let device = speech::device(&rt.lock().options);
    load(rt, device.clone());
    let mut phrases = Phrases::new();
    let mut input = Resampler::new(speech::RATE);
    let mut data = vec![];
    let mut last = None;
    let mut ready: Option<Instant> = None;
    let mut draft: Option<Draft> = None;
    let mut hearing: Option<Hearing> = None;
    let mut hush: Option<Instant> = None;
    loop {
        check(&rt.listen_stop)?;
        // A question left alone must not listen to the room for hours.
        if rt.lock().mic == "answer" && spoke.elapsed() > Duration::from_secs(40) {
            return Ok(());
        }
        if record && (rt.finish.load(SeqCst) || start.elapsed().as_secs() >= 90) {
            rt.emit("listening", json!(tr("Распознаю локально…")));
            drop(_stream);
            drop(rx);
            ensure!(data.len() > 1600, "Пустая запись");
            let text = speech::read(&device, &data)?;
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
            if input.rate != hz {
                input = Resampler::new(hz)
            }
            data.extend(input.feed(&chunk));
            last = Some(stamp);
            let h = hearing.get_or_insert_with(|| Hearing::new(&device));
            h.feed(&data);
            if let Some(text) = h.news() {
                h.show(rt, &text)
            }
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
        // The rest of a phrase with the stop word means nothing any more.
        if let Some(since) = hush {
            let silent = phrases.phrase.is_empty() && since.elapsed() > Duration::from_millis(900);
            if silent || !finished.is_empty() {
                hush = None
            }
            continue;
        }
        if finished.is_empty() {
            if phrases.phrase.is_empty() {
                draft = None;
                if let Some(h) = hearing.take() {
                    h.drop(rt)
                }
            } else {
                spoke = Instant::now();
                let h = hearing.get_or_insert_with(|| {
                    agent::forget(rt);
                    Hearing::new(&device)
                });
                h.feed(&phrases.phrase);
                if let Some(text) = h.news() {
                    if !rt.interrupt(&text, phrases.start) {
                        overhear(rt, h, &text, &phrases, ready)
                    }
                }
                // The stop word does not wait for the end of the phrase.
                let halt = {
                    let d = rt.lock();
                    let halt = s(&d.options, "halt");
                    (d.busy || d.ask.is_some())
                        && (halting(halt, &h.text) || phrases.quiet >= 5 && halted(halt, &h.text))
                };
                if halt {
                    hush = Some(Instant::now());
                    finished.push((phrases.start, phrases.take()))
                }
            }
        }
        if finished.is_empty() {
            if let Some(pcm) = phrases.draft() {
                // Longer speech after a pause makes the earlier draft useless.
                if draft.as_ref().is_none_or(|d| d.voiced != phrases.voiced) {
                    draft = Some(Draft::new(device.clone(), pcm.to_vec(), phrases.voiced))
                }
                let d = draft.as_mut().unwrap();
                if let Some(text) = d.peek().filter(|_| !d.seen) {
                    d.seen = true;
                    if complete(rt, &text) {
                        finished.push((phrases.start, phrases.take()))
                    } else if let Some(h) = &mut hearing {
                        foresee(rt, h, &text, phrases.start, ready)
                    }
                }
            }
        }
        for (began, pcm) in finished {
            let known = draft.take().filter(|d| d.covers(pcm.len()));
            let heard = hearing.take();
            if heard.as_ref().is_none_or(|h| h.shown.is_empty()) {
                rt.emit("listening", json!(tr("Распознаю локально…")))
            }
            let halt = s(&rt.lock().options, "halt").to_owned();
            let text = match (&heard, known) {
                (Some(h), None) if halted(&halt, &h.text) => h.text.clone(),
                (_, Some(d)) => d.wait(&rt.listen_stop)?,
                _ => speech::read(&device, &pcm)?,
            };
            check(&rt.listen_stop)?;
            rt.emit("listening", V::Null);
            let held = heard.is_some_and(|h| h.held);
            if !react(rt, &text, began, held, &mut ready) && held {
                // It was only nearby talk, so the task goes on.
                rt.resume()
            }
        }
    }
}
/// Loads the model while the microphone is already listening.
fn load(rt: &Core, device: String) {
    let rt = rt.clone();
    thread::spawn(move || {
        if speech::loaded(&device) {
            return;
        }
        rt.emit("listening", json!(tr("Загружаю модель речи…")));
        let result = speech::warm(&device);
        rt.emit("listening", V::Null);
        // A failure is reported by the first recognition.
        if result.is_ok() && device == "gpu" && speech::gpu() == Some(false) {
            rt.note("Видеокарта не подошла, распознаю на процессоре")
        }
    });
}
/// A phrase that is still being spoken.
struct Hearing {
    live: speech::Live,
    fed: usize,
    text: String,
    shown: String,
    /// The agent has stopped at its name and waits for the rest.
    held: bool,
    opened: bool,
    asked: usize,
}
impl Hearing {
    fn new(device: &str) -> Self {
        Self {
            live: speech::Live::new(device),
            fed: 0,
            text: String::new(),
            shown: String::new(),
            held: false,
            opened: false,
            asked: 0,
        }
    }
    fn feed(&mut self, phrase: &[i16]) {
        self.live.feed(&phrase[self.fed.min(phrase.len())..]);
        self.fed = phrase.len()
    }
    /// The text, if new words have appeared.
    fn news(&mut self) -> Option<String> {
        let text = self.live.text();
        (text != self.text).then(|| {
            self.text.clone_from(&text);
            text
        })
    }
    /// Shows the last words of a phrase meant for Talking.
    fn show(&mut self, rt: &Runtime, text: &str) {
        let count = text.chars().count();
        let mut tail: String = text.chars().skip(count.saturating_sub(44)).collect();
        if count > 44 {
            let word = tail.find(' ').unwrap_or(0);
            tail = format!("…{}", &tail[word..])
        }
        if !tail.is_empty() && tail != self.shown {
            rt.emit("hearing", json!(tail));
            self.shown = tail
        }
    }
    fn drop(self, rt: &Runtime) {
        if !self.shown.is_empty() {
            rt.emit("listening", V::Null)
        }
        if self.held {
            rt.resume()
        }
    }
}
/// After a call during a task there is more time to think.
fn expected(d: &State, began: Instant, ready: Option<Instant>) -> bool {
    let window = Duration::from_secs(if d.busy && d.paused { 30 } else { 8 });
    ready.is_some_and(|t| t >= d.ignore && began <= t + window)
}
/// Words worth an answer. Nodding and thinking aloud are not.
fn remark(text: &str) -> Option<String> {
    let v = text.trim_matches(|c| TRIM.contains(c));
    let letters = v.chars().filter(|c| c.is_alphanumeric()).count();
    (letters > 1 && !word(v, &HUM)).then(|| v.to_owned())
}
/// What the phrase means now: a call by name, a request, or a part of the conversation.
fn meaning(d: &State, text: &str, active: bool, busy: bool) -> Action {
    match activate(s(&d.options, "wake"), text, active, busy) {
        Action::None if chatting(d) => remark(text).map_or(Action::None, Action::Chat),
        a => a,
    }
}
/// Acts on words before the phrase is over.
fn overhear(rt: &Core, h: &mut Hearing, text: &str, phrases: &Phrases, ready: Option<Instant>) {
    let d = rt.lock();
    if loopback::sharing(rt) || phrases.start < d.ignore {
        return;
    }
    let active = expected(&d, phrases.start, ready);
    let asking = d.ask.is_some();
    let paused = d.busy && d.paused && !asking;
    let working = d.busy && !paused && !asking;
    let action = meaning(&d, text, active, (d.busy || asking) && !paused);
    let choices = d.ask.as_ref().is_some_and(|p| p.choices.is_some());
    let free = !d.busy
        && !asking
        && d.mode == "computer"
        && !rt.playback.lock().unwrap().overlaps(phrases.start);
    drop(d);
    match action {
        Action::None if choices => h.show(rt, text),
        // Long talk without the wake word is not for Talking.
        Action::None if phrases.phrase.len() > 16000 * 4 && !active => h.live.end(),
        Action::None | Action::Ready => (),
        Action::Hold | Action::Task(_) if working => {
            h.held = true;
            rt.hold()
        }
        Action::Hold => (),
        // A stop works before the phrase is over.
        Action::Chat(cmd) if working && brake(&cmd).is_some() => {
            h.show(rt, &cmd);
            h.held = true;
            rt.hold()
        }
        // The task goes on: the words may be meant for someone else.
        Action::Chat(cmd) if working || asking => h.show(rt, &cmd),
        Action::Task(cmd) | Action::Chat(cmd) => {
            h.show(rt, &cmd);
            if let Some(head) = beginning(&cmd).filter(|_| free && !h.opened) {
                h.opened = true;
                agent::early(rt, head)
            }
        }
    }
}
/// The finished start of a longer command: "open Notepad" in "open Notepad and write".
fn beginning(cmd: &str) -> Option<&str> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^(.+?)(?:,\s|,?\s+(?:и|а|затем|потом|and|then)\s)").unwrap()
    });
    let head = re.captures(cmd)?.get(1)?.as_str();
    pc::known(head).then_some(head)
}
/// At a short pause the command may be complete. The model starts to read it,
/// and the answer is used if nothing else is said.
fn foresee(rt: &Core, h: &mut Hearing, text: &str, began: Instant, ready: Option<Instant>) {
    let d = rt.lock();
    if d.busy
        || d.ask.is_some()
        || began < d.ignore
        || loopback::sharing(rt)
        || h.asked > 1
        || rt.playback.lock().unwrap().overlaps(began)
    {
        return;
    }
    let action = meaning(&d, text, expected(&d, began, ready), false);
    if matches!(&action,Action::Task(cmd)|Action::Chat(cmd) if clear_answer(cmd)||plan_command(cmd).is_some())
    {
        return;
    }
    drop(d);
    match action {
        Action::Task(cmd) => {
            h.asked += 1;
            agent::ahead(rt, &cmd, false)
        }
        Action::Chat(cmd) if !word(&cmd, &BYE) => {
            h.asked += 1;
            agent::ahead(rt, &cmd, true)
        }
        _ => (),
    }
}
/// Acts on a finished phrase. Returns false if it was not for Talking.
type StepEdit = (usize, Option<String>);
fn step_number(s: &str) -> Option<usize> {
    let s = s.to_lowercase().replace('ё', "е");
    [
        "первый",
        "второй",
        "третий",
        "четвертый",
        "пятый",
        "шестой",
        "седьмой",
        "восьмой",
    ]
    .iter()
    .position(|v| *v == s)
    .map(|i| i + 1)
    .or_else(|| s.parse().ok())
}
fn clear_answer(text: &str) -> bool {
    matches!(
        tokens(text).join(" ").as_str(),
        "очисти ответ" | "убери ответ" | "скрой ответ" | "clear answer" | "clear the answer"
    )
}
#[test]
fn exact_clear_answer() {
    assert!(clear_answer("Очисти ответ!"));
    assert!(!clear_answer("Очисти ответ и файлы"));
    assert!(!clear_answer("Убери стрелку"));
}
fn plan_command(text: &str) -> Option<Vec<StepEdit>> {
    let re=Regex::new(r"(?i)^(измени|замени|удали|убери|edit|remove|delete) (?:(?:шаг|step) (\w+)|(\w+) шаг)(?:[\s,:—-]+(.*))?$").ok()?;
    let caps = re.captures(text.trim().trim_end_matches(['.', '!', '?']))?;
    let n = step_number(caps.get(2).or_else(|| caps.get(3))?.as_str())?;
    let rest = caps.get(4).map_or("", |v| v.as_str()).trim();
    if matches!(
        caps[1].to_lowercase().as_str(),
        "удали" | "убери" | "remove" | "delete"
    ) {
        return rest.is_empty().then_some(vec![(n, None)]);
    }
    let tail = Regex::new(r"(?i),?\s+(?:а|и) (\w+)(?: шаг)? (?:вообще )?(?:убери|удали)$").ok()?;
    if let Some(t) = tail.captures(rest) {
        return Some(vec![
            (n, Some(rest[..t.get(0)?.start()].trim().to_owned())),
            (step_number(&t[1])?, None),
        ]);
    }
    Some(vec![(n, Some(rest.into()))])
}
#[test]
fn edit_commands() {
    assert_eq!(
        plan_command("Измени четвёртый шаг, сохрани в DOCX, а пятый вообще убери."),
        Some(vec![(4, Some("сохрани в DOCX".into())), (5, None)])
    );
    assert_eq!(plan_command("удали шаг 3"), Some(vec![(3, None)]));
    assert!(plan_command("удали файлы 3").is_none());
}
fn react(rt: &Core, text: &str, began: Instant, held: bool, ready: &mut Option<Instant>) -> bool {
    if rt.interrupt(text, began) {
        return false;
    }
    let d = rt.lock();
    if began < d.ignore || text.is_empty() {
        return false;
    }
    let local = activate(
        s(&d.options, "wake"),
        text,
        expected(&d, began, *ready),
        false,
    );
    if d.ask.is_none()
        && (matches!(&local,Action::Task(cmd) if clear_answer(cmd))
            || (chatting(&d) && clear_answer(text)))
    {
        drop(d);
        *ready = None;
        rt.hide();
        rt.emit("clear_answer", V::Null);
        return true;
    }
    if let Action::Task(cmd) = local {
        if let Some(edits) = plan_command(&cmd).filter(|_| !loopback::sharing(rt)) {
            drop(d);
            *ready = None;
            match rt.spaces.spoken_plan(edits, began) {
                Ok(()) => {
                    rt.note("Правки приняты для проверки");
                    rt.sync();
                }
                Err(e) => rt.note(e),
            }
            return true;
        }
    }
    if loopback::sharing(rt) {
        if halted(s(&d.options, "halt"), text) {
            drop(d);
            loopback::stop(rt);
            return true;
        }
        let addressed = match activate(
            s(&d.options, "wake"),
            text,
            expected(&d, began, *ready),
            false,
        ) {
            Action::Ready => {
                *ready = Some(Instant::now());
                rt.emit("ready", V::Null);
                return true;
            }
            Action::Task(cmd) => Some(cmd),
            _ => None,
        };
        *ready = None;
        if chatting(&d) && d.ask.is_none() && remark(text).is_some() {
            loopback::microphone(rt, text, began, addressed);
        }
        return true;
    }
    if halted(s(&d.options, "halt"), text) {
        if d.busy || d.ask.is_some() {
            drop(d);
            *ready = None;
            rt.cancel();
            rt.note("Голосовая отмена");
            return true;
        }
        // Said once more after the task has already stopped.
        let echo = d
            .stopped
            .is_some_and(|t| t.elapsed() < Duration::from_secs(8));
        if echo || tokens(text).len() == tokens(s(&d.options, "halt")).len() {
            return true;
        }
    }
    if let Some(p) = &d.ask {
        if let Some(options) = &p.choices {
            if began >= p.since {
                let reply = if expects(&d, p.since) {
                    reply(s(&d.options, "wake"), text, options)
                } else if p.free {
                    answer(s(&d.options, "wake"), text, options)
                } else {
                    choice(text, options)
                };
                if let Some(v) = reply {
                    let _ = p.tx.send(v);
                }
            }
            return true;
        }
    }
    if d.guide_step > 0 && pc::guide::next(text) {
        drop(d);
        *ready = None;
        if let Err(e) = remarks::hear(rt, text, true, held) {
            rt.note(e)
        }
        return true;
    }
    let asking = d.ask.is_some();
    let paused = d.busy && d.paused && !asking;
    let action = meaning(
        &d,
        text,
        expected(&d, began, *ready),
        (d.busy || asking) && !paused,
    );
    let busy = d.busy;
    drop(d);
    match action {
        Action::None => return false,
        Action::Ready => {
            *ready = Some(Instant::now());
            rt.emit("ready", V::Null)
        }
        Action::Chat(_) if asking => (),
        // The first stop makes the agent wait, the next one ends the task.
        Action::Task(cmd) | Action::Chat(cmd) if busy && !asking && brake(&cmd).is_some() => {
            if (paused && !held || rt.lock().walk) && brake(&cmd) == Some(true) {
                *ready = None;
                rt.cancel();
                rt.note("Голосовая отмена")
            } else {
                rt.hold();
                *ready = Some(Instant::now())
            }
        }
        Action::Chat(cmd) if busy && !paused => {
            *ready = None;
            if let Err(e) = remarks::hear(rt, &cmd, false, false) {
                rt.note(e)
            }
        }
        Action::Chat(cmd) if !busy => {
            *ready = None;
            if word(&cmd, &BYE) {
                rt.note("Разговор окончен");
                let _ = attend(rt, true, false, "");
            } else if let Err(e) = rt.start(&cmd, true, true) {
                rt.note(e)
            }
        }
        Action::Hold if asking => (),
        Action::Hold => {
            rt.hold();
            *ready = Some(Instant::now())
        }
        Action::Task(cmd) if rt.lock().guide_step > 0 && pc::guide::next(&cmd) => {
            *ready = None;
            if let Err(e) = remarks::hear(rt, &cmd, true, held) {
                rt.note(e)
            }
        }
        Action::Task(cmd) | Action::Chat(cmd) if paused && word(&cmd, &GO) => {
            *ready = None;
            rt.note("Продолжаю");
            rt.resume()
        }
        // Right after the name it is a request like any other.
        Action::Task(cmd) | Action::Chat(cmd) if paused && !held && word(&cmd, &NO) => {
            *ready = None;
            rt.cancel();
            rt.note("Голосовая отмена")
        }
        Action::Task(cmd) | Action::Chat(cmd) => {
            *ready = None;
            let result = if rt.lock().busy {
                remarks::hear(rt, &cmd, true, held)
            } else {
                rt.start(&cmd, true, false).map(drop)
            };
            if let Err(e) = result {
                rt.note(e)
            }
        }
    }
    true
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
    // For one answer the microphone may be turned on in the middle of a task.
    let answer = mode == "answer";
    let fits = d.ask.as_ref().is_some_and(|p| p.choices.is_some());
    ensure!(
        d.mic.is_empty() && if answer { fits } else { d.ask.is_none() },
        "Заверши текущую операцию"
    );
    ensure!(
        matches!(mode, "record" | "voice" | "answer"),
        "Режим записи"
    );
    ensure!(
        speech::ready(&d.options),
        "Для голоса нужна модель речи. Скачай её в разделе «Подключения»"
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
        {
            let mut d = r.lock();
            if d.mic == "voice" {
                d.named = false;
                d.options["talk"] = json!(false)
            }
            d.mic.clear()
        }
        if loopback::sharing(&r) {
            loopback::stop(&r)
        }
        r.silence();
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
    fn two_reasons_to_listen() {
        let (mut named, mut talk) = (false, false);
        let mut set = |mic, about_talk, on| {
            let close = enough(mic, &mut named, &mut talk, about_talk, on);
            (named, talk, close)
        };
        // Conversation works without Listen, and neither turns the other off.
        assert_eq!(set("voice", true, true), (false, true, false));
        assert_eq!(set("voice", false, true), (true, true, false));
        assert_eq!(set("voice", false, false), (false, true, false));
        assert_eq!(set("voice", true, false), (false, false, true));
        assert_eq!(set("voice", false, true), (true, false, false));
        assert_eq!(set("voice", false, false), (false, false, true));
        // Dictation into the field is not theirs to close.
        assert_eq!(set("record", true, false), (false, false, false));
    }
    #[test]
    fn conversation() {
        assert_eq!(
            remark("А теперь включи свет.").unwrap(),
            "А теперь включи свет"
        );
        for hum in ["Ну…", "угу", "Мм.", "э", "?", "Hmm,"] {
            assert!(remark(hum).is_none(), "{hum}")
        }
        assert!(word("Подожди!", &WAIT) && word("Стоп, подожди.", &WAIT));
        assert!(!word("Подожди, открой другое", &WAIT));
        assert!(word("Всё, спасибо!", &BYE) && !word("спасибо, а теперь закрой", &BYE));
    }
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
    fn free_answers() {
        let tasks = ["1824".to_owned(), "18 и 24".into()];
        for (text, expected) in [
            ("18 24.", "1824"),
            ("Давай 18 24", "1824"),
            ("1824", "1824"),
            ("18 и 24", "18 и 24"),
            ("ну, 18 и 24, пожалуйста", "18 и 24"),
            ("вторую", "18 и 24"),
            ("другую", "другую"),
            ("не 1824, а 1830", "не 1824, а 1830"),
            ("Дипсик, 18 24", "1824"),
            ("Открой 1830.", "Открой 1830"),
        ] {
            assert_eq!(
                reply("Дипсик", text, &tasks).as_deref(),
                Some(expected),
                "{text}"
            )
        }
        assert!(reply("Дипсик", "Ну…", &tasks).is_none());
        let mixed = MIXED.map(str::to_owned);
        assert!(reply("Дипсик", "Excel", &mixed).is_none());
        assert_eq!(reply("Дипсик", "первый", &mixed).as_deref(), Some("WSL"));
        // The number of an option is not its place.
        let list = ["2".to_owned(), "3".into()];
        assert_eq!(choice("2", &list).as_deref(), Some("2"));
        assert_eq!(choice("первый", &list).as_deref(), Some("2"));
        assert_eq!(answer("Дипсик", "давай 18 24", &tasks), None);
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
    fn agitated() {
        for (text, expected) in [
            ("Стоп, так, стоп, короче", Some(true)),
            ("Стой, остановись", Some(true)),
            ("Остановись, блять!", Some(true)),
            ("Стоп, подожди", Some(false)),
            ("Подожди секунду", Some(false)),
            ("Стоп музыку", None),
            ("Подожди, открой другое", None),
            ("Прекрати искать на этом сайте", None),
            ("Да", None),
            ("", None),
        ] {
            assert_eq!(brake(text), expected, "{text}")
        }
    }
    #[test]
    fn stop_phrase() {
        for (halt, text, expected) in [
            // The word works anywhere in a phrase, but not inside another word.
            ("стоп", "Стоп, так, стоп, короче", true),
            ("стоп", "Нет, подожди, стоп, я не это имел в виду", true),
            ("стоп", "Стоп музыку", true),
            ("стоп", "Стопка бумаги", false),
            ("стоп", "Автостоп", false),
            ("хватит", "Да хватит уже искать", true),
            ("Стоп, Дипсик", "Стоп Дипсик.", true),
            ("Стоп, Дипсик", "стоп, DeepSeek!", true),
            ("Стоп, Дипсик", "Стоп, Дипсик, это не то", true),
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
        // "Стоп" may turn out to be "стопка" while it is still being said.
        assert!(halting("стоп", "стоп, так") && !halting("стоп", "ну стоп"));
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
    fn resampling() {
        for rate in [48000u32, 44100, 32000, 8000, 16000] {
            // Without the filter 11 kHz would sound as 5 kHz.
            for (tone, expected) in [(1000., 0.707), (11000., 0.)] {
                if tone * 2. > f64::from(rate) {
                    continue;
                }
                if rate == speech::RATE && tone > 8000. {
                    continue;
                }
                let wave: Vec<i16> = (0..rate)
                    .map(|i| {
                        let t = f64::from(i) / f64::from(rate);
                        (10000. * (2. * std::f64::consts::PI * tone * t).sin()) as i16
                    })
                    .collect();
                let mut r = Resampler::new(rate);
                let out: Vec<i16> = wave.chunks(441).flat_map(|c| r.feed(c)).collect();
                assert!((15990..=16010).contains(&out.len()), "{rate} {}", out.len());
                let power: f64 = out[1000..15000]
                    .iter()
                    .map(|v| (f64::from(*v) / 10000.).powi(2))
                    .sum();
                let level = (power / 14000.).sqrt();
                assert!((level - expected).abs() < 0.02, "{rate} {tone} {level}")
            }
        }
    }
    #[test]
    fn english() {
        assert!(word("Keep going.", &GO) && word("It’s fine.", &GO) && word("Cancel!", &NO));
        assert!(!word("Cancel the meeting", &NO));
        assert_eq!(
            activate("DeepSeek", "Deep Seek, open Notepad.", false, false),
            Action::Task("open Notepad.".into())
        );
        let options = ["Notepad".into(), "Word".into(), "Excel".into()];
        for (text, expected) in [
            ("The second one.", Some("Word")),
            ("No, I meant Excel", Some("Excel")),
            ("Option three", Some("Excel")),
            ("Cancel", Some("")),
            ("What?", None),
        ] {
            assert_eq!(choice(text, &options).as_deref(), expected, "{text}")
        }
    }
    #[test]
    #[ignore = "uses local WAV files and the speech model"]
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
            let text = speech::read("cpu", &events[0].1)?;
            println!("{n}: {text}");
            assert!(matches!(
                (n, activate("Дипсик", &text, false, false)),
                (1, Action::Ready) | (2..=4, Action::Task(_))
            ))
        }
        Ok(())
    }
}
