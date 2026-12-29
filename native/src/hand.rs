//! A separate mouse and keyboard. Messages go straight to the window, so the
//! user's own pointer and focus stay where they are.
use super::*;
use windows::Win32::{
    Foundation::*, Graphics::Gdi::*, UI::Input::KeyboardAndMouse::*, UI::WindowsAndMessaging::*,
};
fn post(h: HWND, msg: u32, w: usize, l: isize) -> Result<()> {
    unsafe { PostMessageW(Some(h), msg, WPARAM(w), LPARAM(l)) }
        .context("Окно не принимает фоновый ввод. Возможно, оно запущено от администратора")
}
pub fn pack(x: i32, y: i32) -> isize {
    ((y as u16 as u32) << 16 | x as u16 as u32) as isize
}
fn client(h: HWND, p: POINT) -> POINT {
    let mut p = p;
    unsafe {
        let _ = ScreenToClient(h, &mut p);
    }
    p
}
/// The deepest child window under a point of the screen.
fn child(h: HWND, p: POINT) -> HWND {
    let mut h = h;
    for _ in 0..32 {
        let next = unsafe {
            ChildWindowFromPointEx(h, client(h, p), CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT)
        };
        if next.is_invalid() || next == h {
            break;
        }
        h = next
    }
    h
}
const LEFT: usize = 1;
pub fn hover(root: HWND, p: POINT) -> Result<HWND> {
    let h = child(root, p);
    let c = client(h, p);
    post(h, WM_MOUSEMOVE, 0, pack(c.x, c.y))?;
    Ok(h)
}
pub fn click(root: HWND, p: POINT, op: &str) -> Result<HWND> {
    let h = hover(root, p)?;
    let c = client(h, p);
    let at = pack(c.x, c.y);
    match op {
        "right" => {
            post(h, WM_RBUTTONDOWN, 2, at)?;
            post(h, WM_RBUTTONUP, 0, at)?
        }
        _ => {
            post(h, WM_LBUTTONDOWN, LEFT, at)?;
            post(h, WM_LBUTTONUP, 0, at)?;
            if op == "double" {
                post(h, WM_LBUTTONDBLCLK, LEFT, at)?;
                post(h, WM_LBUTTONUP, 0, at)?
            }
        }
    }
    Ok(h)
}
/// Positive amounts scroll down.
pub fn scroll(root: HWND, p: POINT, amount: i32) -> Result<()> {
    let h = hover(root, p)?;
    for _ in 0..amount.unsigned_abs().min(30) {
        let delta = (-120 * amount.signum()) as i16 as u16 as usize;
        post(h, WM_MOUSEWHEEL, delta << 16, pack(p.x, p.y))?;
        thread::sleep(Duration::from_millis(12))
    }
    Ok(())
}
pub fn path(a: POINT, b: POINT) -> Vec<POINT> {
    (1..=16)
        .map(|i| POINT {
            x: a.x + (b.x - a.x) * i / 16,
            y: a.y + (b.y - a.y) * i / 16,
        })
        .collect()
}
pub fn drag(root: HWND, a: POINT, b: POINT, stop: &AtomicBool) -> Result<()> {
    let h = hover(root, a)?;
    let c = client(h, a);
    post(h, WM_LBUTTONDOWN, LEFT, pack(c.x, c.y))?;
    let mut last = c;
    for p in path(a, b) {
        if stop.load(SeqCst) {
            break;
        }
        last = client(h, p);
        post(h, WM_MOUSEMOVE, LEFT, pack(last.x, last.y))?;
        thread::sleep(Duration::from_millis(16))
    }
    // The button is released even after a stop.
    post(h, WM_LBUTTONUP, 0, pack(last.x, last.y))?;
    check(stop)
}
/// The field that has the focus inside the window, or the last clicked one.
fn focus(root: HWND, last: Option<HWND>) -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let thread = GetWindowThreadProcessId(root, None);
        if GetGUIThreadInfo(thread, &mut info).is_ok()
            && !info.hwndFocus.is_invalid()
            && (info.hwndFocus == root || IsChild(root, info.hwndFocus).as_bool())
        {
            return info.hwndFocus;
        }
        last.filter(|h| *h == root || IsChild(root, *h).as_bool())
            .unwrap_or(root)
    }
}
fn guard(h: HWND) -> Result<()> {
    // ES_PASSWORD
    ensure!(
        unsafe { GetWindowLongW(h, GWL_STYLE) } & 0x20 == 0
            || !pc::class(h).to_lowercase().contains("edit"),
        "Поле пароля"
    );
    Ok(())
}
pub fn text(root: HWND, last: Option<HWND>, text: &str, stop: &AtomicBool) -> Result<()> {
    let h = focus(root, last);
    guard(h)?;
    for c in text.encode_utf16() {
        check(stop)?;
        post(h, WM_CHAR, c as usize, 1)?
    }
    Ok(())
}
pub fn key(root: HWND, last: Option<HWND>, codes: &[u16]) -> Result<()> {
    let [code] = codes else {
        bail!("Сочетания клавиш в фоне недоступны. Используй меню, кнопку или одиночную клавишу")
    };
    let h = focus(root, last);
    guard(h)?;
    let scan = unsafe { MapVirtualKeyW(*code as u32, MAPVK_VK_TO_VSC) } as isize;
    let extended = matches!(code, 33..=40 | 45 | 46) as isize;
    let l = 1 | scan << 16 | extended << 24;
    post(h, WM_KEYDOWN, *code as usize, l)?;
    // Windows sends the character for these keys only after translation, which
    // the window's own message loop does.
    post(h, WM_KEYUP, *code as usize, l | 0xC000_0000)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates() {
        assert_eq!(pack(1, 2), 0x0002_0001);
        // A second monitor on the left has negative coordinates.
        assert_eq!(pack(-1, -2) as u32, 0xFFFE_FFFF);
        let steps = path(POINT { x: 0, y: 0 }, POINT { x: 160, y: -32 });
        assert_eq!((steps[0].x, steps[15].x, steps[15].y), (10, 160, -32));
    }
    use windows::{core::w, Win32::System::LibraryLoader::GetModuleHandleW};
    static LOG: Mutex<Vec<(u32, usize, i16, i16)>> = Mutex::new(vec![]);
    unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&msg) || msg == WM_KEYDOWN {
            let mut p = (l.0 as i16, (l.0 >> 16) as i16);
            if msg == WM_KEYDOWN {
                p = (0, 0)
            }
            LOG.lock().unwrap().push((msg, w.0, p.0, p.1))
        }
        DefWindowProcW(h, msg, w, l)
    }
    fn pump() {
        let begin = Instant::now();
        let mut m = MSG::default();
        while begin.elapsed() < Duration::from_millis(250) {
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            thread::sleep(Duration::from_millis(5))
        }
    }
    #[test]
    #[ignore = "opens a test window"]
    fn window() -> Result<()> {
        unsafe {
            let module = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(proc),
                hInstance: module,
                lpszClassName: w!("TalkingHand"),
                hbrBackground: HBRUSH(6 as _),
                ..Default::default()
            };
            RegisterClassW(&class);
            let root = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("TalkingHand"),
                w!("Talking hand test"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                500,
                400,
                None,
                None,
                Some(module),
                None,
            )?;
            let field = |y: i32, style: u32| {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    w!(""),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                    10,
                    y,
                    300,
                    30,
                    Some(root),
                    None,
                    Some(module),
                    None,
                )
            };
            let edit = field(10, 0)?;
            let secret = field(60, 0x20)?;
            pump();
            let at = |x: i32, y: i32| {
                let mut p = POINT { x, y };
                let _ = ClientToScreen(root, &mut p);
                p
            };
            let mut before = POINT::default();
            GetCursorPos(&mut before)?;
            let stop = AtomicBool::new(false);
            // Text goes to the child field that was clicked.
            let h = click(root, at(50, 20), "point")?;
            assert_eq!(h, edit);
            pump();
            text(root, Some(h), "Привет, мир", &stop)?;
            key(root, Some(h), &[8])?;
            pump();
            let mut b = [0; 64];
            let n = GetWindowTextW(edit, &mut b);
            assert_eq!(String::from_utf16_lossy(&b[..n as usize]), "Привет, ми");
            // The password field is refused.
            let h = click(root, at(50, 70), "point")?;
            assert_eq!(h, secret);
            pump();
            assert!(text(root, Some(h), "x", &stop).is_err());
            // Every pointer step reaches the empty part of the window.
            LOG.lock().unwrap().clear();
            click(root, at(200, 200), "double")?;
            click(root, at(200, 200), "right")?;
            scroll(root, at(200, 200), 2)?;
            drag(root, at(100, 150), at(260, 250), &stop)?;
            pump();
            let log = LOG.lock().unwrap().clone();
            let count = |m: u32| log.iter().filter(|x| x.0 == m).count();
            assert_eq!(count(WM_LBUTTONDBLCLK), 1);
            assert_eq!(count(WM_RBUTTONUP), 1);
            assert_eq!(
                log.iter()
                    .filter(|x| x.0 == WM_MOUSEWHEEL && (x.1 >> 16) as i16 == -120)
                    .count(),
                2
            );
            let last = log.last().unwrap();
            assert_eq!((last.0, last.2, last.3), (WM_LBUTTONUP, 260, 250));
            // The user's own pointer has not moved.
            let mut after = POINT::default();
            GetCursorPos(&mut after)?;
            assert_eq!((before.x, before.y), (after.x, after.y));
            // The window can be photographed.
            let img = pc::grab(root.0 as isize)?.into_rgb8();
            assert_eq!(img.width(), 500);
            let white = img.pixels().filter(|p| p.0 == [255; 3]).count();
            assert!(white > 50000, "{white}");
            DestroyWindow(root)?;
        }
        Ok(())
    }
    #[test]
    #[ignore = "opens a test window"]
    fn focus_returns() -> Result<()> {
        // A second process brings its window forward two times.
        const SCRIPT: &str = "--exact hand::tests::thief --ignored";
        unsafe {
            let module = GetModuleHandleW(None)?.into();
            let home = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!("home"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                50,
                50,
                300,
                200,
                None,
                None,
                Some(module),
                None,
            )?;
            // The test runner can start in a background console.
            pump();
            keeper::restore(home);
            assert_eq!(
                GetForegroundWindow(),
                home,
                "test window could not take initial focus"
            );
            let told = Arc::new(AtomicBool::new(false));
            let flag = told.clone();
            let keep = keeper::Keeper::new(move || flag.store(true, SeqCst));
            let mut thief = std::process::Command::new(std::env::current_exe()?)
                .args(SCRIPT.split(' '))
                .spawn()?;
            let begin = Instant::now();
            let mut returned_while_open = false;
            while thief.try_wait()?.is_none() && begin.elapsed().as_secs() < 15 {
                returned_while_open |= told.load(SeqCst) && GetForegroundWindow() == home;
                pump()
            }
            assert!(
                thief.try_wait()?.is_some_and(|s| s.success()),
                "helper did not finish normally"
            );
            assert!(
                returned_while_open,
                "focus did not return while the other window was open"
            );
            assert_eq!(GetForegroundWindow(), home);
            drop(keep);
            DestroyWindow(home)?;
        }
        Ok(())
    }
    #[test]
    #[ignore = "helper of focus_returns"]
    fn thief() -> Result<()> {
        unsafe {
            let module = GetModuleHandleW(None)?.into();
            let h = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!("thief"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                200,
                200,
                300,
                200,
                None,
                None,
                Some(module),
                None,
            )?;
            for _ in 0..2 {
                pump();
                keeper::restore(h);
                pump()
            }
            // Keeps running a little so the window does not simply disappear.
            for _ in 0..4 {
                pump()
            }
        }
        Ok(())
    }
}
