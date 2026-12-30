use super::*;
#[path = "guide.rs"]
pub mod guide;
#[path = "workspace.rs"]
pub mod workspace;
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    mem::size_of,
};
use uiautomation::{
    patterns::*,
    types::{ControlType, ExpandCollapseState, TreeScope, UIProperty},
    variants::Variant,
    UIAutomation, UIElement,
};
use windows::{
    core::{w, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::Xps::*,
        System::Threading::*,
        UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};
fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
pub fn title(h: HWND) -> String {
    let mut b = [0; 1024];
    let len = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..len as usize])
}
pub fn class(h: HWND) -> String {
    let mut b = [0; 256];
    let len = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..len as usize])
}
fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut p));
    }
    p
}
fn process_name(pid: u32) -> Result<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let mut b = [0; 32768];
        let mut len = b.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r?;
        Ok(PathBuf::from(String::from_utf16_lossy(&b[..len as usize]))
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into())
    }
}
fn rect(h: HWND) -> Result<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r)? }
    Ok(r)
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Target {
    h: isize,
    pid: u32,
    pub name: String,
    monitor: String,
}
fn sensitive(exe: &str) -> bool {
    matches!(
        exe.to_ascii_lowercase().as_str(),
        "1password"
            | "1password7"
            | "bitwarden"
            | "keepass"
            | "keepassxc"
            | "dashlane"
            | "proton pass"
            | "protonpass"
            | "lastpass"
            | "credentialuibroker"
            | "logonui"
            | "consent"
    )
}
fn protect(h: HWND) -> Result<()> {
    let exe = process_name(pid(h))?;
    ensure!(!sensitive(&exe), "Защищённое окно");
    Ok(())
}
impl Target {
    pub(crate) fn visual_handle(&self) -> Result<isize> {
        let h = self.valid()?;
        ensure!(
            unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() },
            "Window is hidden"
        );
        Ok(self.h)
    }
    pub(crate) fn audio_source(&self) -> Result<(u32, String)> {
        self.valid()?;
        Ok((self.pid, process_name(self.pid)?))
    }
    fn valid(&self) -> Result<HWND> {
        let h = hwnd(self.h);
        ensure!(
            self.pid != 0 && self.pid == pid(h) && self.pid != std::process::id(),
            "Окно закрыто или заменено"
        );
        protect(h)?;
        Ok(h)
    }
}
pub fn windows() -> Result<Vec<Target>> {
    unsafe extern "system" fn add(h: HWND, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<Target>);
        let p = pid(h);
        if p != 0 && p != std::process::id() && IsWindowVisible(h).as_bool() {
            let t = title(h);
            if !t.is_empty() {
                let Ok(exe) = process_name(p) else {
                    return BOOL(1);
                };
                if sensitive(&exe) {
                    return BOOL(1);
                }
                let mut mi = MONITORINFOEXW::default();
                mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
                let _ = GetMonitorInfoW(
                    MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),
                    &mut mi.monitorInfo,
                );
                let monitor = String::from_utf16_lossy(&mi.szDevice)
                    .trim_matches('\0')
                    .trim_start_matches(r"\\.\")
                    .to_string();
                list.push(Target {
                    h: h.0 as isize,
                    pid: p,
                    name: format!("{} · {exe}", t.chars().take(85).collect::<String>()),
                    monitor,
                })
            }
        }
        BOOL(1)
    }
    let mut targets = vec![];
    unsafe { EnumWindows(Some(add), LPARAM(&mut targets as *mut Vec<Target> as isize))? }
    Ok(targets)
}
pub fn emergency(rt: Core) {
    thread::spawn(move || {
        let mut sweep = Instant::now();
        let mut was = false;
        let mut esc = false;
        let mut last: Option<Instant> = None;
        loop {
            let down = [0x11, 0x12, 0x7b]
                .into_iter()
                .all(|k| unsafe { GetAsyncKeyState(k) < 0 });
            if down && !was {
                rt.cancel();
                rt.listen_stop.store(true, SeqCst);
                rt.testing.store(false, SeqCst);
                *rt.cable.lock().unwrap() = Default::default();
                rt.silence();
                rt.emit("voice_stop", V::Null);
                loopback::stop(&rt);
                rt.lock().auto = false;
                rt.note("Экстренная остановка · голос и автоматический режим выключены");
                rt.sync()
            }
            was = down;
            let pressed = unsafe { GetAsyncKeyState(0x1b) < 0 };
            if pressed && !esc && !rt.synthetic() {
                rt.silence();
                if last.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
                    last = None;
                    if rt.lock().busy || rt.spaces.active() {
                        rt.cancel();
                        rt.note("Остановлено двойным Esc")
                    }
                } else {
                    last = Some(Instant::now())
                }
            }
            esc = pressed;
            if sweep.elapsed() > Duration::from_secs(5) {
                rt.spaces.prune(&rt);
                sweep = Instant::now()
            }
            rt.rest();
            thread::sleep(Duration::from_millis(25));
        }
    });
}
// Executed in a helper process so a hung PrintWindow cannot block the agent.
/// Some games draw past the window system and give a black picture. They are
/// copied from the screen, but only if nothing covers the window.
pub fn grab(handle: isize) -> Result<image::DynamicImage> {
    protect(hwnd(handle))?;
    let img = shoot(handle, false);
    let dark = img.as_ref().map_or(true, |v| {
        v.as_bytes()
            .as_chunks::<{ 4 * 61 }>()
            .0
            .iter()
            .all(|p| p[..3] == [0; 3])
    });
    if dark && open(hwnd(handle)) {
        if let Ok(v) = shoot(handle, true) {
            return Ok(v);
        }
    }
    img
}
fn open(h: HWND) -> bool {
    let Ok(r) = rect(h) else { return false };
    let (w, d) = (r.right - r.left, r.bottom - r.top);
    (1..10).all(|i| {
        (1..10).all(|j| {
            let p = POINT {
                x: r.left + w * i / 10,
                y: r.top + d * j / 10,
            };
            unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) == h }
        })
    })
}
fn shoot(handle: isize, screen: bool) -> Result<image::DynamicImage> {
    unsafe {
        let h = hwnd(handle);
        let r = rect(h)?;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        ensure!(
            width > 1 && height > 1 && i64::from(width) * i64::from(height) <= 40000000,
            "Размер окна"
        );
        let source = GetWindowDC(Some(h));
        let dc = CreateCompatibleDC(Some(source));
        let bm = CreateCompatibleBitmap(source, width, height);
        let old = SelectObject(dc, bm.into());
        let drawn = if screen {
            let desktop = GetDC(None);
            let done = BitBlt(
                dc,
                0,
                0,
                width,
                height,
                Some(desktop),
                r.left,
                r.top,
                SRCCOPY,
            )
            .is_ok();
            ReleaseDC(None, desktop);
            done
        } else {
            PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool()
        };
        SelectObject(dc, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut b = vec![0u8; (width * height * 4) as usize];
        let copied = GetDIBits(
            dc,
            bm,
            0,
            height as u32,
            Some(b.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        // Released before any error: the watcher runs this several times a second.
        let _ = DeleteObject(bm.into());
        let _ = DeleteDC(dc);
        ReleaseDC(Some(h), source);
        ensure!(drawn && copied == height, "Нет снимка");
        for px in b.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255
        }
        Ok(image::DynamicImage::ImageRgba8(
            image::RgbaImage::from_raw(width as u32, height as u32, b).unwrap(),
        ))
    }
}
pub fn capture(handle: isize) -> Result<()> {
    let mut img = grab(handle)?;
    if img.width() > 1600 || img.height() > 1100 {
        img = img.thumbnail(1600, 1100)
    }
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png)?;
    std::io::stdout().write_all(out.get_ref())?;
    Ok(())
}
fn catalog(stop: &AtomicBool) -> Result<Vec<(String, String)>> {
    let mut apps = vec![
        (
            "Проводник / Explorer".into(),
            "shell:MyComputerFolder".into(),
        ),
        ("Загрузки / Downloads".into(), "shell:Downloads".into()),
    ];
    let dir = PathBuf::from(std::env::var("APPDATA")?)
        .join("Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar");
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "lnk") {
            apps.push((
                format!(
                    "{} · панель задач",
                    p.file_stem().unwrap().to_string_lossy()
                ),
                p.to_string_lossy().into(),
            ))
        }
    }
    let raw=process::run(process::cmd("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding=[Text.Encoding]::UTF8; ConvertTo-Json -Compress -InputObject @(Get-StartApps | Select-Object Name,AppID)"]),vec![],stop,18)?;
    for v in serde_json::from_slice::<Vec<V>>(&raw)? {
        if !s(&v, "AppID").is_empty() {
            apps.push((
                s(&v, "Name").into(),
                format!("shell:AppsFolder\\{}", s(&v, "AppID")),
            ))
        }
    }
    Ok(apps)
}
fn norm(t: &str) -> String {
    t.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
static CATALOG: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
/// Reads the Start menu ahead of time so the first launch does not wait for it.
pub fn prepare() {
    thread::spawn(|| {
        if let Ok(v) = catalog(&AtomicBool::new(false)) {
            *CATALOG.lock().unwrap() = v
        }
    });
}
fn programs(stop: &AtomicBool) -> Result<Vec<(String, String)>> {
    let ready = CATALOG.lock().unwrap().clone();
    if !ready.is_empty() {
        return Ok(ready);
    }
    let v = catalog(stop)?;
    *CATALOG.lock().unwrap() = v.clone();
    Ok(v)
}
fn alias(term: &str) -> &str {
    match term {
        "notepad" => "блокнот",
        "calc" | "calculator" => "калькулятор",
        "explorer" => "проводник",
        v => v,
    }
}
/// The program name when the whole command is just "open X".
pub fn simple(task: &str) -> Option<String> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:открой|запусти|open|launch|start)\s+(?:программу\s+|приложение\s+|the\s+)?([^,;:]{2,40}?)(?:\s+(?:app|program))?[\s.!]*$").unwrap()
    });
    let name = norm(&re.captures(task)?[1]);
    (name.split(' ').count() <= 4 && !name.contains("discord") && !name.contains("дискорд"))
        .then(|| alias(&name).to_owned())
}
fn exact(apps: &[(String, String)], name: &str) -> Option<(String, String)> {
    apps.iter()
        .find(|(n, _)| {
            norm(n)
                .trim_end_matches(" · панель задач")
                .split(" / ")
                .any(|part| part == name)
        })
        .cloned()
}
/// Whether a finished "open X" names an installed program.
pub fn known(task: &str) -> bool {
    simple(task).is_some_and(|name| exact(&CATALOG.lock().unwrap(), &name).is_some())
}
/// Opens an exactly matching program without asking the model.
pub fn quick(rt: &Runtime, task: &str, options: &V) -> Result<Option<String>> {
    if rt.lock().guide {
        return Ok(None);
    }
    let Some(name) = simple(task) else {
        return Ok(None);
    };
    let Some((title, path)) = exact(&programs(&rt.stop)?, &name) else {
        return Ok(None);
    };
    if windows()?.iter().any(|t| norm(&t.name).contains(&name)) {
        return Ok(None);
    }
    policy::allowed(options, "computer", &json!({"action":"launch"}), &V::Null)?;
    if rt.lock().guide {
        return Ok(None);
    }
    let fresh = start(rt, &title, &path, options["background"] == true)?;
    Ok(Some(if fresh.is_empty() {
        format!("Запустил «{title}», окно ещё не появилось.")
    } else {
        format!("Открыл «{title}».")
    }))
}
/// Opens a link from an answer in the user's browser. An answer may repeat text
/// of a web page, so only a plain https address is accepted.
pub fn browse(url: &str) -> Result<()> {
    ensure!(link(url), "Ссылка недоступна.");
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(r.0 as usize > 32, "Ошибка запуска");
    Ok(())
}
fn link(url: &str) -> bool {
    url.len() <= 2000
        && url.strip_prefix("https://").is_some_and(|v| {
            v.starts_with(|c: char| c.is_alphanumeric())
                && !v
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>'))
        })
}
/// Launches a program and returns as soon as its window appears.
fn start(rt: &Runtime, name: &str, path: &str, bg: bool) -> Result<Vec<Target>> {
    rt.approve(&format!("Запустить программу?\n{name}\n{path}"))?;
    let known: HashSet<isize> = windows()?.iter().map(|t| t.h).collect();
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            if bg { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL },
        )
    };
    ensure!(r.0 as usize > 32, "Ошибка запуска");
    let begin = Instant::now();
    loop {
        check(&rt.stop)?;
        let fresh: Vec<_> = windows()?
            .into_iter()
            .filter(|t| !known.contains(&t.h))
            .collect();
        if !fresh.is_empty() || begin.elapsed() > Duration::from_secs(4) {
            return Ok(fresh);
        }
        thread::sleep(Duration::from_millis(60))
    }
}
/// Waits until the set of windows and titles stops changing, 120 to 700 ms.
fn settle(stop: &AtomicBool) -> Result<()> {
    let view = || -> Result<Vec<(isize, String)>> {
        Ok(windows()?.into_iter().map(|t| (t.h, t.name)).collect())
    };
    let begin = Instant::now();
    let mut calm = Instant::now();
    let mut last = view()?;
    while calm.elapsed() < Duration::from_millis(120)
        && begin.elapsed() < Duration::from_millis(700)
    {
        check(stop)?;
        thread::sleep(Duration::from_millis(30));
        let now = view()?;
        if now != last {
            last = now;
            calm = Instant::now()
        }
    }
    Ok(())
}
fn choose(a: &V) -> Result<usize> {
    Ok(a["id"].as_u64().context("Нужен ID")? as usize)
}
fn input(keys: &[INPUT]) -> Result<()> {
    ensure!(
        unsafe { SendInput(keys, size_of::<INPUT>() as i32) } == keys.len() as u32,
        "Ввод недоступен"
    );
    Ok(())
}
fn key(code: u16, unicode: bool, up: bool) -> INPUT {
    let mut ki = KEYBDINPUT::default();
    if unicode {
        ki.wScan = code;
        ki.dwFlags = KEYEVENTF_UNICODE
    } else {
        ki.wVk = VIRTUAL_KEY(code)
    }
    if up {
        ki.dwFlags |= KEYEVENTF_KEYUP
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}
/// Key codes of a combination, modifiers first.
pub fn codes(text: &str) -> Result<Vec<u16>> {
    let text = text.to_lowercase().replace(' ', "");
    let mut out = vec![];
    let parts: Vec<_> = text.split('+').collect();
    let (last, mods) = parts.split_last().context("Клавиша")?;
    for m in mods {
        let code = match *m {
            "ctrl" => 17,
            "shift" => 16,
            "alt" => 18,
            _ => bail!("Недоступная комбинация"),
        };
        ensure!(!out.contains(&code), "Недоступная комбинация");
        out.push(code)
    }
    let code = match *last {
        "enter" => 13,
        "tab" => 9,
        "esc" => 27,
        "space" => 32,
        "backspace" => 8,
        "delete" | "del" => 46,
        "insert" => 45,
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "home" => 36,
        "end" => 35,
        "pageup" => 33,
        "pagedown" => 34,
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
            k.as_bytes()[0].to_ascii_uppercase() as u16
        }
        k => {
            let n: u16 = k
                .strip_prefix('f')
                .and_then(|n| n.parse().ok())
                .context("Недоступная комбинация")?;
            ensure!((1..=12).contains(&n), "Недоступная комбинация");
            111 + n
        }
    };
    // These leave the window or the user's session.
    ensure!(
        !(out.contains(&18) && matches!(code, 9 | 27 | 32 | 115) || out == [17] && code == 27),
        "Недоступная комбинация"
    );
    out.push(code);
    Ok(out)
}
fn press(keys: &[u16]) -> Vec<INPUT> {
    keys.iter()
        .map(|&k| key(k, false, false))
        .chain(keys.iter().rev().map(|&k| key(k, false, true)))
        .collect()
}
// Send an actual Windows movement packet to foreground clients that ignore
// cursor warps. Windows still marks this input as synthetic.
fn absolute_axis(pixel: i32, origin: i32, span: i32) -> Result<i32> {
    let delta = i64::from(pixel) - i64::from(origin);
    ensure!(
        (1..=65536).contains(&span) && (0..i64::from(span)).contains(&delta),
        "Outside virtual desktop"
    );
    Ok((((2 * delta + 1) * 32768) / i64::from(span)) as i32)
}
fn move_shared(p: POINT) -> Result<()> {
    let metric = |which| unsafe { GetSystemMetrics(which) };
    let dx = absolute_axis(p.x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN))?;
    let dy = absolute_axis(p.y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN))?;
    let mut packet = mouse(
        MOUSEEVENTF_MOVE
            | MOUSEEVENTF_ABSOLUTE
            | MOUSEEVENTF_VIRTUALDESK
            | MOUSEEVENTF_MOVE_NOCOALESCE,
        0,
    );
    packet.Anonymous.mi.dx = dx;
    packet.Anonymous.mi.dy = dy;
    input(&[packet])?;
    // Absolute packets can land one pixel off on an offset desktop.
    // Correct only a stationary rounding error, before any click.
    if let Some((x, y)) = cursor() {
        if (x, y) != (p.x, p.y) && x.abs_diff(p.x) <= 1 && y.abs_diff(p.y) <= 1 {
            thread::sleep(Duration::from_millis(8));
            ensure!(cursor() == Some((x, y)), "Pointer moved");
            unsafe { SetCursorPos(p.x, p.y)? };
        }
    }
    ensure!(cursor() == Some((p.x, p.y)), "Pointer moved or constrained");
    Ok(())
}
fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data as u32,
                ..Default::default()
            },
        },
    }
}
pub fn pointing(op: &str) -> bool {
    matches!(
        op,
        "point" | "double" | "right" | "scroll" | "drag" | "hover"
    )
}
fn ancestry(ui: &UIAutomation, e: &UIElement, h: HWND, toolbar: bool) -> Result<bool> {
    let walker = ui.get_control_view_walker()?;
    let mut item = e.clone();
    let mut found = false;
    for _ in 0..64 {
        item = walker.get_parent(&item)?;
        let ty = item.get_control_type()?;
        if toolbar && ty == ControlType::Document {
            return Ok(false);
        }
        if ty == ControlType::ToolBar {
            found = true
        }
        if item.get_native_window_handle().map(isize::from).ok() == Some(h.0 as isize) {
            return Ok(!toolbar || found && ty == ControlType::Window);
        }
    }
    Ok(false)
}
struct Control {
    e: UIElement,
    name: String,
    click: &'static str,
    fill: bool,
}
impl Control {
    fn inspect(e: UIElement) -> Result<Self> {
        ensure!(!e.is_password()? && !e.is_offscreen()?, "Скрыто");
        let enabled = e.is_enabled()?;
        let click = if !enabled {
            ""
        } else if e.get_pattern::<UIInvokePattern>().is_ok() {
            "invoke"
        } else if e.get_pattern::<UISelectionItemPattern>().is_ok() {
            "select"
        } else if e.get_pattern::<UITogglePattern>().is_ok() {
            "toggle"
        } else if e.get_pattern::<UIExpandCollapsePattern>().is_ok() {
            "expand"
        } else {
            ""
        };
        let fill = enabled
            && e.get_pattern::<UIValuePattern>()
                .is_ok_and(|v| v.is_readonly() == Ok(false));
        let name = e.get_name()?.chars().take(145).collect::<String>();
        ensure!(!name.is_empty() || !click.is_empty() || fill, "Пусто");
        Ok(Self {
            e,
            name,
            click,
            fill,
        })
    }
    fn act(&self, ui: &UIAutomation, h: HWND, bg: bool, op: &str, text: &str) -> Result<()> {
        let e = &self.e;
        ensure!(
            e.is_enabled()?
                && !e.is_password()?
                && !e.is_offscreen()?
                && ancestry(ui, e, h, false)?
                && e.get_name()?.chars().take(145).eq(self.name.chars()),
            "Элемент изменился"
        );
        if op == "fill" {
            ensure!(self.fill, "Поле недоступно");
            let pattern = e.get_pattern::<UIValuePattern>()?;
            pattern.set_value(text)?;
            ensure!(pattern.get_value()? == text, "Поле не подтвердило ввод");
            return Ok(());
        }
        match self.click {
            "invoke" => {
                let child = hwnd(
                    e.get_native_window_handle()
                        .map(isize::from)
                        .unwrap_or_default(),
                );
                let name = class(child).to_lowercase();
                if bg
                    && unsafe { IsChild(h, child).as_bool() }
                    && (name == "button" || name.starts_with("windowsforms10.button."))
                {
                    ensure!(
                        unsafe {
                            SendMessageTimeoutW(
                                child,
                                0xf5,
                                WPARAM(0),
                                LPARAM(0),
                                SMTO_ABORTIFHUNG,
                                1500,
                                None,
                            )
                        }
                        .0 != 0,
                        "Нет подтверждения нажатия"
                    )
                } else {
                    e.get_pattern::<UIInvokePattern>()?.invoke()?
                }
            }
            "select" => e.get_pattern::<UISelectionItemPattern>()?.select()?,
            "toggle" => e.get_pattern::<UITogglePattern>()?.toggle()?,
            "expand" => {
                let v = e.get_pattern::<UIExpandCollapsePattern>()?;
                if v.get_state()? == ExpandCollapseState::Expanded {
                    v.collapse()?
                } else {
                    v.expand()?
                }
            }
            _ => bail!("Действие недоступно"),
        }
        Ok(())
    }
}
fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}
fn moved(a: Option<(i32, i32)>, b: Option<(i32, i32)>) -> bool {
    a.zip(b)
        .is_some_and(|(a, b)| a.0.abs_diff(b.0) > 12 || a.1.abs_diff(b.1) > 12)
}
fn area(e: &UIElement) -> Result<RECT> {
    let r = e.get_bounding_rectangle()?;
    Ok(RECT {
        left: r.get_left(),
        top: r.get_top(),
        right: r.get_right(),
        bottom: r.get_bottom(),
    })
}
fn middle(r: &RECT) -> POINT {
    POINT {
        x: (r.left + r.right) / 2,
        y: (r.top + r.bottom) / 2,
    }
}
fn holds(r: &RECT, p: POINT) -> bool {
    (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y)
}
struct Shot {
    window: isize,
    rect: RECT,
    w: i32,
    h: i32,
}
impl Shot {
    fn matches(&self, h: HWND, bounds: RECT) -> bool {
        self.window == h.0 as isize && self.rect == bounds
    }
}
#[cfg(test)]
pub mod bench {
    use super::*;
    pub const LABELS: [&str; 5] = [
        "Options",
        "Save draft",
        "Next page",
        "Sort by date",
        "Cancel",
    ];
    pub struct Fixture(std::process::Child);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    impl Fixture {
        pub fn start() -> Result<Self> {
            let form = r#"
Add-Type -AssemblyName System.Windows.Forms
$form=New-Object Windows.Forms.Form
$form.Text='TalkingBenchmark'
foreach($name in 'Options','Save draft','Next page','Sort by date','Cancel'){
    $b=New-Object Windows.Forms.Button
    $b.Text=$name
    $b.Width=140
    $b.Top=32*$form.Controls.Count
    $b.Add_Click({$form.Text='Done '+$this.Text})
    $form.Controls.Add($b)
}
[Windows.Forms.Application]::Run($form)
"#;
            let f = Self(
                process::cmd("powershell.exe")
                    .args(["-NoProfile", "-NonInteractive", "-Command", form])
                    .spawn()?,
            );
            for _ in 0..100 {
                if f.target().is_ok() {
                    return Ok(f);
                }
                thread::sleep(Duration::from_millis(100));
            }
            bail!("Benchmark fixture unavailable")
        }
        fn target(&self) -> Result<Target> {
            windows()?
                .into_iter()
                .find(|t| t.pid == self.0.id() && t.name.starts_with("TalkingBenchmark ·"))
                .context("Missing fixture")
        }
        pub fn trial(&self, goal: &str, choose: impl FnOnce(V) -> Result<usize>) -> Result<bool> {
            let t = self.target()?;
            let ui = UIAutomation::new()?;
            let root = ui.element_from_handle(t.h.into())?;
            let controls = root
                .find_all(TreeScope::Descendants, &ui.get_control_view_condition()?)?
                .into_iter()
                .filter_map(|e| Control::inspect(e).ok())
                .filter(|c| LABELS.contains(&c.name.as_str()) && c.click == "invoke")
                .collect::<Vec<_>>();
            ensure!(
                controls.len() == LABELS.len(),
                "Incomplete benchmark controls"
            );
            let rows = controls
                .iter()
                .enumerate()
                .map(|(i, c)| json!([i + 1, c.name]))
                .collect::<Vec<_>>();
            let id = choose(json!(rows))?;
            let Some(item) = controls.get(id.wrapping_sub(1)) else {
                return Ok(false);
            };
            item.act(&ui, self.target()?.valid()?, true, "click", "")?;
            for _ in 0..30 {
                let name = title(t.valid()?);
                if name.starts_with("Done ") {
                    return Ok(name == format!("Done {goal}"));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Ok(false)
        }
    }
    #[test]
    #[ignore = "opens a local WinForms fixture, no network"]
    fn fixture() -> Result<()> {
        let form = Fixture::start()?;
        assert!(form.trial("Save draft", |rows| Ok(rows
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v[1] == "Save draft")
            .unwrap()
            + 1))?);
        Ok(())
    }
}
fn shared_app(list: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    !name.is_empty()
        && list.split(',').any(|app| {
            let app = app.trim().to_lowercase();
            app.strip_suffix(".exe").unwrap_or(&app) == name
        })
}
pub struct Computer {
    ui: UIAutomation,
    targets: Vec<Target>,
    current: Option<Target>,
    access: HashSet<(isize, u32)>,
    single: bool,
    catalog: Vec<(String, String)>,
    apps: Vec<(String, String)>,
    items: HashMap<usize, Control>,
    seq: usize,
    bg: bool,
    shared: Option<(isize, u32)>,
    effect_verified: bool,
    images: bool,
    pub image: Option<String>,
    shot: Option<Shot>,
    cursor: Option<(i32, i32)>,
    live: bool,
    eyes: Option<watch::Eyes>,
    /// The picture that the model has seen last.
    sent: Option<watch::Sign>,
    force: bool,
    hand: Option<isize>,
    last: Option<POINT>,
    secrets: Vec<RECT>,
    borrowed: bool,
    linked: Option<bool>,
    views: Views,
    /// What the last step has achieved, if the window cannot show it.
    said: Option<String>,
}
/// Browser windows that were opened only to look at. They stay so until the
/// task ends, however the model selects them later.
#[derive(Default)]
struct Views(HashSet<isize>);
impl Views {
    fn add(&mut self, window: isize) {
        self.0.insert(window);
    }
    fn check(&self, window: Option<isize>, op: &str) -> Result<()> {
        // These steps do not touch the current window.
        let free = matches!(
            op,
            "inspect" | "screenshot" | "show" | "select" | "search" | "launch" | "pointer"
        );
        ensure!(
            free || !window.is_some_and(|h| self.0.contains(&h)),
            "Окно открыто только для просмотра. Доступны inspect, screenshot и show"
        );
        Ok(())
    }
}
fn browser(h: HWND) -> bool {
    class(h) == "Chrome_WidgetWin_1"
        && process_name(pid(h))
            .unwrap_or_default()
            .eq_ignore_ascii_case("chrome")
}
/// A series of steps in progress.
pub struct Run {
    known: HashSet<isize>,
    before: Option<watch::Sign>,
    since: Instant,
    pub fault: Option<String>,
    halted: bool,
    /// Something was entered in the background and should have changed the screen.
    quiet: bool,
    pub done: usize,
    confirmed: bool,
}
// Standard EDIT controls report selection endpoints as UTF-16 offsets.
// Keep the expected value private and discard it immediately after checking.
struct EditProbe {
    target: HWND,
    value: UIValuePattern,
    expected: String,
}
fn inserted(before: &str, range: (usize, usize), text: &str) -> Option<String> {
    let mut units: Vec<_> = before.encode_utf16().collect();
    if range.0 > range.1 || range.1 > units.len() || text.is_empty() {
        return None;
    }
    units.splice(range.0..range.1, text.encode_utf16());
    let after = String::from_utf16(&units).ok()?;
    (before != after).then_some(after)
}
impl EditProbe {
    fn new(ui: &UIAutomation, target: HWND, text: &str) -> Option<Self> {
        let range = hand::edit_selection(target)?;
        let item = ui.element_from_handle((target.0 as isize).into()).ok()?;
        if item.is_password().ok()? {
            return None;
        }
        let value = item.get_pattern::<UIValuePattern>().ok()?;
        let expected = inserted(&value.get_value().ok()?, range, text)?;
        Some(Self {
            target,
            value,
            expected,
        })
    }
    fn matches(self, target: HWND) -> bool {
        self.target == target
            && hand::edit_selection(target).is_some()
            && self.value.get_value().is_ok_and(|v| v == self.expected)
    }
}
/// Where a step is aimed, in pixels of the screen.
#[derive(PartialEq)]
enum Aim {
    One(POINT),
    Two(POINT, POINT),
}
impl Computer {
    pub fn new(current: Option<Target>, options: &V) -> Result<Self> {
        Ok(Self {
            ui: UIAutomation::new()?,
            targets: vec![],
            single: current.is_some(),
            current,
            access: HashSet::new(),
            catalog: vec![],
            apps: vec![],
            items: HashMap::new(),
            seq: 1000,
            bg: options["background"] == true,
            shared: None,
            effect_verified: false,
            images: options["no_image"] != true,
            image: None,
            shot: None,
            cursor: None,
            live: options["live"] == true && options["no_image"] != true,
            eyes: None,
            sent: None,
            force: false,
            hand: None,
            last: None,
            secrets: vec![],
            borrowed: false,
            linked: None,
            views: Views::default(),
            said: None,
        })
    }
    /// An HWND can be reused by a different process.
    pub fn identity(&self) -> Option<(isize, u32)> {
        self.current.as_ref().map(|t| (t.h, t.pid))
    }
    /// The program whose window is being worked with.
    pub fn place(&self) -> Option<String> {
        let exe = process_name(self.current.as_ref()?.pid).ok()?;
        Some(exe.rsplit(['\\', '/']).next()?.to_lowercase())
    }
    /// Refuses to enter anything where it would become a command.
    pub fn barred(&self, a: &V) -> Result<()> {
        self.barred_at(a, None)
    }
    fn barred_at(&self, a: &V, point: Option<POINT>) -> Result<()> {
        let Some(t) = &self.current else {
            return Ok(());
        };
        let Ok(h) = t.valid() else { return Ok(()) };
        let (class, exe) = (class(h), self.place().unwrap_or_default());
        let inside = || {
            class == "Chrome_WidgetWin_1" && self.built_in(h, a, point).unwrap_or(point.is_some())
        };
        ensure!(!shell::enters(&class, &exe, a) && !inside(), shell::REFUSAL);
        Ok(())
    }
    /// The terminal inside an editor such as VS Code. The rest of its window is
    /// used as usual, so the place where the text will go decides.
    fn built_in(&self, h: HWND, a: &V, point: Option<POINT>) -> Result<bool> {
        let op = s(a, "action");
        let ours = |e: &UIElement| e.get_classname().is_ok_and(|c| c.contains("xterm"));
        if op == "fill" {
            return Ok(self.items.get(&choose(a)?).is_some_and(|c| ours(&c.e)));
        }
        if !matches!(op, "type" | "key" | "right") {
            return Ok(false);
        }
        let name = Variant::from("xterm-helper-textarea");
        let wanted = (self.ui).create_property_condition(UIProperty::ClassName, name, None)?;
        let root = self.ui.element_from_handle((h.0 as isize).into())?;
        let mut found = root.find_all(TreeScope::Descendants, &wanted)?;
        found.extend(
            self.items
                .values()
                .map(|c| &c.e)
                .filter(|e| ours(e))
                .cloned(),
        );
        if found.is_empty() {
            return Ok(false);
        }
        let aimed = if point.is_some() && op == "right" {
            point
        } else if op == "right" {
            let Aim::One(p) = self.aim(h, a)? else {
                return Ok(false);
            };
            Some(p)
        } else if found.iter().any(|e| e.has_keyboard_focus() == Ok(true)) {
            return Ok(true);
        } else {
            self.last
        };
        // Nobody knows where the text would go: first a field has to be clicked.
        let Some(p) = aimed else { return Ok(true) };
        let window = rect(h)?;
        let walker = self.ui.get_raw_view_walker()?;
        for e in found {
            let mut item = e;
            for _ in 0..6 {
                let r = area(&item)?;
                if r.right - r.left >= 120 && r.bottom - r.top >= 40 {
                    // The whole window says nothing about the terminal in it.
                    let whole = (r.bottom - r.top) * 10 >= (window.bottom - window.top) * 9;
                    if !whole && holds(&r, p) {
                        return Ok(true);
                    }
                    break;
                }
                let Ok(next) = walker.get_parent(&item) else {
                    break;
                };
                item = next
            }
        }
        Ok(false)
    }
    /// Takes settings that have changed during the task.
    pub fn tune(&mut self, old: &V, new: &V) {
        if old["background"] != new["background"] {
            self.bg = new["background"] == true
        }
        self.images = new["no_image"] != true;
        self.live = new["live"] == true && self.images;
        if !self.live {
            self.eyes = None
        }
    }
    fn spot(&self, h: HWND, a: &V, x: &str, y: &str) -> Result<POINT> {
        if x == "x" && !a["id"].is_null() {
            let control = self.items.get(&choose(a)?).context("Устаревший ID")?;
            ensure!(
                !control.e.is_offscreen()?
                    && ancestry(&self.ui, &control.e, h, false)?
                    && control
                        .e
                        .get_name()?
                        .chars()
                        .take(145)
                        .eq(control.name.chars()),
                "Элемент изменился"
            );
            let r = area(&control.e)?;
            return Ok(middle(&r));
        }
        let shot = self.shot.as_ref().context("Нужен новый снимок")?;
        let r = rect(h)?;
        ensure!(shot.matches(h, r), "Нужен новый снимок");
        let (px, py) = (
            a[x].as_i64().with_context(|| x.to_owned())?,
            a[y].as_i64().with_context(|| y.to_owned())?,
        );
        ensure!(
            (0..shot.w as i64).contains(&px) && (0..shot.h as i64).contains(&py),
            "Точка вне снимка"
        );
        // The place may have changed while the model was thinking.
        if let (Some(old), Some(now)) = (&self.sent, self.eyes.as_ref().and_then(|e| e.sign())) {
            let (fx, fy) = (px as f32 / shot.w as f32, py as f32 / shot.h as f32);
            ensure!(
                watch::diff_at(old, &now, fx, fy) < 0.4,
                "Нужен новый снимок"
            )
        }
        Ok(POINT {
            x: r.left + px as i32 * (r.right - r.left) / shot.w,
            y: r.top + py as i32 * (r.bottom - r.top) / shot.h,
        })
    }
    fn aim(&self, h: HWND, a: &V) -> Result<Aim> {
        let op = s(a, "action");
        if op == "scroll" && a["id"].is_null() && a["x"].is_null() {
            return Ok(Aim::One(middle(&rect(h)?)));
        }
        let from = self.spot(h, a, "x", "y")?;
        Ok(if op == "drag" {
            Aim::Two(from, self.spot(h, a, "x2", "y2")?)
        } else {
            Aim::One(from)
        })
    }
    /// The element under the target of a pointer step.
    fn hit(&self, a: &V) -> Option<&Control> {
        let h = self.current.as_ref()?.valid().ok()?;
        let (Aim::One(p) | Aim::Two(_, p)) = self.aim(h, a).ok()?;
        self.at_point(p)
    }
    fn at_point(&self, p: POINT) -> Option<&Control> {
        self.items
            .values()
            .filter_map(|c| Some((area(&c.e).ok()?, c)))
            .filter(|(r, c)| holds(r, p) && !c.name.is_empty())
            .min_by_key(|(r, _)| i64::from(r.right - r.left) * i64::from(r.bottom - r.top))
            .map(|(_, c)| c)
    }
    pub fn under(&self, a: &V) -> Option<String> {
        self.hit(a).map(|c| c.name.clone())
    }
    /// A press here only opens, selects or puts the cursor somewhere.
    pub fn passive(&self, a: &V) -> bool {
        let found = match s(a, "action") {
            "click" => choose(a).ok().and_then(|id| self.items.get(&id)),
            op if pointing(op) => self.hit(a),
            _ => None,
        };
        found.is_some_and(|c| {
            c.e.get_control_type().is_ok_and(|v| {
                matches!(
                    v,
                    ControlType::ComboBox
                        | ControlType::DataItem
                        | ControlType::Edit
                        | ControlType::Header
                        | ControlType::HeaderItem
                        | ControlType::Hyperlink
                        | ControlType::ListItem
                        | ControlType::ScrollBar
                        | ControlType::Slider
                        | ControlType::TabItem
                        | ControlType::TreeItem
                )
            })
        })
    }
    /// Acts through window messages. The user's mouse and focus are not touched.
    fn virtual_step(&mut self, rt: &Runtime, target: &Target, a: &V) -> Result<()> {
        let h = target.valid()?;
        let op = s(a, "action");
        let text = s(a, "text");
        ensure!(!unsafe { IsIconic(h).as_bool() }, "Окно свёрнуто");
        let hand = self.hand.map(hwnd);
        if !pointing(op) {
            ensure!(
                !self
                    .last
                    .is_some_and(|p| self.secrets.iter().any(|r| holds(r, p))),
                "Поле пароля"
            );
            rt.approve_step(a, &format!("Виртуальный ввод · {}\n{op} {text}", title(h)))?;
            target.valid()?;
            self.barred(a)?;
            return if op == "key" {
                let keys = codes(text)?;
                let probe = hand::SelectionProbe::keys(hand::focus(h, hand), &keys);
                hand::key(h, hand, &keys)?;
                if let Some(probe) = probe {
                    thread::sleep(Duration::from_millis(80));
                    self.effect_verified = probe.confirmed(hand::focus(h, hand));
                }
                Ok(())
            } else {
                let field = hand::focus(h, hand);
                let probe = EditProbe::new(&self.ui, field, text);
                ensure!(
                    target.valid()? == h && hand::focus(h, hand) == field,
                    "Поле ввода изменилось"
                );
                hand::text(h, hand, text, &rt.stop)?;
                if let Some(probe) = probe {
                    thread::sleep(Duration::from_millis(80));
                    self.effect_verified = probe.matches(hand::focus(h, hand));
                }
                Ok(())
            };
        }
        let aim = self.aim(h, a)?;
        let (Aim::One(p) | Aim::Two(p, _)) = aim;
        let amount = a["dy"].as_i64().unwrap_or(5).clamp(-30, 30) as i32;
        rt.approve_step(
            a,
            &format!("Виртуальная мышь · {}\n{op} {}, {}", title(h), p.x, p.y),
        )?;
        target.valid()?;
        ensure!(self.aim(h, a)? == aim, "Элемент изменился");
        rt.lock().mouse = "own";
        rt.pointer(h, p, op);
        self.last = Some(p);
        match aim {
            Aim::Two(from, to) => {
                rt.pointer(h, to, "drag");
                self.effect_verified = hand::drag_checked(h, from, to, |_| check(&rt.stop))?;
            }
            _ if op == "scroll" => self.effect_verified = hand::scroll(h, p, amount)?,
            _ if op == "hover" => {
                hand::hover(h, p)?;
            }
            _ => {
                let probe = hand::SelectionProbe::pointer(h, p, p, op);
                let check_menu = op == "right" && hand::popup(h) == Some(false);
                let child = hand::click(h, p, op)?;
                self.hand = Some(child.0 as isize);
                if check_menu {
                    thread::sleep(Duration::from_millis(120));
                    self.effect_verified = target.valid()? == h && hand::popup(h) == Some(true);
                }
                if let Some(probe) = probe {
                    thread::sleep(Duration::from_millis(80));
                    self.effect_verified = probe.confirmed(hand::child(h, p));
                }
            }
        }
        Ok(())
    }
    /// Identify the foreground exception before starting the focus keeper.
    pub fn prepare_input(&mut self, rt: &Core, actions: &[V]) -> Option<keeper::Keeper> {
        self.shared = None;
        if !self.single
            && self.bg
            && actions.iter().any(|a| {
                let op = s(a, "action");
                pointing(op) || matches!(op, "key" | "type")
            })
        {
            if let Some((h, pid)) = self.identity() {
                let options = rt.lock().options.clone();
                if let Ok(name) = process_name(pid) {
                    if shared_app(s(&options, "foreground_apps"), &name) {
                        self.shared = Some((h, pid));
                        return None;
                    }
                }
            }
        }
        rt.keep()
    }
    fn shared_input(&self) -> bool {
        self.bg && self.shared.is_some() && self.shared == self.identity()
    }
    fn borrow(&mut self, rt: &Runtime) -> Result<bool> {
        if self.borrowed {
            return Ok(true);
        }
        // Without an answer the task goes on with its own mouse.
        let reply = rt.question(
            "Можно взять твою мышь и клавиатуру до конца задачи?\nНастройка «Своя мышь» выключена. Если отменить или не ответить, продолжу своей виртуальной мышью.",
            None,
            false,
            "",
            Some(90),
        );
        check(&rt.stop)?;
        self.borrowed = reply.is_ok_and(|v| v == "yes");
        if !self.borrowed {
            self.bg = true;
            rt.note("Работаю своей виртуальной мышью")
        }
        Ok(self.borrowed)
    }
    fn direct(&mut self, rt: &Runtime, t: &Target, a: &V) -> Result<()> {
        let op = s(a, "action");
        let text = s(a, "text");
        let h = t.valid()?;
        let before = title(h);
        let keys = if op == "key" { codes(text)? } else { vec![] };
        let aim = if pointing(op) {
            Some(self.aim(h, a)?)
        } else {
            None
        };
        let detail = match &aim {
            Some(Aim::One(p) | Aim::Two(p, _)) => format!("{}, {}", p.x, p.y),
            _ => text.into(),
        };
        let message =
            format!("Прямое управление · {before}\n{op} {detail}\nОкно выйдет на передний план.");
        if self.shared_input() {
            ensure!(
                rt.ask(
                    &format!(
                        "{}\n{message}",
                        tr("Разрешить общий ввод для одного действия?")
                    ),
                    None,
                    false
                )? == "yes",
                Denied
            );
            check(&rt.stop)?;
            if rt.overruled() {
                return Err(Cut.into());
            }
            ensure!(
                shared_app(
                    s(&rt.lock().options, "foreground_apps"),
                    &process_name(t.pid)?
                ),
                "Input settings changed"
            );
        } else {
            rt.approve_step(a, &message)?;
        }
        t.valid()?;
        ensure!(title(h) == before, "Window changed during approval");
        rt.lock().mouse = "shared";
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            if GetForegroundWindow() != h {
                let _ = SetForegroundWindow(h);
                thread::sleep(Duration::from_millis(250))
            }
        }
        let guard = || -> Result<()> {
            check(&rt.stop)?;
            ensure!(
                unsafe { GetForegroundWindow() } == t.valid()?,
                "Фокус изменился"
            );
            Ok(())
        };
        guard()?;
        if let Some(aim) = aim {
            ensure!(self.aim(h, a)? == aim, "Элемент изменился");
            let (Aim::One(p) | Aim::Two(p, _)) = aim;
            let clear = || {
                ensure!(
                    unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) } == h,
                    "Место клика перекрыто"
                );
                Ok(())
            };
            clear()?;
            rt.touch();
            move_shared(p)?;
            let end = match aim {
                Aim::One(p) => p,
                Aim::Two(_, to) => to,
            };
            let selection = hand::SelectionProbe::pointer(h, p, end, op);
            let check_menu = op == "right" && hand::popup(h) == Some(false);
            guard()?;
            clear()?;
            ensure!(cursor() == Some((p.x, p.y)), "Pointer moved");
            let left = [mouse(MOUSEEVENTF_LEFTDOWN, 0), mouse(MOUSEEVENTF_LEFTUP, 0)];
            match (op, aim) {
                ("point", _) => input(&left)?,
                ("double", _) => {
                    input(&left)?;
                    guard()?;
                    clear()?;
                    ensure!(cursor() == Some((p.x, p.y)), "Pointer moved");
                    input(&left)?
                }
                ("right", _) => input(&[
                    mouse(MOUSEEVENTF_RIGHTDOWN, 0),
                    mouse(MOUSEEVENTF_RIGHTUP, 0),
                ])?,
                ("scroll", _) => {
                    let n = a["dy"].as_i64().unwrap_or(5).clamp(-30, 30) as i32;
                    let probe = hand::ScrollProbe::begin(h, p, n);
                    guard()?;
                    input(&[mouse(MOUSEEVENTF_WHEEL, -120 * n)])?;
                    if let Some(probe) = probe {
                        thread::sleep(Duration::from_millis(80));
                        guard()?;
                        self.effect_verified = probe.confirmed();
                    }
                }
                (_, Aim::Two(from, to)) => {
                    input(&left[..1])?;
                    let mut result = Ok(());
                    for q in hand::path(from, to) {
                        result = guard();
                        if result.is_err() {
                            break;
                        }
                        rt.touch();
                        if unsafe { GetAncestor(WindowFromPoint(q), GA_ROOT) } != h {
                            result = Err(anyhow::anyhow!("Место клика перекрыто"));
                            break;
                        }
                        if let Err(e) = move_shared(q) {
                            result = Err(e);
                            break;
                        }
                        thread::sleep(Duration::from_millis(16))
                    }
                    // Never leave the button pressed.
                    input(&left[1..])?;
                    result?
                }
                _ => (),
            }
            if check_menu {
                thread::sleep(Duration::from_millis(120));
                guard()?;
                self.effect_verified = hand::popup(h) == Some(true);
            }
            if let Some(probe) = selection {
                thread::sleep(Duration::from_millis(80));
                guard()?;
                self.effect_verified = probe.confirmed(hand::child(h, p));
            }
        } else if matches!(op, "key" | "type") {
            self.barred(a)?;
            let focused = self.ui.get_focused_element()?;
            ensure!(!focused.is_password()?, "Поле пароля");
            guard()?;
            rt.touch();
            if op == "key" {
                let field = hand::focus(h, None);
                let probe = hand::SelectionProbe::keys(field, &keys);
                guard()?;
                ensure!(field == hand::focus(h, None), "Поле ввода изменилось");
                input(&press(&keys))?;
                if let Some(probe) = probe {
                    thread::sleep(Duration::from_millis(80));
                    guard()?;
                    self.effect_verified = probe.confirmed(hand::focus(h, None));
                }
            } else {
                let field = hand::focus(h, None);
                let probe = EditProbe::new(&self.ui, field, text);
                for c in text.encode_utf16() {
                    guard()?;
                    ensure!(field == hand::focus(h, None), "Поле ввода изменилось");
                    input(&[key(c, true, false), key(c, true, true)])?
                }
                if let Some(probe) = probe {
                    thread::sleep(Duration::from_millis(80));
                    guard()?;
                    self.effect_verified = probe.matches(hand::focus(h, None));
                }
            }
        }
        Ok(())
    }
    /// Attaches the current picture if the model has not seen it yet.
    fn see(&mut self, rt: &Runtime, since: Instant, state: &mut V) {
        let force = std::mem::take(&mut self.force);
        let Some(t) = &self.current else { return };
        let h = t.h;
        if t.valid().is_err()
            || !self.images
            || !(force || self.live && !rt.blind())
            || unsafe { IsIconic(hwnd(h)).as_bool() }
        {
            return;
        }
        let mut look = || -> Result<()> {
            if self.eyes.is_none() {
                self.eyes = Some(watch::Eyes::new(rt.lock().metrics.clone())?)
            }
            let eyes = self.eyes.as_mut().unwrap();
            eyes.look(h)?;
            eyes.calm(&rt.stop, since, Duration::from_millis(1200))?;
            let now = eyes.sign();
            let r = rect(hwnd(h))?;
            let same = !force
                && self
                    .shot
                    .as_ref()
                    .is_some_and(|x| x.rect == r && x.window == h)
                && now
                    .as_ref()
                    .zip(self.sent.as_ref())
                    .is_some_and(|(a, b)| watch::diff(a, b) < 0.004);
            if same {
                state["image"] = json!("не изменилась");
                return Ok(());
            }
            let f = eyes.frame(&rt.stop)?;
            ensure!(rect(hwnd(h))? == r, "Окно переместилось");
            self.sent = eyes.sign();
            self.image = Some(f.png);
            self.shot = Some(Shot {
                window: h,
                rect: r,
                w: f.w,
                h: f.h,
            });
            Ok(())
        };
        if look().is_err() {
            // Elements still work without a picture. The helper starts again later.
            self.eyes = None;
            self.shot = None
        }
    }
    /// Runs prepared steps back to back and looks at the window once at the end.
    pub fn step(&mut self, rt: &Core, acts: &[V]) -> Result<V> {
        let mut run = self.begin(acts.len() > 1)?;
        for a in acts {
            if !self.advance(rt, &mut run, a)? {
                break;
            }
        }
        self.finish(rt, run)
    }
    /// Starts a series. Its steps may arrive one by one.
    pub fn begin(&self, many: bool) -> Result<Run> {
        Ok(Run {
            known: if many {
                windows()?.iter().map(|t| t.h).collect()
            } else {
                HashSet::new()
            },
            before: self.eyes.as_ref().and_then(|e| e.sign()),
            since: Instant::now(),
            fault: None,
            halted: false,
            quiet: false,
            confirmed: false,
            done: 0,
        })
    }
    /// Carries out one step. Returns false if the series must not go on.
    pub fn advance(&mut self, rt: &Core, run: &mut Run, a: &V) -> Result<bool> {
        check(&rt.stop)?;
        let begin = Instant::now();
        rt.idle()?;
        // After a long pause the window may already be different.
        if rt.overruled() || begin.elapsed() > Duration::from_secs(15) {
            run.halted = true;
            return Ok(false);
        }
        let op = s(a, "action");
        // A new dialog changes the meaning of the prepared steps.
        if run.done > 0 {
            let pid = self.current.as_ref().map(|t| t.pid);
            if let Some(t) = windows()?
                .into_iter()
                .find(|t| Some(t.pid) == pid && !run.known.contains(&t.h))
            {
                run.fault = Some(format!("Появилось окно «{}»", t.name));
                return Ok(false);
            }
        }
        let direct = pointing(op) || matches!(op, "type" | "key" | "focus");
        // The user has moved the mouse between two direct steps and takes over.
        if run.done > 0
            && (!self.bg || self.shared_input())
            && direct
            && moved(self.cursor, cursor())
        {
            bail!("Ты взял управление мышью. Остановился.")
        }
        // A page opened to point something out is never clicked or typed into.
        if let Err(e) = self.views.check(self.current.as_ref().map(|t| t.h), op) {
            run.fault = Some(e.to_string());
            return Ok(false);
        }
        // The final look waits for a picture taken after the last step.
        run.since = Instant::now();
        self.effect_verified = false;
        match self.act(rt, a) {
            Ok(()) => {
                run.confirmed = match op {
                    "show" => rt.drawn(),
                    "pointer" => rt.presented(),
                    "click" | "drag" | "launch" | "scroll" | "type" | "point" | "double"
                    | "key" | "right" => self.effect_verified,
                    "select" => self.current.as_ref().is_some_and(|t| t.valid().is_ok()),
                    "focus" => {
                        self.current.as_ref().and_then(|t| t.valid().ok())
                            == Some(unsafe { GetForegroundWindow() })
                    }
                    "hover" if self.shared_input() || !self.bg => self
                        .current
                        .as_ref()
                        .and_then(|t| t.valid().ok())
                        .and_then(|h| self.aim(h, a).ok())
                        .is_some_and(|aim| matches!(aim,Aim::One(p) if cursor()==Some((p.x,p.y)))),
                    _ => false,
                };
                run.done += 1;
                run.quiet |= self.bg
                    && !self.shared_input()
                    && (pointing(op) && op != "hover" || matches!(op, "type" | "key"));
                self.cursor = cursor();
                Ok(true)
            }
            // A stale element is reported to the model. A refusal, a stop and
            // lost focus still end the task.
            Err(e)
                if (self.bg || !direct || e.to_string() == "Нужен новый снимок")
                    && !e.is::<Denied>()
                    && !rt.stop.load(SeqCst) =>
            {
                if e.to_string() == "Нужен новый снимок" {
                    self.force = true
                }
                run.fault = Some(format!("{e:#}"));
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }
    /// Looks at the window after the last step and tells what came of the series.
    pub fn finish(&mut self, rt: &Runtime, run: Run) -> Result<V> {
        let Run {
            before,
            since,
            mut fault,
            halted,
            quiet,
            done,
            ..
        } = run;
        let mut state = match self.observe(rt) {
            // The window closed or stopped answering. The others are still available.
            Err(e) if !self.single && !rt.stop.load(SeqCst) => {
                self.current = None;
                fault.get_or_insert(format!("{e:#}"));
                self.observe(rt)?
            }
            r => r?,
        };
        self.see(rt, since, &mut state);
        if let Some(shot) = self
            .shot
            .as_ref()
            .filter(|x| self.current.as_ref().is_some_and(|t| t.h == x.window))
        {
            state["image_size"] = json!([shot.w, shot.h])
        }
        if quiet && fault.is_none() && !halted {
            if let (Some(a), Some(b)) = (before, self.eyes.as_ref().and_then(|e| e.sign())) {
                if watch::diff(&a, &b) < 0.001 {
                    state["note"] = json!("Экран не изменился. Программа могла не принять фоновый ввод, попробуй click или fill по id, другой элемент или спроси пользователя")
                }
            }
        }
        if let Some(v) = self.said.take() {
            state["note"] = json!(v)
        }
        if run.confirmed && !halted && fault.is_none() {
            state["targetVerified"] = json!(true);
        }
        state["completed_steps"] = json!(done);
        if halted {
            state["note"] = json!(format!(
                "Пользователь прервал серию. Выполнено шагов: {done}"
            ))
        }
        if let Some(e) = fault {
            state["error"] = json!(format!("{e}. Выполнено шагов: {done}, остальные отброшены"))
        }
        Ok(state)
    }
    fn show(&self, rt: &Core, a: &V) -> Result<()> {
        let h = self
            .current
            .as_ref()
            .context("Сначала выбери окно")?
            .valid()?;
        ensure!(!unsafe { IsIconic(h).as_bool() }, "Окно свёрнуто");
        let shapes = draw::shapes(
            a,
            &draw::View {
                item: &|v| area(&self.items.get(&choose(v)?).context("Устаревший ID")?.e),
                shot: &|| {
                    let shot = self
                        .shot
                        .as_ref()
                        .filter(|x| x.window == h.0 as isize)
                        .context("Нужен новый снимок")?;
                    ensure!(rect(h)? == shot.rect, "Окно переместилось");
                    // The page may have moved while the model was thinking.
                    let now = self.eyes.as_ref().and_then(|e| e.sign());
                    if let (Some(old), Some(now)) = (&self.sent, now) {
                        ensure!(watch::diff(old, &now) < 0.6, "Нужен новый снимок")
                    }
                    Ok(draw::Shot {
                        rect: shot.rect,
                        w: shot.w,
                        h: shot.h,
                    })
                },
            },
        )?;
        rt.draw(h, &shapes, browser(h), None)
    }
    fn act(&mut self, rt: &Core, a: &V) -> Result<()> {
        let op = s(a, "action");
        let text = s(a, "text");
        match op {
            "inspect" => (),
            "show" => self.show(rt, a)?,
            "pointer" => {
                self.said = Some(format!(
                    "Курсор Talking виден на мониторе {}",
                    rt.present(a)?
                ))
            }
            "select" => {
                let t = self
                    .targets
                    .get(choose(a)?)
                    .context("Устаревший номер окна")?
                    .clone();
                t.valid()?;
                let view = a["view"] == true && !self.single && browser(hwnd(t.h));
                if view {
                    self.views.add(t.h)
                }
                // In its own window Chrome takes the focus. Sites have a quiet way.
                if !view
                    && self.bg
                    && !self.single
                    && browser(hwnd(t.h))
                    && *self
                        .linked
                        .get_or_insert_with(|| chrome(json!({"action":"ping"})).is_ok())
                {
                    bail!("Окно Chrome в фоне не трогай. Для сайтов верни {{\"action\":\"switch\",\"text\":\"chrome\"}}. Чтобы только показать что-то на открытой странице, добавь в select \"view\":true")
                }
                if self.access.insert((t.h, t.pid)) {
                    rt.approve(&if view {
                        format!("Посмотреть окно без управления?\n{}", t.name)
                    } else {
                        format!("Открыть доступ до конца задачи?\n{}", t.name)
                    })?
                }
                t.valid()?;
                // A minimized window has no picture. It appears without taking the focus.
                if self.bg && self.live && unsafe { IsIconic(hwnd(t.h)).as_bool() } {
                    let _ = unsafe { ShowWindowAsync(hwnd(t.h), SW_SHOWNOACTIVATE) };
                    settle(&rt.stop)?
                }
                self.current = Some(t)
            }
            "search" => {
                if self.catalog.is_empty() {
                    self.catalog = programs(&rt.stop)?
                }
                let term = norm(text).replace(' ', "");
                let query = alias(term.trim_end_matches(".exe"));
                ensure!(!query.is_empty(), "Пустой поиск");
                self.apps = self
                    .catalog
                    .iter()
                    .filter(|(n, _)| norm(n).replace(' ', "").contains(query))
                    .cloned()
                    .collect();
                self.apps
                    .sort_by_key(|(n, _)| (!n.contains("панель задач"), n.len()));
                self.apps.truncate(24)
            }
            "launch" => {
                let (name, path) = self
                    .apps
                    .get(choose(a)?)
                    .context("Устаревший номер программы")?;
                let fresh = start(rt, name, path, self.bg)?;
                let exe = std::path::Path::new(path);
                if exe
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                {
                    if let Some(stem) = exe.file_stem().and_then(|v| v.to_str()) {
                        self.effect_verified = fresh.iter().any(|t| {
                            t.valid().is_ok()
                                && process_name(t.pid).is_ok_and(|n| n.eq_ignore_ascii_case(stem))
                        });
                    }
                }
                self.apps.clear();
                self.current = None
            }
            _ => {
                let t = self.current.clone().context("Сначала выбери окно")?;
                let h = t.valid()?;
                self.barred(a)?;
                match op {
                    "click" | "fill" => {
                        let item = self.items.get(&choose(a)?).context("Устаревший ID")?;
                        rt.approve_step(a, &format!("{} · {op}\n{}\n{text}", title(h), item.name))?;
                        if let Ok(r) = area(&item.e) {
                            rt.pointer(h, middle(&r), op);
                            self.last = Some(middle(&r))
                        }
                        let toggle = || {
                            item.e
                                .get_pattern::<UITogglePattern>()
                                .and_then(|v| v.get_toggle_state())
                                .ok()
                        };
                        let expanded = || {
                            item.e
                                .get_pattern::<UIExpandCollapsePattern>()
                                .and_then(|v| v.get_state())
                                .ok()
                        };
                        let prior_toggle = if op == "click" && item.click == "toggle" {
                            toggle()
                        } else {
                            None
                        };
                        let prior_expand = if op == "click" && item.click == "expand" {
                            expanded()
                        } else {
                            None
                        };
                        item.act(&self.ui, t.valid()?, self.bg, op, text)?;
                        if op == "click" {
                            self.effect_verified = match item.click {
                                "select" => {
                                    item.e
                                        .get_pattern::<UISelectionItemPattern>()
                                        .and_then(|v| v.is_selected())
                                        == Ok(true)
                                }
                                "toggle" => prior_toggle.zip(toggle()).is_some_and(|(a, b)| a != b),
                                "expand" => {
                                    prior_expand.zip(expanded()).is_some_and(|(a, b)| a != b)
                                }
                                _ => false,
                            };
                        }
                    }
                    "screenshot" => {
                        ensure!(self.images, "Снимки запрещены");
                        ensure!(!unsafe { IsIconic(h).as_bool() }, "Окно свёрнуто");
                        self.force = true;
                        return Ok(());
                    }
                    "focus" => {
                        ensure!(
                            !self.bg && self.borrow(rt)?,
                            "В фоне окно не выводится на передний план"
                        );
                        self.direct(rt, &t, a)?
                    }
                    "key" | "type" => {
                        ensure!(
                            op != "type"
                                || text.chars().count() <= 1000
                                    && !text.chars().any(char::is_control),
                            "Ввод одной строки до 1000 символов"
                        );
                        if !self.shared_input() && (self.bg || !self.borrow(rt)?) {
                            self.virtual_step(rt, &t, a)?
                        } else {
                            self.direct(rt, &t, a)?
                        }
                    }
                    op if pointing(op) => {
                        if !self.shared_input() && (self.bg || !self.borrow(rt)?) {
                            self.virtual_step(rt, &t, a)?
                        } else {
                            self.direct(rt, &t, a)?
                        }
                    }
                    _ => bail!("Недоступное действие Windows"),
                }
                settle(&rt.stop)?
            }
        }
        Ok(())
    }
    fn observe(&mut self, rt: &Runtime) -> Result<V> {
        check(&rt.stop)?;
        self.items.clear();
        self.secrets.clear();
        let mut rows = vec![];
        let mut state = json!({"title":"Мой компьютер"});
        if let Some(t) = &self.current {
            let h = t.valid()?;
            state["title"] = json!(title(h));
            let root = self.ui.element_from_handle(t.h.into())?;
            for e in root
                .find_all(
                    TreeScope::Descendants,
                    &self.ui.get_control_view_condition()?,
                )?
                .into_iter()
                .take(450)
            {
                check(&rt.stop)?;
                let Ok(c) = Control::inspect(e.clone()) else {
                    if e.is_password() == Ok(true) {
                        self.secrets.extend(area(&e))
                    }
                    continue;
                };
                let mut ops = vec![];
                if c.fill {
                    ops.push("fill")
                }
                if !c.click.is_empty() {
                    ops.push("click")
                }
                self.seq += 1;
                rows.push(json!([
                    self.seq,
                    c.e.get_localized_control_type().unwrap_or_default(),
                    c.name,
                    ops
                ]));
                self.items.insert(self.seq, c);
                if self.items.len() >= 110 {
                    break;
                }
            }
        }
        state["controls"] = json!(rows);
        if self
            .current
            .as_ref()
            .is_some_and(|t| self.views.check(Some(t.h), "click").is_err())
        {
            state["view"] = json!("только просмотр: inspect, screenshot, show")
        } else if self.current.as_ref().is_some_and(|t| {
            let exe = self.place().unwrap_or_default();
            shell::terminal(&class(hwnd(t.h)), &exe)
        }) {
            state["view"] = json!(shell::REFUSAL)
        }
        if !self.single {
            self.targets = windows()?;
            state["windows"] = json!(self
                .targets
                .iter()
                .enumerate()
                .map(|(i, t)| json!([i, t.name, t.monitor]))
                .collect::<Vec<_>>());
            state["selected"] = json!(self
                .targets
                .iter()
                .position(|t| self.current.as_ref().is_some_and(|x| t.h == x.h)));
            state["monitors"] = screens::describe(&screens::list());
            state["apps"] = json!(self
                .apps
                .iter()
                .enumerate()
                .map(|(i, (n, _))| json!([i, n]))
                .collect::<Vec<_>>());
        }
        Ok(state)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "moves the shared mouse in a disposable foreground Word document"]
    fn word_shared_click() -> Result<()> {
        // Unlike the Tauri app, the test runner has no DPI manifest.
        unsafe {
            let _ = SetProcessDPIAware();
        }
        let n = |key: &str| -> Result<i32> { Ok(std::env::var(key)?.parse()?) };
        let h = HWND(n("TALKING_WORD_HWND")? as isize as _);
        let p = POINT {
            x: n("TALKING_WORD_X")?,
            y: n("TALKING_WORD_Y")?,
        };
        let check = || -> Result<()> {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            ensure!(
                pid == n("TALKING_WORD_PID")? as u32
                    && class(h) == "OpusApp"
                    && title(h).contains("TalkingWordProbe"),
                "Unexpected Word document"
            );
            Ok(())
        };
        check()?;
        keeper::restore(h);
        thread::sleep(Duration::from_millis(250));
        let check_front = || -> Result<()> {
            check()?;
            ensure!(
                unsafe {
                    GetForegroundWindow() == h && GetAncestor(WindowFromPoint(p), GA_ROOT) == h
                },
                "Disposable Word document is not in front"
            );
            Ok(())
        };
        check_front()?;
        let (x, y) = cursor().context("No cursor")?;
        move_shared(p)?;
        let result = check_front().and_then(|_| {
            ensure!(cursor() == Some((p.x, p.y)), "Pointer moved");
            input(&[mouse(MOUSEEVENTF_LEFTDOWN, 0), mouse(MOUSEEVENTF_LEFTUP, 0)])
        });
        thread::sleep(Duration::from_millis(250));
        if cursor() == Some((p.x, p.y)) {
            move_shared(POINT { x, y })?;
        }
        result
    }

    #[test]
    fn typed_text_requires_an_exact_utf16_replacement() {
        assert_eq!(inserted("A🙂BC", (3, 4), "Я").as_deref(), Some("A🙂ЯC"));
        assert!(inserted("A🙂BC", (2, 3), "x").is_none());
        assert!(inserted("Test", (0, 4), "Test").is_none());
        assert!(inserted("Test", (4, 6), "wrong").is_none());
    }
    #[test]
    fn absolute_packets_address_negative_monitors_and_edges() -> Result<()> {
        for (origin, span) in [(-1920, 3840), (0, 1920), (-1280, 5376), (0, 65536)] {
            for px in origin..origin + span {
                let axis = absolute_axis(px, origin, span)?;
                assert_eq!(
                    i64::from(axis) * i64::from(span) / 65536,
                    i64::from(px - origin)
                );
            }
            assert!(absolute_axis(origin - 1, origin, span).is_err());
            assert!(absolute_axis(origin + span, origin, span).is_err());
        }
        Ok(())
    }
    #[test]
    fn foreground_exceptions_are_exact() {
        assert!(shared_app("winword.exe, EDITOR.EXE", "editor"));
        assert!(!shared_app("winword.exe", "word"));
        assert!(!shared_app("*", "editor"));
    }
    #[test]
    fn protected_apps() {
        for name in [
            "KeePassXC",
            "Bitwarden",
            "1Password",
            "CredentialUIBroker",
            "Proton Pass",
        ] {
            assert!(super::sensitive(name))
        }
        assert!(!super::sensitive("notepad"));
    }
    use super::*;
    #[test]
    fn screenshot_belongs_to_one_window_and_position() {
        let bounds = RECT {
            left: -900,
            top: 40,
            right: -100,
            bottom: 540,
        };
        let shot = Shot {
            window: 17,
            rect: bounds,
            w: 800,
            h: 500,
        };
        assert!(shot.matches(hwnd(17), bounds));
        assert!(!shot.matches(hwnd(18), bounds));
        assert!(!shot.matches(hwnd(17), RECT { top: 41, ..bounds }));
    }
    #[test]
    fn combinations() {
        assert_eq!(codes("Ctrl+Shift+S").unwrap(), [17, 16, 83]);
        assert_eq!(codes("f12").unwrap(), [123]);
        assert_eq!(codes("pagedown").unwrap(), [34]);
        for bad in [
            "alt+f4",
            "alt+tab",
            "ctrl+esc",
            "win+r",
            "ctrl+ctrl+a",
            "f13",
            "",
        ] {
            assert!(codes(bad).is_err(), "{bad}")
        }
    }
    #[test]
    fn links() {
        assert!(link("https://example.com/a?b=c#d") && link("https://пример.рф/"));
        for bad in [
            "http://example.com",
            "https://",
            "file:///c:/windows/system32/calc.exe",
            "calc.exe",
            "https:///x",
            "https://a.com\" --flag",
            "https://a.com b",
            "javascript:alert(1)",
        ] {
            assert!(!link(bad), "{bad}")
        }
    }
    #[test]
    fn viewing_only() {
        let mut views = Views::default();
        views.add(5);
        for op in [
            "click", "fill", "type", "key", "focus", "point", "double", "right", "drag", "hover",
            "scroll",
        ] {
            assert!(views.check(Some(5), op).is_err(), "{op}");
            assert!(views.check(Some(6), op).is_ok(), "{op}");
        }
        // Selecting the window again as an ordinary one does not lift the ban.
        for op in ["inspect", "screenshot", "show", "select"] {
            assert!(views.check(Some(5), op).is_ok(), "{op}");
        }
        assert!(views.check(Some(5), "click").is_err());
    }
    #[test]
    fn simple_commands() {
        assert_eq!(simple("Открой Калькулятор.").unwrap(), "калькулятор");
        assert_eq!(simple("запусти программу notepad").unwrap(), "блокнот");
        assert_eq!(simple("Open the Notepad app.").unwrap(), "блокнот");
        for task in [
            "Открой Discord",
            "Открой калькулятор, посчитай 2+2",
            "Открой example.com и прочитай заголовок страницы",
            "Закрой калькулятор",
        ] {
            assert_eq!(simple(task), None, "{task}")
        }
        let apps = [
            ("Paint 3D".into(), "a".into()),
            ("Paint · панель задач".into(), "b".into()),
            ("Проводник / Explorer".into(), "c".into()),
        ];
        assert_eq!(exact(&apps, "paint").unwrap().1, "b");
        assert_eq!(exact(&apps, "проводник").unwrap().1, "c");
        assert!(exact(&apps, "example.com").is_none());
    }
}
#[path = "chrome.rs"]
mod chrome_bridge;
pub use chrome_bridge::*;
