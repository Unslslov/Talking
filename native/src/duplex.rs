//! Windows speech output runs independently of the microphone and the agent.
use super::*;
use windows::{
    core::{w, PCWSTR},
    Win32::{Media::Speech::*, System::Com::*},
};

#[derive(Default)]
pub enum Route {
    #[default]
    Local,
    Cable(String, u16),
    MicOnly,
}

impl Route {
    pub fn new(name: &str, mic_only: bool) -> Result<Self> {
        ensure!(!mic_only || !name.is_empty(), "Choose a cable first");
        Ok(if mic_only {
            Self::MicOnly
        } else if name.is_empty() {
            Self::Local
        } else {
            Self::Cable(name.to_owned(), 100)
        })
    }
}

#[derive(Default)]
pub struct Playback {
    generation: u64,
    pub speaking: bool,
    ended: Option<Instant>,
    words: Vec<String>,
}
impl Playback {
    fn start(&mut self, text: &str) -> u64 {
        self.generation += 1;
        self.speaking = true;
        self.words = audio::tokens(text);
        self.ended = None;
        self.generation
    }
    fn finish(&mut self, id: u64) -> bool {
        if self.generation != id || !self.speaking {
            return false;
        }
        self.speaking = false;
        self.ended = Some(Instant::now());
        true
    }
    pub fn overlaps(&self, began: Instant) -> bool {
        self.speaking
            || self
                .ended
                .is_some_and(|end| began <= end + Duration::from_millis(650))
    }
    // A partial transcript can stop output. Its final version still has to
    // reach the conversation unless it was an echo or a local stop.
    fn heard(&mut self, text: &str, began: Instant) -> bool {
        if !self.overlaps(began) {
            return false;
        }
        let words = audio::tokens(text);
        let stop = words.len() == 1 && matches!(words[0].as_str(), "стоп" | "stop");
        if !stop && self.echo(&words) {
            return true;
        }
        self.finish(self.generation);
        stop
    }
    fn echo(&self, words: &[String]) -> bool {
        if words.is_empty() {
            return true;
        }
        let width = words.len().min(self.words.len());
        width > 0
            && self.words.windows(width).any(|part| {
                part.iter().zip(words).filter(|(a, b)| a == b).count() * 4 >= words.len() * 3
            })
    }
}
impl Runtime {
    pub fn silence(&self) {
        let changed = {
            let mut p = self.playback.lock().unwrap();
            let id = p.generation;
            p.finish(id)
        };
        if changed {
            self.sync()
        }
    }
    // Filter the same utterance through its final transcript, even if playback
    // ended while the recognizer was finishing it.
    pub fn interrupt(&self, text: &str, began: Instant) -> bool {
        let mut p = self.playback.lock().unwrap();
        let speaking = p.speaking;
        let filtered = p.heard(text, began);
        let changed = speaking && !p.speaking;
        drop(p);
        if changed {
            self.sync()
        }
        filtered
    }
    pub fn speak(&self, text: &str) {
        self.play_reply(text, None)
    }
    pub fn play_reply(&self, text: &str, session: Option<&AtomicBool>) {
        let text: String = text.trim().chars().take(4000).collect();
        let d = self.lock();
        if text.is_empty()
            || match session {
                Some(cancel) => cancel.load(SeqCst) || d.busy || d.ask.is_some(),
                None => {
                    !d.aloud
                        || !audio::chatting(&d)
                        || d.options["duplex"] != true
                        || self.stop.load(SeqCst)
                }
            }
        {
            return;
        }
        let volume = s(&d.options, "volume")
            .parse::<u16>()
            .unwrap_or(60)
            .min(100);
        if volume == 0 {
            return;
        }
        let (output, volume) = match &*self.cable.lock().unwrap() {
            Route::Local => (String::new(), volume),
            Route::Cable(output, gain) => (output.clone(), volume * gain / 100),
            Route::MicOnly => return,
        };
        let id = self.playback.lock().unwrap().start(&text);
        drop(d);
        self.sync();
        let rt = self.app.state::<Core>().inner().clone();
        thread::spawn(move || {
            let result = play(&text, volume, &output, || {
                let p = rt.playback.lock().unwrap();
                !p.speaking || p.generation != id
            });
            let changed = rt.playback.lock().unwrap().finish(id);
            if changed {
                rt.sync();
                if let Err(e) = result {
                    rt.note(format!("{} · {e}", tr("Ошибка озвучки")))
                }
            }
        });
    }
}
fn cables() -> Result<Vec<(String, ISpObjectToken)>> {
    unsafe {
        let category: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
        category.SetId(SPCAT_AUDIOOUT, false)?;
        let list = category.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
        let mut out = vec![];
        let mut count = 0;
        list.GetCount(&mut count)?;
        for i in 0..count {
            let token = list.Item(i)?;
            let Ok(raw) = token.GetStringValue(PCWSTR::null()) else {
                continue;
            };
            let name = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            let name = name?;
            let n = name.to_lowercase();
            if n.contains("cable") || n.contains("voicemeeter") {
                out.push((name, token));
            }
        }
        Ok(out)
    }
}
pub fn outputs() -> Result<V> {
    // CPAL may already own the caller's STA. Keep SAPI enumeration in its
    // own apartment and return only owned device names.
    thread::spawn(output_names)
        .join()
        .map_err(|_| anyhow::anyhow!("Audio device enumeration failed"))?
}
fn output_names() -> Result<V> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let names =
        cables().map(|list| json!(list.into_iter().map(|(name, _)| name).collect::<Vec<_>>()));
    unsafe { CoUninitialize() };
    names
}
fn play(text: &str, volume: u16, output: &str, mut stop: impl FnMut() -> bool) -> Result<()> {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        let speaker: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
        let category: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
        category.SetId(SPCAT_VOICES, false)?;
        let lang = if text.contains(['ё', 'Ё']) || text.chars().any(|c| ('А'..='я').contains(&c))
        {
            w!("Language=419")
        } else {
            w!("Language=409")
        };
        if let Ok(voice) = category.EnumTokens(lang, PCWSTR::null())?.Item(0) {
            speaker.SetVoice(&voice)?
        }
        if output.is_empty() {
            let token = speaker.GetOutputObjectToken()?;
            let raw = token.GetStringValue(PCWSTR::null())?;
            let name = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            ensure!(
                !name?.contains("VB-Audio Virtual Cable"),
                "Choose headphones as Windows playback device"
            );
        } else {
            let mut devices = cables()?.into_iter().filter(|(name, _)| name == output);
            let (_, token) = devices.next().context("Audio output unavailable")?;
            ensure!(devices.next().is_none(), "Ambiguous audio output");
            speaker.SetOutput(&token, true)?;
        }
        speaker.SetVolume(volume)?;
        let utf: Vec<_> = text.encode_utf16().chain([0]).collect();
        if stop() {
            return Ok(());
        }
        speaker.Speak(
            PCWSTR(utf.as_ptr()),
            (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32,
            None,
        )?;
        loop {
            thread::sleep(Duration::from_millis(25));
            if stop() {
                speaker.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None)?;
                break;
            }
            let mut status = SPVOICESTATUS::default();
            speaker.GetStatus(&mut status, std::ptr::null_mut())?;
            if status.dwRunningState == SPRS_DONE.0 as u32 {
                break;
            }
        }
    }
    Ok(())
}
pub fn signal(rt: &Core) -> Result<V> {
    let state = cable::status()?;
    ensure!(
        state["ready"] == true && state["restart"] != true && state["unsafeDefault"] != true,
        "Check Windows default devices and restart status"
    );
    ensure!(!rt.testing.swap(true, SeqCst), "Test in progress");
    let result = probe(Some(rt));
    rt.testing.store(false, SeqCst);
    result
}
fn probe(rt: Option<&Core>) -> Result<V> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let receiver = cable::OUTPUT;
    let output = cable::INPUT;
    ensure!(
        host.default_input_device()
            .context("No default input")?
            .name()?
            != receiver,
        "Do not test a system-wide default recording endpoint"
    );
    let mut candidates = host
        .input_devices()?
        .filter(|d| d.name().ok().as_deref() == Some(receiver));
    let cable = candidates.next().context("Missing CABLE Output")?;
    ensure!(candidates.next().is_none(), "Ambiguous CABLE Output");
    let (tx, rx) = std::sync::mpsc::sync_channel(256);
    let _stream = audio::capture_device(cable, tx)?;
    let measure = |duration| -> Result<usize> {
        let start = Instant::now();
        let mut active = 0;
        let mut count = 0;
        while start.elapsed() < duration {
            let (_, _, samples) = rx.recv_timeout(Duration::from_secs(2))??;
            count += 1;
            let peak = samples.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0);
            if let Some(rt) = rt {
                ensure!(rt.testing.load(SeqCst), "Test stopped");
                if count % 5 == 0 {
                    rt.emit("cable_level", json!(peak as f64 / 32768.0));
                }
            }
            if peak > 250 {
                active += 1;
            }
        }
        ensure!(count > 3, "Insufficient audio data");
        Ok(active)
    };
    ensure!(
        measure(Duration::from_millis(500))? == 0,
        "Cable already in use"
    );
    let core = rt.cloned();
    let voice = thread::spawn(move || {
        play("Talking audio test", 45, output, || {
            core.as_ref().is_some_and(|r| !r.testing.load(SeqCst))
        })
    });
    let active = measure(Duration::from_secs(3))?;
    voice
        .join()
        .map_err(|_| anyhow::anyhow!("Speech worker failed"))??;
    let tail = measure(Duration::from_millis(500))?;
    println!("VB-CABLE active blocks {active}, tail {tail}");
    ensure!(active >= 5 && tail == 0, "No isolated speech signal");
    Ok(json!({"active":active,"tail":tail}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microphone_only_mutes_synthesis_until_reset() {
        assert!(Route::new("", true).is_err());
        assert!(matches!(
            Route::new("CABLE Input", true),
            Ok(Route::MicOnly)
        ));
        assert!(matches!(
            Route::new("CABLE Input", false),
            Ok(Route::Cable(_, _))
        ));
        assert!(matches!(Route::new("", false), Ok(Route::Local)));
    }
    #[test]
    #[ignore = "local VB-CABLE audio check, disconnect calls first"]
    fn local_cable_signal() -> Result<()> {
        probe(None).map(drop)
    }
    #[test]
    fn missing_cable_cannot_fall_back_to_speakers() -> Result<()> {
        let result = play("test", 0, "Talking nonexistent cable", || false);
        ensure!(result.is_err(), "Missing cable routed to default device");
        Ok(())
    }
    #[test]
    fn interruption_keeps_the_new_question() {
        let mut p = Playback::default();
        p.start("Сейчас я покажу окно");
        let began = Instant::now();
        assert!(p.heard("сейчас я", began));
        assert!(p.speaking);
        assert!(!p.heard("подожди", began));
        assert!(!p.speaking);
        assert!(!p.heard("подожди, какое окно", began));
        assert!(p.heard("сейчас я покажу окно", began));
        p.start("Скажи стоп для остановки");
        assert!(p.heard("стоп", Instant::now()));
        assert!(!p.speaking);
    }
    #[test]
    fn echo_and_replacement() {
        let mut p = Playback::default();
        let first = p.start("Всё готово. Открой окно настроек.");
        assert!(p.echo(&audio::tokens("все готово")));
        assert!(p.echo(&audio::tokens("открой окно")));
        assert!(!p.echo(&audio::tokens("подожди, расскажи подробнее")));
        let second = p.start("Second answer");
        assert!(!p.finish(first));
        assert!(p.speaking);
        assert!(p.finish(second));
        assert!(p.overlaps(Instant::now()));
        assert!(!p.overlaps(Instant::now() + Duration::from_secs(2)));
    }
    #[test]
    #[ignore = "requires Windows SAPI and an audio endpoint"]
    fn silent_output() -> Result<()> {
        play("Привет", 0, "", || false)?;
        let start = Instant::now();
        let text = "This is an interruption test. ".repeat(20);
        let mut p = Playback::default();
        p.start(&text);
        let mut interrupted = false;
        play(&text, 0, "", || {
            if start.elapsed() > Duration::from_millis(180) {
                assert!(!p.heard("let me ask something", start));
                interrupted = true;
            }
            !p.speaking
        })?;
        assert!(interrupted);
        assert!(start.elapsed() < Duration::from_secs(3));
        Ok(())
    }
}
