//! Voice is optional, so its files are downloaded on request. Each archive has
//! a fixed checksum: anything else is thrown away.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
struct Archive {
    url: &'static str,
    name: &'static str,
    size: u64,
    hash: &'static str,
    /// Path inside the archive and the size of the unpacked file.
    files: &'static [(&'static str, u64)],
}
const ARCHIVES: [Archive; 2] = [
    Archive {
        url: "https://files.pythonhosted.org/packages/88/ea/33814eb0ec96775eda4c1d30b0d86e91d7d2cd0d84c66d3915aef0e06fa3/onnxruntime_directml-1.24.4-cp312-cp312-win_amd64.whl",
        name: "onnxruntime_directml-1.24.4-cp312-cp312-win_amd64.whl",
        size: 25_111_930,
        hash: "f2ecb68b7b7b259d2ef3112ae760149f9b5a1e7c0fbb73d539da6250a648a614",
        files: &[
            ("onnxruntime/capi/onnxruntime.dll", 21_111_832),
            ("onnxruntime/capi/DirectML.dll", 18_527_776),
            ("onnxruntime/LICENSE", 1_094),
            ("onnxruntime/ThirdPartyNotices.txt", 331_175),
        ],
    },
    Archive {
        url: "https://huggingface.co/Tdhdcd/gigaam-v4-rnnt-stream-int8-onnx/resolve/main/gigaam-v4-rnnt-stream-int8.tar",
        name: "gigaam-v4-rnnt-stream-int8.tar",
        size: 250_695_680,
        hash: "819f8f3bf414c6316543119b3658c8d30d5eac038205f961d08c19518ade13a5",
        files: &[
            ("frontend.onnx", 3_228_802),
            ("step.onnx", 240_140_760),
            ("decoder.onnx", 4_599_970),
            ("joint.onnx", 2_712_938),
            ("pieces.txt", 0),
        ],
    },
];
fn plain(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
pub fn folder() -> PathBuf {
    talking::base().join("speech")
}
impl Archive {
    fn unpacked(&self, dir: &Path) -> bool {
        self.files.iter().all(|(path, size)| {
            fs::metadata(dir.join(plain(path)))
                .is_ok_and(|m| m.len() > 0 && (*size == 0 || m.len() == *size))
        })
    }
    fn intact(&self, path: &Path) -> bool {
        let sum = || -> Result<bool> {
            let mut file = File::open(path)?;
            let mut hash = Sha256::new();
            std::io::copy(&mut file, &mut hash)?;
            Ok(format!("{:x}", hash.finalize()) == self.hash)
        };
        sum().unwrap_or(false)
    }
}
/// The files of any model that Talking can run, and the list of its pieces.
fn parts() -> impl Iterator<Item = &'static str> {
    ARCHIVES[1].files.iter().map(|v| v.0)
}
fn whole(dir: &Path) -> bool {
    parts().all(|v| fs::metadata(dir.join(v)).is_ok_and(|m| m.len() > 0))
}
/// A model chosen by the user lies next to the standard one.
fn own() -> PathBuf {
    folder().join("own")
}
/// The folder of the model in use.
pub fn model() -> PathBuf {
    if whole(&own()) {
        own()
    } else {
        folder()
    }
}
/// Where the user's own model came from. Empty for the standard one.
pub fn source() -> String {
    if !whole(&own()) {
        return String::new();
    }
    fs::read_to_string(own().join("source.txt")).unwrap_or_else(|_| "?".into())
}
pub fn ready() -> bool {
    let dir = folder();
    ARCHIVES[0].unpacked(&dir) && (whole(&own()) || ARCHIVES[1].unpacked(&dir))
}
/// Returns to the standard model.
pub fn restore(rt: &Runtime) -> Result<()> {
    ensure!(rt.lock().mic.is_empty(), "Сначала выключи микрофон");
    ensure!(STOP.lock().unwrap().is_none(), "Дождись конца загрузки");
    speech::unload();
    if own().exists() {
        fs::remove_dir_all(own()).context("Файл модели занят. Перезапусти Talking")?
    }
    rt.sync();
    Ok(())
}
static STOP: Mutex<Option<Flag>> = Mutex::new(None);
/// Starts the download, or stops the one that is going on. An empty source
/// means the standard model.
pub fn toggle(rt: &Core, source: &str) -> Result<()> {
    let source = source.trim().trim_matches('"').to_owned();
    start(rt, move |stop, show| {
        if source.is_empty() {
            run(&folder(), &ARCHIVES, stop, show)
        } else {
            replace(&source, stop, show)
        }
    })
}
/// One long job at a time. A second call stops the first job.
pub fn start(
    rt: &Core,
    job: impl FnOnce(&AtomicBool, &dyn Fn(u64)) -> Result<()> + Send + 'static,
) -> Result<()> {
    let mut running = STOP.lock().unwrap();
    if let Some(stop) = running.take() {
        stop.store(true, SeqCst);
        return Ok(());
    }
    ensure!(rt.lock().mic.is_empty(), "Сначала выключи микрофон");
    let stop = Flag::default();
    *running = Some(stop.clone());
    drop(running);
    let rt = rt.clone();
    thread::spawn(move || {
        let show = |part: u64| rt.emit("install", json!({"part":part}));
        show(0);
        let result = job(&stop, &show);
        let mut running = STOP.lock().unwrap();
        if running.as_ref().is_some_and(|v| Arc::ptr_eq(v, &stop)) {
            *running = None
        }
        drop(running);
        let text = match &result {
            Ok(()) => String::new(),
            Err(_) if stop.load(SeqCst) => {
                "Загрузка остановлена. Скачанное сохранено, её можно продолжить".into()
            }
            Err(e) => format!("Модель речи не установлена: {e:#}"),
        };
        rt.sync();
        rt.emit(
            "install",
            json!({"done":true,"ok":result.is_ok(),"text":tr(&text)}),
        )
    });
    Ok(())
}
/// `show` gets the percentage of everything there is to download.
fn run(dir: &Path, archives: &[Archive], stop: &AtomicBool, show: &dyn Fn(u64)) -> Result<()> {
    fs::create_dir_all(dir)?;
    let all: u64 = archives.iter().map(|a| a.size).sum();
    let mut before = 0;
    for a in archives {
        if !a.unpacked(dir) {
            // A file the user has put here by hand is used as well.
            let path = dir.join(a.name);
            if !a.intact(&path) {
                let part = dir.join(format!("{}.part", a.name));
                load(a.url, a.size, &part, stop, &|have| {
                    show((before + have) * 100 / all)
                })?;
                if !a.intact(&part) {
                    let _ = fs::remove_file(&part);
                    bail!("Файл {} не прошёл проверку", a.name)
                }
                fs::rename(&part, &path)?
            }
            check(stop)?;
            if a.name.ends_with(".tar") {
                untar(&path, a.files, dir)?
            } else {
                unzip(&path, a.files, dir)?
            }
            ensure!(a.unpacked(dir), "Архив {} неполный", a.name);
            let _ = fs::remove_file(&path);
        }
        before += a.size;
        show(before * 100 / all)
    }
    // A new runtime may change which device is faster.
    let _ = fs::remove_file(dir.join("device.txt"));
    Ok(())
}
/// Links of a model: one archive, or the address of a folder with its files.
fn links(source: &str) -> Vec<(String, &'static str)> {
    let source = source.trim_end_matches('/').replace("/blob/", "/resolve/");
    let bare = source.split(['?', '#']).next().unwrap_or(&source);
    if bare.ends_with(".tar") {
        return vec![(source, "")];
    }
    let base = match bare.strip_prefix("https://huggingface.co/") {
        // The page of a repository or of a folder in it.
        Some(v) if v.split('/').count() == 2 => format!("{bare}/resolve/main"),
        _ => bare.replace("/tree/", "/resolve/"),
    };
    parts().map(|v| (format!("{base}/{v}"), v)).collect()
}
/// Puts another model in place of the current one, but only after it has worked.
fn replace(source: &str, stop: &AtomicBool, show: &dyn Fn(u64)) -> Result<()> {
    let dir = folder();
    run(&dir, &ARCHIVES[..1], stop, &|_| ())?;
    let new = dir.join("new");
    if new.exists() {
        fs::remove_dir_all(&new)?
    }
    fs::create_dir_all(&new).context("Нет доступа к папке модели")?;
    let result = gather(source, &dir, &new, stop, show).and_then(|()| {
        ensure!(
            whole(&new),
            "Нужны файлы frontend.onnx, step.onnx, decoder.onnx, joint.onnx и pieces.txt"
        );
        speech::unload();
        speech::try_out(&new).context("Эта модель не подходит")?;
        check(stop)?;
        fs::write(new.join("source.txt"), source)?;
        if own().exists() {
            fs::remove_dir_all(own()).context("Файл модели занят. Перезапусти Talking")?
        }
        fs::rename(&new, own()).context("Файл модели занят. Перезапусти Talking")
    });
    let _ = fs::remove_dir_all(&new);
    result
}
fn gather(
    source: &str,
    dir: &Path,
    new: &Path,
    stop: &AtomicBool,
    show: &dyn Fn(u64),
) -> Result<()> {
    if !source.contains("://") {
        let path = Path::new(source);
        if path.is_file() {
            return untar(path, ARCHIVES[1].files, new);
        }
        ensure!(path.is_dir(), "Нет такой папки или файла");
        for name in parts() {
            check(stop)?;
            let from = path.join(name);
            fs::copy(&from, new.join(name)).with_context(|| format!("Не найден файл {name}"))?;
        }
        return Ok(());
    }
    let mut files = vec![];
    for (url, name) in links(source) {
        check(stop)?;
        let size = direct::download(&url, 0)?
            .body()
            .content_length()
            .context("Сайт не сообщил размер файла")?;
        ensure!(size < 4 << 30, "Файл больше 4 ГБ");
        files.push((url, name, size))
    }
    let all = files.iter().map(|v| v.2).sum::<u64>().max(1);
    let mut before = 0;
    for (url, name, size) in files {
        // The name depends on the link, so parts of two models never mix.
        let hash = format!("{:x}", Sha256::digest(format!("{url} {size}")));
        let part = dir.join(format!("own-{}.part", &hash[..16]));
        load(&url, size, &part, stop, &|have| {
            show((before + have) * 100 / all)
        })?;
        if name.is_empty() {
            untar(&part, ARCHIVES[1].files, new)?;
            fs::remove_file(&part)?
        } else {
            fs::rename(&part, new.join(name))?
        }
        before += size
    }
    Ok(())
}
/// Downloads into `part` and goes on from where the last attempt stopped.
pub(crate) fn load(
    url: &str,
    size: u64,
    part: &Path,
    stop: &AtomicBool,
    show: &dyn Fn(u64),
) -> Result<()> {
    let mut out = File::options()
        .create(true)
        .append(true)
        .open(part)
        .context("Нет доступа к папке модели")?;
    let mut fails = 0;
    loop {
        let mut have = out.metadata()?.len();
        if have > size {
            out.set_len(0)?;
            have = 0
        }
        if have == size {
            return Ok(());
        }
        let mut attempt = || -> Result<()> {
            let mut response = direct::download(url, have)?;
            if response.status().as_u16() != 206 && have > 0 {
                out.set_len(0)?;
                have = 0
            }
            let mut body = response.body_mut().with_config().limit(size + 1).reader();
            let mut block = vec![0; 1 << 17];
            let mut shown = 0;
            loop {
                check(stop)?;
                let n = body.read(&mut block)?;
                if n == 0 {
                    break;
                }
                out.write_all(&block[..n])?;
                have += n as u64;
                if have / (1 << 20) != shown {
                    shown = have / (1 << 20);
                    show(have)
                }
            }
            ensure!(have >= size, "Связь прервалась");
            Ok(())
        };
        if let Err(e) = attempt() {
            check(stop)?;
            fails += 1;
            if fails > 4 {
                return Err(e);
            }
            thread::sleep(Duration::from_secs(fails))
        }
    }
}
/// Writes next to the target first, so a broken file never looks finished.
fn place(from: &mut (impl Read + ?Sized), dir: &Path, path: &str) -> Result<()> {
    let to = dir.join(plain(path));
    let new = to.with_extension("new");
    let mut out = File::create(&new).context("Нет доступа к папке модели")?;
    std::io::copy(from, &mut out)?;
    drop(out);
    fs::rename(new, to).context("Файл модели занят. Перезапусти Talking")
}
fn untar(path: &Path, files: &[(&str, u64)], dir: &Path) -> Result<()> {
    let mut tar = File::open(path)?;
    let mut at = 0;
    loop {
        let mut head = [0; 512];
        tar.seek(SeekFrom::Start(at))?;
        if tar.read_exact(&mut head).is_err() || head[0] == 0 {
            return Ok(());
        }
        let text = |part: &[u8]| -> String {
            let end = part.iter().position(|b| *b == 0).unwrap_or(part.len());
            String::from_utf8_lossy(&part[..end]).trim().to_owned()
        };
        let size = u64::from_str_radix(&text(&head[124..136]), 8).context("Архив повреждён")?;
        let name = text(&head[..100]);
        let wanted = files.iter().find(|(f, _)| plain(f) == plain(&name));
        if let (Some((f, _)), 0 | b'0') = (wanted, head[156]) {
            place(&mut (&mut tar).take(size), dir, f)?
        }
        at += 512 + size.div_ceil(512) * 512
    }
}
fn unzip(path: &Path, files: &[(&str, u64)], dir: &Path) -> Result<()> {
    each(
        &fs::read(path)?,
        &mut |name, body| match files.iter().find(|(f, _)| *f == name) {
            Some((f, _)) => place(body, dir, f),
            None => Ok(()),
        },
    )
}
/// Russian names in archives made by Windows itself.
fn old(name: &[u8]) -> String {
    let letter = |b: &u8| match b {
        0x80..=0xaf => char::from_u32(0x410 + u32::from(*b) - 0x80).unwrap(),
        0xe0..=0xef => char::from_u32(0x440 + u32::from(*b) - 0xe0).unwrap(),
        0xf0 => 'Ё',
        0xf1 => 'ё',
        0..=0x7f => *b as char,
        _ => '\u{fffd}',
    };
    name.iter().map(letter).collect()
}
type Taker<'a> = dyn FnMut(&str, &mut dyn Read) -> Result<()> + 'a;
/// Gives every file of a zip archive to `take`.
pub fn each(zip: &[u8], take: &mut Taker) -> Result<()> {
    let broken = "Архив повреждён";
    let number = |at: usize, len: usize| -> Result<usize> {
        let b = zip.get(at..at + len).context(broken)?;
        Ok(b.iter().rev().fold(0, |n, v| n << 8 | *v as usize))
    };
    // The list of files is at the end.
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06");
    let end = end.context(broken)?;
    let mut at = number(end + 16, 4)?;
    for _ in 0..number(end + 10, 2)? {
        let (method, packed) = (number(at + 10, 2)?, number(at + 20, 4)?);
        let (name, extra, note) = (
            number(at + 28, 2)?,
            number(at + 30, 2)?,
            number(at + 32, 2)?,
        );
        let head = number(at + 42, 4)?;
        let title = zip.get(at + 46..at + 46 + name).context(broken)?;
        let title = String::from_utf8(title.to_vec()).unwrap_or_else(|_| old(title));
        if !title.ends_with('/') {
            let from = head + 30 + number(head + 26, 2)? + number(head + 28, 2)?;
            let mut data = zip.get(from..from + packed).context(broken)?;
            match method {
                0 => take(&title, &mut data)?,
                8 => take(&title, &mut flate2::read::DeflateDecoder::new(data))?,
                _ => bail!(broken),
            }
        }
        at += 46 + name + extra + note
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archives() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dir = dir.path();
        let files = [("a/one.txt", 5), ("two.txt", 0)];
        let read = |n: &str| fs::read_to_string(dir.join(n)).unwrap_or_default();
        // tar: a header of 512 bytes, then the data in blocks of 512.
        let mut tar = vec![];
        for (name, body) in [
            ("./one.txt", "hello"),
            ("skip.txt", "no"),
            ("two.txt", "мир"),
        ] {
            let mut head = vec![0; 512];
            head[..name.len()].copy_from_slice(name.as_bytes());
            let size = format!("{:011o}", body.len());
            head[124..135].copy_from_slice(size.as_bytes());
            head[156] = b'0';
            tar.extend(head);
            tar.extend(body.bytes());
            tar.resize(tar.len().div_ceil(512) * 512, 0)
        }
        tar.extend([0; 1024]);
        fs::write(dir.join("t.tar"), &tar)?;
        untar(&dir.join("t.tar"), &files, dir)?;
        assert_eq!(
            (read("one.txt"), read("two.txt")),
            ("hello".into(), "мир".into())
        );
        assert!(!dir.join("skip.txt").exists());
        // zip: local records, then the list.
        let (mut zip, mut list) = (vec![], vec![]);
        for (name, body, method) in [("a/one.txt", "HELLO", 8u16), ("b/one.txt", "no", 0)] {
            let data = if method == 8 {
                let mut e = flate2::write::DeflateEncoder::new(vec![], Default::default());
                e.write_all(body.as_bytes())?;
                e.finish()?
            } else {
                body.into()
            };
            let head = zip.len() as u32;
            let mut fields = vec![20, 0, 20, 0, 0, 0];
            fields.extend(method.to_le_bytes());
            fields.extend([0; 8]);
            fields.extend((data.len() as u32).to_le_bytes());
            fields.extend((body.len() as u32).to_le_bytes());
            fields.extend((name.len() as u16).to_le_bytes());
            fields.extend([0, 0]);
            zip.extend(b"PK\x03\x04");
            zip.extend(&fields[2..]);
            zip.extend(name.bytes());
            zip.extend(data);
            list.extend(b"PK\x01\x02");
            list.extend(&fields);
            list.extend([0; 10]);
            list.extend(head.to_le_bytes());
            list.extend(name.bytes())
        }
        let at = zip.len() as u32;
        zip.extend(&list);
        zip.extend(b"PK\x05\x06\0\0\0\0\x02\0\x02\0");
        zip.extend((list.len() as u32).to_le_bytes());
        zip.extend(at.to_le_bytes());
        zip.extend([0, 0]);
        fs::write(dir.join("t.zip"), &zip)?;
        unzip(&dir.join("t.zip"), &files, dir)?;
        assert_eq!(read("one.txt"), "HELLO");
        fs::write(dir.join("t.zip"), &zip[..zip.len() - 30])?;
        assert!(unzip(&dir.join("t.zip"), &files, dir).is_err());
        Ok(())
    }
    /// The server breaks the connection halfway, and the rest is asked for.
    #[test]
    fn goes_on() -> Result<()> {
        use std::io::{BufRead, BufReader};
        let body: Vec<u8> = (0..300_000u32).map(|v| (v % 251) as u8).collect();
        let server = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/file", server.local_addr()?);
        let data = body.clone();
        let worker = thread::spawn(move || {
            let mut asked = vec![];
            for turn in 0..2 {
                let (mut socket, _) = server.accept().unwrap();
                let mut from = 0;
                for line in BufReader::new(&socket).lines() {
                    let line = line.unwrap().to_lowercase();
                    if let Some(v) = line.strip_prefix("range: bytes=") {
                        from = v.trim_end_matches('-').parse().unwrap()
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                asked.push(from);
                let status = if from > 0 { "206 Partial" } else { "200 OK" };
                let rest = &data[from..];
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                    rest.len()
                );
                let count = if turn == 0 { 170_000 } else { rest.len() };
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(&rest[..count]);
            }
            asked
        });
        let hash = format!("{:x}", Sha256::digest(&body));
        let a = Archive {
            url: url.leak(),
            name: "file",
            size: body.len() as u64,
            hash: hash.leak(),
            files: &[],
        };
        let dir = tempfile::tempdir()?;
        let part = dir.path().join("part");
        load(a.url, a.size, &part, &AtomicBool::new(false), &|_| ())?;
        assert!(a.intact(&part));
        assert_eq!(worker.join().unwrap()[0], 0);
        Ok(())
    }
    #[test]
    fn sources() {
        let one = "https://huggingface.co/a/b/blob/main/m.tar";
        assert_eq!(
            links(one),
            [("https://huggingface.co/a/b/resolve/main/m.tar".into(), "")]
        );
        for (from, to) in [
            (
                "https://huggingface.co/a/b/",
                "https://huggingface.co/a/b/resolve/main",
            ),
            (
                "https://huggingface.co/a/b/tree/main/x",
                "https://huggingface.co/a/b/resolve/main/x",
            ),
            ("https://my.site/model", "https://my.site/model"),
        ] {
            let found = links(from);
            assert_eq!(found.len(), 5);
            assert_eq!(found[0], (format!("{to}/frontend.onnx"), "frontend.onnx"))
        }
    }
    #[test]
    #[ignore = "uses the real ONNX Runtime package"]
    fn package() -> Result<()> {
        let from = std::env::var("TALKING_SPEECH_PACKAGE")?;
        let a = &ARCHIVES[0];
        let dir = tempfile::tempdir()?;
        assert!(a.intact(Path::new(&from)));
        unzip(Path::new(&from), a.files, dir.path())?;
        assert!(a.unpacked(dir.path()));
        Ok(())
    }
}
