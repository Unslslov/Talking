//! Continuous sight. A helper process keeps looking at one window, also while
//! Talking acts or waits for the model. A hung window can only hang the helper.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    io::{BufRead, BufReader, Write},
    process::{ChildStdin, Stdio},
};
pub const GRID: (u32, u32) = (48, 27);
const TICK: Duration = Duration::from_millis(200);
pub type Sign = Vec<u8>;
/// Share of the picture that differs, from 0 to 1.
pub fn diff(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 1.;
    }
    a.iter()
        .zip(b)
        .filter(|(x, y)| x.abs_diff(**y) > 10)
        .count() as f32
        / a.len() as f32
}
/// The same for the surroundings of one point given as fractions of the window.
pub fn diff_at(a: &[u8], b: &[u8], x: f32, y: f32) -> f32 {
    let (w, h) = (GRID.0 as i32, GRID.1 as i32);
    if a.len() != b.len() || a.len() != (w * h) as usize {
        return 1.;
    }
    let (cx, cy) = ((x * w as f32) as i32, (y * h as f32) as i32);
    let (mut all, mut changed) = (0, 0);
    for j in cy - 1..=cy + 1 {
        for i in cx - 1..=cx + 1 {
            if (0..w).contains(&i) && (0..h).contains(&j) {
                let k = (j * w + i) as usize;
                all += 1;
                changed += (a[k].abs_diff(b[k]) > 14) as i32
            }
        }
    }
    changed as f32 / all.max(1) as f32
}
/// A finer picture that tells scrolling from a video on the page.
pub const FINE: (usize, usize) = (64, 360);
/// The tabs and the address bar stay in place while the page moves.
const BAR: usize = FINE.1 / 8;
const TILE: (usize, usize) = (8, 15);
#[derive(Debug, PartialEq)]
pub enum Motion {
    /// The same page, perhaps with a video or an animation on it.
    Same,
    Scrolled,
    /// Nearly everything is different.
    Replaced,
}
pub fn motion(old: &[u8], new: &[u8]) -> Motion {
    let (w, h) = FINE;
    if old.len() != w * h || new.len() != w * h {
        return Motion::Same;
    }
    // The mean difference of one tile, where the old picture is moved by dy.
    let apart = |x: usize, y: usize, dy: isize| {
        let mut sum = 0u32;
        for j in 0..TILE.1 {
            let a = ((y + j) as isize + dy) as usize * w + x;
            let b = (y + j) * w + x;
            for i in 0..TILE.0 {
                sum += old[a + i].abs_diff(new[b + i]) as u32
            }
        }
        sum as f32 / (TILE.0 * TILE.1) as f32
    };
    // Empty margins look the same after any scrolling and say nothing.
    let busy = |v: &[u8], x: usize, y: usize| {
        let (mut low, mut high) = (255, 0);
        for j in 0..TILE.1 {
            for c in &v[(y + j) * w + x..][..TILE.0] {
                low = low.min(*c);
                high = high.max(*c)
            }
        }
        high - low > 12
    };
    let mut all = 0;
    let mut changed = vec![];
    for y in (BAR..=h - TILE.1).step_by(TILE.1) {
        for x in (0..w).step_by(TILE.0) {
            if busy(old, x, y) || busy(new, x, y) {
                all += 1;
                let d = apart(x, y, 0);
                if d > 3. {
                    changed.push((x, y, d))
                }
            }
        }
    }
    if all < 6 || changed.len() * 5 < all {
        return Motion::Same;
    }
    let limit = (h - BAR) as isize * 2 / 3;
    for dy in (-limit..=limit).filter(|v| *v != 0) {
        let (mut seen, mut same) = (0, 0);
        for &(x, y, d) in &changed {
            let from = y as isize + dy;
            if from >= BAR as isize && from + TILE.1 as isize <= h as isize {
                seen += 1;
                same += (apart(x, y, dy) < d * 0.45) as usize
            }
        }
        if seen >= 4 && seen * 3 >= changed.len() && same * 10 >= seen * 7 {
            return Motion::Scrolled;
        }
    }
    if changed.len() * 5 >= all * 4 {
        Motion::Replaced
    } else {
        Motion::Same
    }
}
pub struct Frame {
    pub png: String,
    pub w: i32,
    pub h: i32,
}
#[derive(Default)]
struct Seen {
    window: isize,
    sign: Sign,
    fine: Vec<u8>,
    frame: Option<Frame>,
    /// When the last picture came and when it last differed from the previous one.
    tick: Option<Instant>,
    moved: Option<Instant>,
}
pub struct Eyes {
    _child: process::Proc,
    stdin: ChildStdin,
    seen: Arc<Mutex<Seen>>,
    window: isize,
}
impl Eyes {
    pub fn new(metrics: metrics::Metrics) -> Result<Self> {
        let mut child = process::Proc(
            process::cmd(std::env::current_exe()?)
                .arg("--watch")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let stdin = child.0.stdin.take().unwrap();
        let out = child.0.stdout.take().unwrap();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shared = seen.clone();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let Ok(mut v) = serde_json::from_str::<V>(&line) else {
                    continue;
                };
                metrics.capture();
                let sign = STANDARD.decode(s(&v, "sign")).unwrap_or_default();
                let mut d = shared.lock().unwrap();
                let window = v["window"].as_i64().unwrap_or(0) as isize;
                let now = Instant::now();
                if d.window != window || diff(&d.sign, &sign) > 0.002 {
                    d.moved = Some(now)
                }
                if let Some(v) = v["fine"].as_str() {
                    d.fine = STANDARD.decode(v).unwrap_or_default()
                }
                d.window = window;
                d.sign = sign;
                d.tick = Some(now);
                if let V::String(png) = v["png"].take() {
                    d.frame = Some(Frame {
                        png,
                        w: v["w"].as_i64().unwrap_or(0) as i32,
                        h: v["h"].as_i64().unwrap_or(0) as i32,
                    })
                }
            }
        });
        Ok(Self {
            _child: child,
            stdin,
            seen,
            window: 0,
        })
    }
    pub fn look(&mut self, window: isize) -> Result<()> {
        if self.window != window {
            *self.seen.lock().unwrap() = Seen::default();
            writeln!(self.stdin, "{window}")?;
            self.window = window
        }
        Ok(())
    }
    pub fn sign(&self) -> Option<Sign> {
        let d = self.seen.lock().unwrap();
        (d.window == self.window && !d.sign.is_empty()).then(|| d.sign.clone())
    }
    /// Asks for the finer picture with every look.
    pub fn sharpen(&mut self) -> Result<()> {
        Ok(writeln!(self.stdin, "fine")?)
    }
    pub fn fine(&self) -> Option<Vec<u8>> {
        let d = self.seen.lock().unwrap();
        (d.window == self.window && !d.fine.is_empty()).then(|| d.fine.clone())
    }
    /// Waits for a picture taken after `since` that has stopped changing.
    /// Video never stops, so the wait is limited.
    pub fn calm(&self, stop: &AtomicBool, since: Instant, limit: Duration) -> Result<()> {
        let begin = Instant::now();
        while begin.elapsed() < limit {
            check(stop)?;
            {
                let d = self.seen.lock().unwrap();
                let fresh = d.window == self.window && d.tick.is_some_and(|t| t > since + TICK / 4);
                let still = d
                    .moved
                    .is_none_or(|t| t < since || t.elapsed() > TICK * 3 / 2);
                if fresh && still {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(20))
        }
        Ok(())
    }
    pub fn frame(&mut self, stop: &AtomicBool) -> Result<Frame> {
        self.seen.lock().unwrap().frame = None;
        writeln!(self.stdin, "frame")?;
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(4) {
            check(stop)?;
            if let Some(f) = self.seen.lock().unwrap().frame.take() {
                return Ok(f);
            }
            thread::sleep(Duration::from_millis(15))
        }
        bail!("Окно не отдаёт изображение")
    }
}
/// The helper process. It ends when the main application closes the pipe.
pub fn serve() -> Result<()> {
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut window = 0;
    let mut wanted = false;
    let mut fine = false;
    loop {
        let begin = Instant::now();
        match rx.recv_timeout(if window == 0 {
            Duration::from_secs(3600)
        } else if wanted {
            Duration::ZERO
        } else {
            TICK
        }) {
            Ok(line) if line == "frame" => wanted = true,
            Ok(line) if line == "fine" => fine = true,
            Ok(line) => window = line.parse()?,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            _ => (),
        }
        if window == 0 {
            continue;
        }
        if let Ok(img) = pc::grab(window) {
            let small = img
                .resize_exact(GRID.0, GRID.1, image::imageops::FilterType::Triangle)
                .into_luma8();
            let mut v = json!({"window":window,"sign":STANDARD.encode(small.as_raw())});
            if fine {
                let v2 = img
                    .resize_exact(
                        FINE.0 as u32,
                        FINE.1 as u32,
                        image::imageops::FilterType::Triangle,
                    )
                    .into_luma8();
                v["fine"] = json!(STANDARD.encode(v2.as_raw()))
            }
            if wanted {
                let img = if img.width() > 1280 || img.height() > 900 {
                    img.thumbnail(1280, 900)
                } else {
                    img
                };
                let mut out = std::io::Cursor::new(vec![]);
                img.into_rgb8()
                    .write_to(&mut out, image::ImageFormat::Png)?;
                let (w, h) = image::ImageReader::new(std::io::Cursor::new(out.get_ref()))
                    .with_guessed_format()?
                    .into_dimensions()?;
                v["png"] = json!(STANDARD.encode(out.get_ref()));
                v["w"] = json!(w);
                v["h"] = json!(h);
                wanted = false
            }
            let mut out = std::io::stdout().lock();
            writeln!(out, "{v}")?;
            out.flush()?;
        }
        // A slow window must not take the whole processor.
        let spent = begin.elapsed();
        if spent > TICK * 2 {
            thread::sleep(spent.min(Duration::from_secs(1)))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A page with columns of text, a sticky side column and a tool bar.
    fn page(scroll: u32, seed: u32, side: bool) -> image::GrayImage {
        let hash = |a: u32, b: u32| {
            let v = (a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663) ^ seed)
                .wrapping_mul(0x9E37_79B1);
            (v ^ (v >> 15)).wrapping_mul(0x85EB_CA77) >> 24
        };
        image::GrayImage::from_fn(1280, 1000, |x, y| {
            image::Luma([if y < 110 {
                if hash(x / 9, y / 9) > 150 {
                    90
                } else {
                    230
                }
            } else {
                let y = if side && x < 300 { y } else { y + scroll };
                let word = hash(x / 34, y / 24) > 90 && x % 34 < 28;
                let ink = hash(x / 3, y / 3 + 9999) > 120;
                if y % 24 < 14 && word && ink {
                    40
                } else {
                    250
                }
            }])
        })
    }
    fn small(img: &image::GrayImage) -> Vec<u8> {
        image::DynamicImage::from(img.clone())
            .resize_exact(
                FINE.0 as u32,
                FINE.1 as u32,
                image::imageops::FilterType::Triangle,
            )
            .into_luma8()
            .into_raw()
    }
    #[test]
    fn scrolling() {
        for side in [false, true] {
            let old = small(&page(0, 1, side));
            for by in [18, 37, 100, 101, 250, 400] {
                let now = small(&page(by, 1, side));
                assert_ne!(motion(&old, &now), Motion::Same, "{by} {side}");
                assert_ne!(motion(&now, &old), Motion::Same, "-{by} {side}");
            }
            assert_eq!(motion(&old, &old), Motion::Same);
        }
        // Another tab.
        let (a, b) = (small(&page(0, 1, false)), small(&page(0, 2, false)));
        assert_ne!(motion(&a, &b), Motion::Same);
    }
    #[test]
    fn video_is_not_scrolling() {
        let old = page(0, 1, false);
        let base = small(&old);
        // A small animation, an ordinary video and a large one.
        for (w, h) in [(90, 60), (640, 360), (900, 560)] {
            for frame in 1..12u32 {
                let mut now = old.clone();
                for y in 0..h {
                    for x in 0..w {
                        // Shapes that change and also drift, as in a real video.
                        let v =
                            ((x + frame * 13) / 40 * 71 + (y + frame * 7) / 30 * 37 + frame * 29)
                                % 256;
                        now.put_pixel(x + 60, y + 160, image::Luma([v as u8]))
                    }
                }
                assert_eq!(motion(&base, &small(&now)), Motion::Same, "{w} {frame}");
            }
        }
    }
    #[test]
    fn changes() {
        let n = (GRID.0 * GRID.1) as usize;
        let a = vec![100u8; n];
        let mut b = a.clone();
        assert_eq!(diff(&a, &b), 0.);
        assert_eq!(diff(&a, &[]), 1.);
        // A change in the top left corner does not matter for a click elsewhere.
        for j in 0..4 {
            for i in 0..4 {
                b[j * GRID.0 as usize + i] = 200
            }
        }
        assert!(diff(&a, &b) > 0.01);
        assert_eq!(diff_at(&a, &b, 0.8, 0.8), 0.);
        assert!(diff_at(&a, &b, 0.02, 0.02) > 0.9);
    }
}
