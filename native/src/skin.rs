//! Pictures of the virtual pointer: the one from Windows, a file or none.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::HANDLE, Graphics::Gdi::*, System::Registry::*, UI::WindowsAndMessaging::*,
    },
};
const TYPES: [(&str, &str); 6] = [
    ("cur", ""),
    ("ani", ""),
    ("png", "image/png"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
];
const LIMIT: usize = 2_000_000;
fn stored() -> Option<(PathBuf, &'static str)> {
    TYPES
        .iter()
        .map(|(ext, mime)| (home().join(format!("cursor.{ext}")), *mime))
        .find(|(p, _)| p.is_file())
}
/// The type is taken from the content: names and links are often wrong.
fn sniff(b: &[u8]) -> Result<&'static str> {
    let head = String::from_utf8_lossy(&b[..b.len().min(400)]).to_lowercase();
    let head = head.trim_start_matches('\u{feff}').trim_start();
    Ok(match b {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [0, 0, 2, 0, ..] => "cur",
        _ if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"ACON") => "ani",
        _ if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") => "webp",
        [b'P', b'K', ..] | [b'R', b'a', b'r', ..] => {
            bail!("Это архив. Распакуй его и укажи сам файл курсора")
        }
        _ if head.starts_with("<!doctype html") || head.starts_with("<html") => {
            bail!("По ссылке открывается страница, а не файл. Нужна прямая ссылка на изображение")
        }
        _ if head.contains("<svg") => "svg",
        _ => bail!("Подойдёт файл .cur, .ani, .png, .gif, .webp или .svg"),
    })
}
/// Keeps a copy, so the original file may be moved or deleted.
pub fn store(bytes: &[u8]) -> Result<()> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= LIMIT,
        "Файл курсора до 2 МБ"
    );
    let ext = sniff(bytes)?;
    let path = home().join(format!("new-cursor.{ext}"));
    save(&path, bytes)?;
    if matches!(ext, "cur" | "ani") {
        if let Err(e) = load(&path) {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
    }
    while let Some((old, _)) = stored() {
        fs::remove_file(old)?
    }
    fs::rename(path, home().join(format!("cursor.{ext}")))?;
    Ok(())
}
pub fn decode(data: &str) -> Result<Vec<u8>> {
    STANDARD.decode(data).context("Файл повреждён")
}
/// Reads a picture from a direct link or from a file on this computer.
pub fn obtain(source: &str) -> Result<Vec<u8>> {
    if source.starts_with("https://") {
        return direct::fetch(source, LIMIT);
    }
    ensure!(!source.contains("://"), "Нужна ссылка https");
    let path = PathBuf::from(source.trim_matches('"'));
    // A network path would send the user's Windows login to another computer.
    ensure!(
        path.is_absolute() && !source.starts_with(['\\', '/']),
        "Нужен полный путь к файлу на этом компьютере"
    );
    let size = fs::metadata(&path).context("Файл не найден")?.len();
    ensure!(size <= LIMIT as u64, "Файл курсора до 2 МБ");
    Ok(fs::read(path)?)
}
fn scheme() -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut size = std::mem::size_of_val(&b) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Cursors"),
            w!("Arrow"),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(b.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let text = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?]);
    (r.is_ok() && !text.trim().is_empty())
        .then(|| PathBuf::from(text))
        .filter(|p| p.is_file())
}
fn load(path: &std::path::Path) -> Result<V> {
    unsafe {
        let h = LoadImageW(
            None,
            &HSTRING::from(path),
            IMAGE_CURSOR,
            0,
            0,
            LR_LOADFROMFILE,
        )
        .context("Windows не открыла этот курсор")?;
        let r = render(h);
        let _ = DestroyCursor(HCURSOR(h.0));
        r
    }
}
fn system() -> Result<V> {
    if let Some(v) = scheme().and_then(|p| load(&p).ok()) {
        return Ok(v);
    }
    render(HANDLE(unsafe { LoadCursorW(None, IDC_ARROW)? }.0))
}
/// Draws every frame on black and on white. The difference gives transparency,
/// which works for old cursors with a mask and for new ones alike.
fn render(cursor: HANDLE) -> Result<V> {
    unsafe {
        let icon = HICON(cursor.0);
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info)?;
        let mut bm = BITMAP::default();
        let mono = info.hbmColor.is_invalid();
        let source = if mono { info.hbmMask } else { info.hbmColor };
        GetObjectW(
            source.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        );
        let _ = DeleteObject(info.hbmMask.into());
        if !mono {
            let _ = DeleteObject(info.hbmColor.into());
        }
        let (w, h) = (bm.bmWidth, if mono { bm.bmHeight / 2 } else { bm.bmHeight });
        ensure!(
            (1..=256).contains(&w) && (1..=256).contains(&h),
            "Размер курсора до 256 пикселей"
        );
        let head = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let dib = match CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(v) => v,
            Err(e) => {
                let _ = DeleteDC(dc);
                return Err(e.into());
            }
        };
        let old = SelectObject(dc, dib.into());
        let size = (w * h * 4) as usize;
        let draw = |fill: u8, step: u32| -> Option<Vec<u8>> {
            std::ptr::write_bytes(bits.cast::<u8>(), fill, size);
            DrawIconEx(dc, 0, 0, icon, w, h, step, None, DI_NORMAL).ok()?;
            let _ = GdiFlush();
            Some(std::slice::from_raw_parts(bits.cast::<u8>(), size).to_vec())
        };
        let mut frames: Vec<String> = vec![];
        for step in 0..60 {
            let (Some(black), Some(white)) = (draw(0, step), draw(255, step)) else {
                break;
            };
            let mut out = std::io::Cursor::new(vec![]);
            let img = image::RgbaImage::from_raw(w as u32, h as u32, unmix(&black, &white));
            if img
                .context("Кадр курсора")?
                .write_to(&mut out, image::ImageFormat::Png)
                .is_err()
            {
                break;
            }
            frames.push(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(out.get_ref())
            ))
        }
        SelectObject(dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        ensure!(!frames.is_empty(), "В курсоре нет изображения");
        if frames.iter().all(|f| *f == frames[0]) {
            frames.truncate(1)
        }
        Ok(json!({"src":frames,"x":info.xHotspot,"y":info.yHotspot,"w":w,"h":h}))
    }
}
fn unmix(black: &[u8], white: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(black.len());
    for (b, w) in black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(white.as_chunks::<4>().0)
    {
        let alpha = (0..3)
            .map(|i| 255 - w[i].saturating_sub(b[i]) as u32)
            .max()
            .unwrap_or(0);
        let color = |i: usize| (b[i] as u32 * 255).checked_div(alpha).unwrap_or(0).min(255) as u8;
        out.extend([color(2), color(1), color(0), alpha as u8])
    }
    out
}
/// Null means the drawn pointer of Talking itself.
pub fn skin(kind: &str) -> V {
    match kind {
        "system" => system().unwrap_or(V::Null),
        "file" => match stored() {
            Some((p, "")) => load(&p).unwrap_or(V::Null),
            Some((p, mime)) => fs::read(p).map_or(V::Null, |b| {
                json!({"src":[format!("data:{mime};base64,{}",STANDARD.encode(b))],"x":0,"y":0,"w":0,"h":0})
            }),
            _ => V::Null,
        },
        _ => V::Null,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparency() {
        // Clear, solid red (BGR order) and half-transparent white.
        let black = [0, 0, 0, 0, 0, 0, 255, 0, 128, 128, 128, 0];
        let white = [255, 255, 255, 0, 0, 0, 255, 0, 255, 255, 255, 0];
        assert_eq!(
            unmix(&black, &white),
            [0, 0, 0, 0, 255, 0, 0, 255, 255, 255, 255, 128]
        );
    }
    #[test]
    fn content() {
        assert_eq!(sniff(b"\x89PNG\r\n").unwrap(), "png");
        assert_eq!(sniff(b"RIFF\0\0\0\0ACONLIST").unwrap(), "ani");
        assert_eq!(sniff(b"\0\0\x02\0\x01\0").unwrap(), "cur");
        assert_eq!(sniff(b"<?xml version='1.0'?><svg>").unwrap(), "svg");
        for bad in [&b"<!DOCTYPE html><svg>"[..], b"PK\x03\x04", b"MZ\x90", b""] {
            assert!(sniff(bad).is_err())
        }
        for bad in [
            "http://a.b/c.png",
            r"\\host\share\c.png",
            "c.png",
            "file:///c:/c.png",
        ] {
            assert!(obtain(bad).is_err(), "{bad}")
        }
    }
    #[test]
    fn arrow() {
        let v = render(HANDLE(unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap().0)).unwrap();
        assert!(v["src"][0].as_str().unwrap().len() > 100);
        assert!(v["w"].as_i64().unwrap() >= 16);
    }
}
