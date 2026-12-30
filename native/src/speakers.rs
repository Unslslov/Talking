//! Anonymous, per-source online clustering of single-speaker VAD segments.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
const URL:&str="https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34.onnx";
const HASH: &str = "6928c40c3b5c695352998c261cb6f2250c4e52a991e324c0f63c2e10fe7c31f8";
const SIZE: u64 = 26534404;
fn verified(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|v| v.len() == SIZE)
        && fs::read(path).is_ok_and(|b| format!("{:x}", Sha256::digest(&b)) == HASH)
}
pub(crate) struct Speakers {
    net: Session,
    groups: HashMap<String, Vec<Vec<f32>>>,
}
impl Speakers {
    pub fn open() -> Result<Self> {
        let dir = talking::base().join("speakers");
        fs::create_dir_all(&dir)?;
        let file = dir.join("resnet34.onnx");
        if !verified(&file) {
            let tmp = tempfile::NamedTempFile::new_in(&dir)?;
            install::load(URL, SIZE, tmp.path(), &AtomicBool::new(false), &|_| {})?;
            ensure!(verified(tmp.path()), "Invalid speaker model");
            tmp.persist(&file)?;
        }
        Self::from_file(&file)
    }
    fn from_file(file: &Path) -> Result<Self> {
        let env = environment(&install::model())?;
        let net = Session::builder(&env)?
            .with_intra_threads(2)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .commit_from_file(file)?;
        Ok(Self {
            net,
            groups: HashMap::new(),
        })
    }
    fn embed(&mut self, pcm: &[i16]) -> Result<Vec<f32>> {
        let f = features(pcm);
        let x = tensor(&[1, (f.len() / 80) as i64, 80], f)?;
        let values = run(&mut self.net, vec![x])?;
        let mut v = floats(values.first().context("No speaker vector")?)?;
        normalize(&mut v)?;
        Ok(v)
    }
    pub fn identify(&mut self, source: &str, pcm: &[i16]) -> Result<String> {
        let active = pcm
            .as_chunks::<320>()
            .0
            .iter()
            .filter(|b| b.iter().any(|s| s.unsigned_abs() > 180))
            .count();
        let id = if active < 40 {
            None
        } else {
            let v = self.embed(pcm)?;
            assign(self.groups.entry(source.into()).or_default(), v)?
        };
        Ok(format!(
            "{source} · {} {}",
            tr("Голос"),
            id.map_or_else(|| "?".into(), |i| i.to_string())
        ))
    }
}
fn normalize(v: &mut [f32]) -> Result<()> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    ensure!(n.is_finite() && n > 1e-8, "Invalid voice vector");
    for x in v {
        *x /= n;
    }
    Ok(())
}
fn assign(centers: &mut Vec<Vec<f32>>, v: Vec<f32>) -> Result<Option<usize>> {
    let mut scores = centers
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c.iter().zip(&v).map(|(x, y)| x * y).sum::<f32>()))
        .collect::<Vec<_>>();
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some(&(i, best)) = scores.first() {
        if best >= 0.48 {
            if scores.get(1).is_some_and(|p| best - p.1 < 0.08) {
                return Ok(None);
            }
            let center = &mut centers[i];
            for (x, y) in center.iter_mut().zip(v) {
                *x = 0.85 * *x + 0.15 * y;
            }
            normalize(center)?;
            return Ok(Some(i + 1));
        }
        if best > 0.40 || centers.len() >= 8 {
            return Ok(None);
        }
    }
    centers.push(v);
    Ok(Some(centers.len()))
}
// 16 kHz, 25 ms Povey window, 10 ms stride, 80 log Mel bands, mean normalization.
fn features(pcm: &[i16]) -> Vec<f32> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(512);
    let mel = |hz: f32| (1. + hz / 700.).ln();
    let weights: Vec<_> = (0..256)
        .map(|k| (mel(k as f32 * 16000. / 512.) - mel(20.)) * 81. / (mel(8000.) - mel(20.)))
        .collect();
    let win: Vec<_> = (0..400)
        .map(|i| (0.5 - 0.5 * (2. * PI * i as f32 / 399.).cos()).powf(0.85))
        .collect();
    let mut data = Vec::new();
    let mut mean = [0.; 80];
    for frame in pcm.windows(400).step_by(160) {
        let dc = frame.iter().map(|x| *x as f32).sum::<f32>() / 400.;
        let mut line = [Complex::new(0., 0.); 512];
        for i in 0..400 {
            line[i].re =
                (frame[i] as f32 - dc - 0.97 * (frame[i.saturating_sub(1)] as f32 - dc)) * win[i];
        }
        fft.process(&mut line);
        let mut bins = [0f32; 80];
        for (c, &pos) in line.iter().zip(&weights) {
            let left = pos.floor() as i32;
            for k in [left, left + 1] {
                if (1..=80).contains(&k) {
                    bins[k as usize - 1] += c.norm_sqr() * (1. - (pos - k as f32).abs());
                }
            }
        }
        for (i, p) in bins.iter().enumerate() {
            let v = p.max(f32::EPSILON).ln();
            mean[i] += v;
            data.push(v);
        }
    }
    let count = (data.len() / 80) as f32;
    for (i, v) in data.iter_mut().enumerate() {
        *v -= mean[i % 80] / count;
    }
    data
}
#[test]
fn clusters_repeats_and_rejects_ambiguous_audio() -> Result<()> {
    let mut c = vec![];
    assert_eq!(assign(&mut c, vec![1., 0.])?, Some(1));
    assert_eq!(assign(&mut c, vec![0., 1.])?, Some(2));
    assert_eq!(assign(&mut c, vec![0.707, 0.707])?, None);
    assert_eq!(assign(&mut c, vec![1., 0.])?, Some(1));
    Ok(())
}
#[test]
#[ignore = "local speaker model and two pairs of 16kHz mono WAVs"]
fn two_voices() -> Result<()> {
    let dir = PathBuf::from(std::env::var("TALKING_SPEAKER_TEST")?);
    let path = dir.join("wespeaker.onnx");
    ensure!(verified(&path), "Model mismatch");
    let mut net = Speakers::from_file(&path)?;
    let mut ids = vec![];
    for file in ["a1", "b1", "a2", "b2"] {
        let mut wav = hound::WavReader::open(dir.join(format!("{file}.wav")))?;
        ensure!(
            wav.spec().sample_rate == 16000 && wav.spec().channels == 1,
            "Expected mono 16 kHz"
        );
        let v = net.embed(&wav.samples::<i16>().collect::<Result<Vec<_>, _>>()?)?;
        ids.push(assign(net.groups.entry("test".into()).or_default(), v)?);
    }
    assert_eq!(ids, vec![Some(1), Some(2), Some(1), Some(2)]);
    Ok(())
}

#[test]
#[ignore = "local speaker model and four single-utterance WAVs in TALKING_SPEAKER_TEST"]
fn alternating_caption_stream() -> Result<()> {
    let dir = PathBuf::from(std::env::var("TALKING_SPEAKER_TEST")?);
    let path = dir.join("wespeaker.onnx");
    ensure!(verified(&path), "Model mismatch");
    let mut net = Speakers::from_file(&path)?;
    let mut vad = crate::audio::Phrases::captions();
    let mut labels = Vec::new();
    let mut stream = vec![0i16; 16000];
    for file in ["a1", "b1", "a2", "b2"] {
        let mut wav = hound::WavReader::open(dir.join(format!("{file}.wav")))?;
        ensure!(
            wav.spec().sample_rate == 16000 && wav.spec().channels == 1,
            "Expected mono 16 kHz"
        );
        stream.extend(wav.samples::<i16>().collect::<Result<Vec<_>, _>>()?);
        stream.extend([0; 16000]);
    }
    let start = std::time::Instant::now();
    for (i, chunk) in stream.chunks(320).enumerate() {
        let stamp = start + std::time::Duration::from_millis(i as u64 * 20);
        for (_, pcm) in vad.feed(16000, chunk, stamp) {
            labels.push(net.identify("call", &pcm)?);
        }
    }
    let expected = [1, 2, 1, 2].map(|i| format!("call · {} {i}", tr("Голос")));
    assert_eq!(labels, expected);
    Ok(())
}
