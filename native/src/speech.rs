//! Speech recognition inside Talking: GigaAM on ONNX Runtime. One set of files
//! writes text while the user speaks and reads the whole phrase once it ends.
use super::*;
#[path = "speakers.rs"]
pub(crate) mod speakers;
use ort::{
    environment::Environment,
    ep,
    session::{builder::GraphOptimizationLevel, Session, SessionInputValue},
    value::{DynValue, Tensor, ValueType},
};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::{f32::consts::PI, path::Path, sync::OnceLock};
/// Samples of one analysis window and the step between windows, at 16 kHz.
const WINDOW: usize = 320;
const HOP: usize = 160;
const BINS: usize = WINDOW / 2 + 1;
const MELS: usize = 64;
/// Pieces of sound in one step of the network's own time, 40 ms.
const FACTOR: usize = 4;
/// Up to this length a phrase is read as a whole. A longer one is read in parts.
const WHOLE: usize = 16000 * 25;
const MOST: usize = 10;
pub const RATE: u32 = 16000;
type Values = Vec<DynValue>;

/// Turns sound into 64 loudness bands, as the network was trained.
struct Mel {
    fft: Arc<dyn Fft<f32>>,
    hann: Vec<f32>,
    /// For every band its first bin and the weights.
    bands: Vec<(usize, Vec<f32>)>,
}
impl Mel {
    fn new() -> Self {
        let hann = (0..WINDOW)
            .map(|i| 0.5 - 0.5 * (2. * PI * i as f32 / WINDOW as f32).cos())
            .collect();
        let to_mel = |f: f64| 2595. * (1. + f / 700.).log10();
        let to_hz = |m: f64| 700. * (10f64.powf(m / 2595.) - 1.);
        let top = to_mel(RATE as f64 / 2.);
        let edges: Vec<f64> = (0..MELS + 2)
            .map(|i| to_hz(top * i as f64 / (MELS + 1) as f64))
            .collect();
        let bands = edges
            .windows(3)
            .map(|e| {
                let weights: Vec<f32> = (0..BINS)
                    .map(|k| {
                        let f = k as f64 * RATE as f64 / WINDOW as f64;
                        let up = (f - e[0]) / (e[1] - e[0]);
                        let down = (e[2] - f) / (e[2] - e[1]);
                        up.min(down).max(0.) as f32
                    })
                    .collect();
                let first = weights.iter().position(|w| *w > 0.).unwrap_or(0);
                let last = weights
                    .iter()
                    .rposition(|w| *w > 0.)
                    .map_or(first, |v| v + 1);
                (first, weights[first..last].to_vec())
            })
            .collect();
        Self {
            fft: FftPlanner::new().plan_fft_forward(WINDOW),
            hann,
            bands,
        }
    }
    fn frame(&self, wave: &[f32], out: &mut Vec<f32>) {
        let mut line: Vec<_> = wave
            .iter()
            .zip(&self.hann)
            .map(|(x, w)| Complex::new(x * w, 0.))
            .collect();
        self.fft.process(&mut line);
        for (first, weights) in &self.bands {
            let power: f32 = line[*first..]
                .iter()
                .zip(weights)
                .map(|(c, w)| c.norm_sqr() * w)
                .sum();
            out.push(power.clamp(1e-9, 1e9).ln())
        }
    }
}
/// One utterance: what is heard but not read yet, and what the network remembers.
pub struct Stream {
    /// Steps of 40 ms read at once. -1 reads the phrase as a whole.
    context: i64,
    wave: Vec<f32>,
    mel: Vec<f32>,
    front: Values,
    caches: Values,
    position: i64,
    valid: i64,
    label: Option<i64>,
    hidden: [Vec<f32>; 2],
    /// The prediction for the last word piece, until a new one appears.
    guess: Option<[Vec<f32>; 3]>,
    pieces: Vec<usize>,
}
impl Stream {
    fn new(context: i64) -> Self {
        Self {
            context,
            wave: vec![],
            mel: vec![],
            front: vec![],
            caches: vec![],
            position: 0,
            valid: 0,
            label: None,
            hidden: [vec![], vec![]],
            guess: None,
            pieces: vec![],
        }
    }
    /// Text that appears while the user speaks, 320 ms behind the voice.
    pub fn live() -> Self {
        Self::new(8)
    }
}
pub struct Engine {
    _env: Environment,
    mel: Mel,
    front: Session,
    step: Session,
    predictor: Session,
    joint: Session,
    vocabulary: Vec<String>,
    pub gpu: bool,
}
fn tensor<T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static>(
    shape: &[i64],
    data: Vec<T>,
) -> Result<DynValue> {
    Ok(Tensor::from_array((shape.to_vec(), data))?.into_dyn())
}
/// Empty memory of the right size for the inputs that start at `from`.
fn blank(session: &Session, from: usize) -> Result<Values> {
    session.inputs()[from..]
        .iter()
        .map(|v| {
            let ValueType::Tensor { shape, .. } = v.dtype() else {
                bail!("Модель речи повреждена")
            };
            let shape: Vec<i64> = shape.iter().map(|n| (*n).max(1)).collect();
            let size = shape.iter().product::<i64>() as usize;
            tensor(&shape, vec![0f32; size])
        })
        .collect()
}
fn run(session: &mut Session, inputs: Values) -> Result<Values> {
    let inputs: Vec<SessionInputValue> = inputs.into_iter().map(Into::into).collect();
    let out = session.run(inputs.as_slice())?;
    Ok(out.into_iter().map(|(_, v)| v).collect())
}
fn floats(v: &DynValue) -> Result<Vec<f32>> {
    Ok(v.try_extract_tensor::<f32>()?.1.to_vec())
}
fn number(v: &DynValue) -> Result<i64> {
    v.try_extract_tensor::<i64>()?
        .1
        .first()
        .copied()
        .context("Модель речи повреждена")
}
/// The library may be loaded only once, so it stays until Talking closes.
fn environment(dir: &Path) -> Result<Environment> {
    static ENV: OnceLock<Mutex<Option<Environment>>> = OnceLock::new();
    let mut env = ENV.get_or_init(Default::default).lock().unwrap();
    let common = install::folder();
    let dir = if dir.join("onnxruntime.dll").is_file() {
        dir
    } else {
        &common
    };
    if let Some(env) = &*env {
        return Ok(env.clone());
    }
    // Windows has an older DirectML of its own. Ours must be loaded first.
    let directml = dir.join("DirectML.dll");
    if directml.is_file() {
        let path = windows::core::HSTRING::from(directml.as_os_str());
        let _ = unsafe { windows::Win32::System::LibraryLoader::LoadLibraryW(&path) };
    }
    let new = ort::init_from(dir.join("onnxruntime.dll"))
        .map_err(|e| {
            anyhow::anyhow!("Не удалось запустить ONNX Runtime. Возможно, нужен Microsoft Visual C++ Redistributable · {e}")
        })?
        .with_telemetry(false)
        .build()?;
    *env = Some(new.clone());
    Ok(new)
}
impl Engine {
    pub fn open(dir: &Path, gpu: bool) -> Result<Self> {
        let env = environment(dir)?;
        let threads = thread::available_parallelism().map_or(2, |n| n.get() / 2);
        let open = |name: &str, threads: usize, gpu: bool| -> Result<Session> {
            let fail = |e: ort::Error<_>| anyhow::anyhow!("{e}");
            let mut b = Session::builder(&env)?
                .with_optimization_level(GraphOptimizationLevel::All)
                .map_err(fail)?
                .with_intra_threads(threads)
                .map_err(fail)?
                // Listening goes on for hours, waiting threads must sleep.
                .with_intra_op_spinning(false)
                .map_err(fail)?;
            if gpu {
                b = b
                    .with_memory_pattern(false)
                    .map_err(fail)?
                    .with_execution_providers([ep::DirectML::default()
                        .with_performance_preference(
                            ep::directml::PerformancePreference::HighPerformance,
                        )
                        .build()
                        .error_on_failure()])
                    .map_err(fail)?
            }
            Ok(b.commit_from_file(dir.join(name))?)
        };
        let vocabulary: Vec<String> = fs::read_to_string(dir.join("pieces.txt"))?
            .lines()
            .map(|v| v.trim_end_matches('\r').to_owned())
            .collect();
        ensure!(vocabulary.len() > 100, "Модель речи повреждена");
        Ok(Self {
            mel: Mel::new(),
            front: open("frontend.onnx", 1, false)?,
            step: open("step.onnx", threads.clamp(2, 6), gpu)?,
            predictor: open("decoder.onnx", 1, false)?,
            joint: open("joint.onnx", 1, false)?,
            vocabulary,
            gpu,
            _env: env,
        })
    }
    /// Reads new sound. After `last` the utterance is over.
    pub fn feed(&mut self, s: &mut Stream, pcm: &[i16], last: bool) -> Result<()> {
        s.wave.extend(pcm.iter().map(|v| *v as f32 / 32768.));
        let frames = (s.wave.len() + HOP).saturating_sub(WINDOW) / HOP;
        for i in 0..frames {
            self.mel.frame(&s.wave[i * HOP..][..WINDOW], &mut s.mel)
        }
        s.wave.drain(..frames * HOP);
        let have = s.mel.len() / MELS;
        let (whole, size) = match s.context {
            ..0 => (true, FACTOR),
            n => (false, FACTOR * n as usize),
        };
        let count = match (last, whole) {
            (true, _) => have,
            (_, true) => 0,
            _ => have / size * size,
        };
        if count == 0 {
            return Ok(());
        }
        // The network wants bands first and whole steps.
        let padded = count.div_ceil(size) * size;
        let mut bands = vec![0f32; MELS * padded];
        for t in 0..count {
            for (m, v) in s.mel[t * MELS..][..MELS].iter().enumerate() {
                bands[m * padded + t] = *v
            }
        }
        s.mel.drain(..count * MELS);
        if s.caches.is_empty() {
            s.front = blank(&self.front, 2)?;
            s.caches = blank(&self.step, 5)?
        }
        let mut input = vec![
            tensor(&[1, MELS as i64, padded as i64], bands)?,
            tensor(&[1], vec![count as i64])?,
        ];
        input.append(&mut s.front);
        let mut out = run(&mut self.front, input)?;
        s.front = out.split_off(2);
        out.extend([
            tensor(&[1], vec![s.context])?,
            tensor(&[1], vec![s.position])?,
            tensor(&[1], vec![s.valid])?,
        ]);
        out.append(&mut s.caches);
        let mut out = run(&mut self.step, out)?;
        s.caches = out.split_off(4);
        (s.position, s.valid) = (number(&out[2])?, number(&out[3])?);
        let steps = number(&out[1])? as usize;
        let (shape, data) = out[0].try_extract_tensor::<f32>()?;
        let (depth, width) = (shape[1] as usize, shape[2] as usize);
        for t in 0..steps.min(width) {
            let sound: Vec<f32> = (0..depth).map(|d| data[d * width + t]).collect();
            self.pieces(s, &sound)?
        }
        Ok(())
    }
    /// Adds the word pieces heard in one step of 40 ms.
    fn pieces(&mut self, s: &mut Stream, sound: &[f32]) -> Result<()> {
        let end = self.vocabulary.len();
        for _ in 0..MOST {
            if s.guess.is_none() {
                let mut input = vec![tensor(&[1, 1], vec![s.label.unwrap_or(end as i64)])?];
                if s.label.is_none() {
                    input.extend(blank(&self.predictor, 1)?)
                } else {
                    for v in &s.hidden {
                        input.push(tensor(&[1, 1, v.len() as i64], v.clone())?)
                    }
                }
                let out = run(&mut self.predictor, input)?;
                s.guess = Some([floats(&out[0])?, floats(&out[1])?, floats(&out[2])?])
            }
            let [guess, ..] = s.guess.as_ref().unwrap();
            let out = run(
                &mut self.joint,
                vec![
                    tensor(&[1, sound.len() as i64, 1], sound.to_vec())?,
                    tensor(&[1, guess.len() as i64, 1], guess.clone())?,
                ],
            )?;
            let (_, scores) = out[0].try_extract_tensor::<f32>()?;
            ensure!(scores.len() == end + 1, "Модель речи повреждена");
            let mut best = 0;
            for (i, v) in scores.iter().enumerate() {
                if *v > scores[best] {
                    best = i
                }
            }
            if best >= end {
                break;
            }
            s.pieces.push(best);
            s.label = Some(best as i64);
            let [_, h, c] = s.guess.take().unwrap();
            s.hidden = [h, c]
        }
        Ok(())
    }
    pub fn text(&self, s: &Stream) -> String {
        join(s.pieces.iter().map(|i| self.vocabulary[*i].as_str()))
    }
    /// The best reading of a finished phrase.
    pub fn read(&mut self, pcm: &[i16]) -> Result<String> {
        let mut s = Stream::new(if pcm.len() > WHOLE { 16 } else { -1 });
        self.feed(&mut s, pcm, true)?;
        Ok(self.text(&s))
    }
    /// How long one live step takes. The first runs only prepare the device.
    fn pace(&mut self) -> Result<Duration> {
        let quiet = vec![0i16; 16000 * 32 / 100];
        let mut s = Stream::live();
        let mut best = Duration::MAX;
        for _ in 0..6 {
            let begin = Instant::now();
            self.feed(&mut s, &quiet, false)?;
            best = best.min(begin.elapsed())
        }
        Ok(best)
    }
}
/// Word pieces make text. A piece may also be one byte of a rare character.
fn join<'a>(pieces: impl Iterator<Item = &'a str>) -> String {
    let mut out: Vec<u8> = vec![];
    for piece in pieces {
        let byte = piece
            .strip_prefix("<0x")
            .and_then(|v| v.strip_suffix('>'))
            .and_then(|v| u8::from_str_radix(v, 16).ok());
        match byte {
            Some(b) => out.push(b),
            None if piece.starts_with('<') && piece.ends_with('>') && piece.len() > 2 => (),
            None => out.extend(piece.replace('▁', " ").bytes()),
        }
    }
    String::from_utf8_lossy(&out)
        .trim_end_matches('\u{fffd}')
        .trim()
        .to_owned()
}
type Shared = Arc<Mutex<Engine>>;
static LOADED: Mutex<Option<(String, Shared)>> = Mutex::new(None);
static USED: Mutex<Option<Instant>> = Mutex::new(None);
/// How speech is recognized: the device for the built-in engine, or Hex.
pub fn device(options: &V) -> String {
    if s(options, "engine") == "hex" {
        return format!(
            "hex:{}:{}",
            s(options, "hex_model"),
            s(options, "hex_language")
        );
    }
    s(options, "compute").into()
}
pub fn ready(options: &V) -> bool {
    match s(options, "engine") {
        "hex" => !s(options, "hex_model").is_empty() && hex::exe().is_some(),
        _ => install::ready(),
    }
}
/// Loads the model ahead of the first phrase.
pub fn warm(device: &str) -> Result<()> {
    if let Some((model, language)) = hex::parse(device) {
        unload();
        *USED.lock().unwrap() = Some(Instant::now());
        return hex::prepare(model, language, &AtomicBool::new(false), &|_| ());
    }
    hex::stop();
    engine(device).map(drop)
}
pub fn loaded(device: &str) -> bool {
    if hex::parse(device).is_some() {
        return hex::running();
    }
    LOADED
        .try_lock()
        .is_ok_and(|v| v.as_ref().is_some_and(|(of, _)| of == device))
}
/// Whether the loaded engine works on the video card.
pub fn gpu() -> Option<bool> {
    let loaded = LOADED.try_lock().ok()?;
    let gpu = loaded.as_ref()?.1.try_lock().ok()?.gpu;
    Some(gpu)
}
/// Text of a finished phrase.
pub fn read(device: &str, pcm: &[i16]) -> Result<String> {
    if let Some((model, language)) = hex::parse(device) {
        *USED.lock().unwrap() = Some(Instant::now());
        return hex::read(model, language, pcm);
    }
    let engine = engine(device)?;
    let mut e = engine.lock().unwrap_or_else(|e| e.into_inner());
    match e.read(pcm) {
        // The video card may disappear, for example after sleep.
        Err(_) if e.gpu => {
            *e = Engine::open(&install::model(), false)?;
            e.read(pcm)
        }
        r => r,
    }
}
/// The engine for the chosen device. The first call loads it, about a second.
pub fn engine(device: &str) -> Result<Shared> {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    *USED.lock().unwrap() = Some(Instant::now());
    if let Some((of, engine)) = &*loaded {
        if of == device {
            return Ok(engine.clone());
        }
    }
    *loaded = None;
    let dir = install::model();
    ensure!(
        install::ready(),
        "Для голоса нужна модель речи. Скачай её в разделе «Подключения»"
    );
    let engine = Arc::new(Mutex::new(choose(&dir, device)?));
    *loaded = Some((device.into(), engine.clone()));
    Ok(engine)
}
/// "auto" measures both devices once: for short phrases a processor may well
/// be faster than a video card.
fn choose(dir: &Path, device: &str) -> Result<Engine> {
    let note = dir.join("device.txt");
    let known = fs::read_to_string(&note).unwrap_or_default();
    match (device, known.trim()) {
        ("cpu", _) | ("auto", "cpu") => Engine::open(dir, false),
        ("gpu", _) => Engine::open(dir, true)
            .and_then(|mut e| e.pace().map(|_| e))
            .or_else(|_| Engine::open(dir, false)),
        ("auto", "gpu") => Engine::open(dir, true).or_else(|_| Engine::open(dir, false)),
        _ => {
            let mut cpu = Engine::open(dir, false)?;
            let slow = cpu.pace()?;
            // If the driver takes the whole app down, the next start will not try it.
            let _ = fs::write(&note, "cpu");
            let gpu = Engine::open(dir, true).and_then(|mut e| e.pace().map(|t| (e, t)));
            let best = match gpu {
                Ok((e, t)) if t < slow => e,
                _ => cpu,
            };
            let _ = fs::write(note, if best.gpu { "gpu" } else { "cpu" });
            Ok(best)
        }
    }
}
pub fn unload() {
    *LOADED.lock().unwrap_or_else(|e| e.into_inner()) = None
}
/// Checks that a new model works with this code, in parts and as a whole.
pub fn try_out(dir: &Path) -> Result<()> {
    let mut e = Engine::open(dir, false)?;
    e.pace()?;
    e.read(&[0; RATE as usize])?;
    Ok(())
}
/// Frees the memory when nobody has spoken for ten minutes.
pub fn rest() {
    let used = USED
        .lock()
        .is_ok_and(|v| v.is_some_and(|t| t.elapsed() < Duration::from_secs(600)));
    if used {
        return;
    }
    hex::stop();
    if let Ok(mut v) = LOADED.try_lock() {
        *v = None
    }
}
/// Text of a phrase that is still being spoken.
pub struct Live {
    tx: Option<mpsc::Sender<Vec<i16>>>,
    text: Arc<Mutex<String>>,
}
impl Live {
    pub fn new(device: &str) -> Self {
        let (tx, rx) = mpsc::channel::<Vec<i16>>();
        let text = Arc::new(Mutex::new(String::new()));
        let shared = text.clone();
        // Hex answers only whole phrases.
        if hex::parse(device).is_some() {
            return Self { tx: None, text };
        }
        let device = device.to_owned();
        thread::spawn(move || {
            let Ok(engine) = engine(&device) else {
                return;
            };
            let mut s = Stream::live();
            while let Ok(mut pcm) = rx.recv() {
                // After a delay everything that has gathered is read at once.
                while let Ok(more) = rx.try_recv() {
                    pcm.extend(more)
                }
                let mut e = engine.lock().unwrap_or_else(|e| e.into_inner());
                if e.feed(&mut s, &pcm, false).is_err() {
                    return;
                }
                *shared.lock().unwrap() = e.text(&s)
            }
        });
        Self { tx: Some(tx), text }
    }
    pub fn feed(&self, pcm: &[i16]) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(pcm.to_vec());
        }
    }
    /// Nothing more of this phrase matters.
    pub fn end(&mut self) {
        self.tx = None
    }
    pub fn text(&self) -> String {
        self.text.lock().unwrap().clone()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pieces_make_text() {
        for (pieces, text) in [
            (
                &["▁Дип", "сик", ",", "▁open", "▁Note", "pad", "."][..],
                "Дипсик, open Notepad.",
            ),
            (&["▁", "5", "▁", "<0xE2>", "<0x82>", "<0xBD>"], "5 ₽"),
            (&["<unk>", "▁да", "<0xD0>"], "да"),
            (&["<"], "<"),
            (&[], ""),
        ] {
            assert_eq!(join(pieces.iter().copied()), text)
        }
    }
    /// Compares with word pieces found by the reference code of the model.
    #[test]
    #[ignore = "needs model files and reference results"]
    fn parity() -> Result<()> {
        let dir = PathBuf::from(std::env::var("TALKING_SPEECH_TEST")?);
        let mut e = Engine::open(&dir, false)?;
        let bytes = fs::read(dir.join("ref.pcm"))?;
        let pcm: Vec<i16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
            .collect();
        let known: V = serde_json::from_slice(&fs::read(dir.join("ref.json"))?)?;
        for (name, context) in [("160", 4), ("320", 8), ("640", 16), ("0", -1)] {
            let mut s = Stream::new(context);
            let start = Instant::now();
            for part in pcm.chunks(777) {
                e.feed(&mut s, part, false)?
            }
            e.feed(&mut s, &[], true)?;
            println!("{name}: {} pieces, {:?}", s.pieces.len(), start.elapsed());
            assert_eq!(json!(s.pieces), known[name], "{name}")
        }
        println!("pace {:?}", e.pace()?);
        drop(e);
        try_out(&dir)?;
        // Without a suitable video card the choice is the processor.
        for device in ["auto", "gpu", "auto"] {
            let mut e = choose(&dir, device)?;
            println!("{device}: video card {}", e.gpu);
            e.read(&pcm)?;
        }
        Ok(())
    }
    /// The values come from the original feature extractor of GigaAM.
    #[test]
    fn bands() {
        let mel = Mel::new();
        let wave: Vec<f32> = (0..WINDOW)
            .map(|i| (i as f32 * 0.31).sin() * 0.4 + (i as f32 * 1.7).cos() * 0.1)
            .collect();
        let mut out = vec![];
        mel.frame(&wave, &mut out);
        assert_eq!(out.len(), MELS);
        for (i, v) in REFERENCE {
            assert!((out[i] - v).abs() < 0.01, "{i} {} {v}", out[i])
        }
    }
    const REFERENCE: [(usize, f32); 12] = [
        (0, -13.8416),
        (1, -12.5977),
        (5, -11.8073),
        (13, -6.7563),
        (20, 4.1211),
        (21, -1.5596),
        (22, -4.3500),
        (40, -17.9036),
        (52, -8.7995),
        (53, -11.6792),
        (54, -13.5722),
        (63, -20.7233),
    ];
}
