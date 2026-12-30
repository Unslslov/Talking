//! A separate mouse and keyboard. Messages go straight to the window, so the
//! user's own pointer and focus stay where they are.
use super::*;
use windows::Win32::UI::Controls::{EM_CHARFROMPOS, EM_GETPASSWORDCHAR, EM_GETSEL, EM_SETSEL};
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
pub(crate) fn child(h: HWND, p: POINT) -> HWND {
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
// Sample only the target's own vertical scrollbar. A wheel message alone is
// insufficient: the control can be at the boundary or ignore the message.
pub struct ScrollProbe {
    root: HWND,
    point: POINT,
    target: HWND,
    position: i32,
    direction: i32,
}
fn vertical_position(target: HWND) -> Option<i32> {
    let mut info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_POS | SIF_RANGE,
        ..Default::default()
    };
    unsafe { GetScrollInfo(target, SB_VERT, &mut info) }.ok()?;
    (info.nMax > info.nMin).then_some(info.nPos)
}
impl ScrollProbe {
    pub fn begin(root: HWND, point: POINT, amount: i32) -> Option<Self> {
        let target = child(root, point);
        Some(Self {
            root,
            point,
            target,
            position: vertical_position(target)?,
            direction: amount.signum(),
        })
    }
    pub fn confirmed(&self) -> bool {
        child(self.root, self.point) == self.target
            && vertical_position(self.target).is_some_and(|p| {
                p.saturating_sub(self.position).signum() == self.direction && self.direction != 0
            })
    }
}
/// Positive amounts scroll down.
pub fn scroll(root: HWND, p: POINT, amount: i32) -> Result<bool> {
    scroll_checked(root, p, amount, || Ok(()))
}
pub fn scroll_checked(
    root: HWND,
    p: POINT,
    amount: i32,
    guard: impl Fn() -> Result<()>,
) -> Result<bool> {
    guard()?;
    let probe = ScrollProbe::begin(root, p, amount);
    let h = hover(root, p)?;
    for _ in 0..amount.unsigned_abs().min(30) {
        guard()?;
        let delta = (-120 * amount.signum()) as i16 as u16 as usize;
        post(h, WM_MOUSEWHEEL, delta << 16, pack(p.x, p.y))?;
        thread::sleep(Duration::from_millis(12))
    }
    guard()?;
    Ok(probe.is_some_and(|v| v.confirmed()))
}
pub fn path(a: POINT, b: POINT) -> Vec<POINT> {
    (1..=16)
        .map(|i| POINT {
            x: a.x + (b.x - a.x) * i / 16,
            y: a.y + (b.y - a.y) * i / 16,
        })
        .collect()
}
// A background edit can lose mouse capture between posted moves. For a
// selection inside one standard EDIT, ask the control for both insertion
// positions, set the range once and read it back without changing focus.
// RichEdit uses a different EM_CHARFROMPOS ABI and must not enter this path.
fn edit_message(h: HWND, msg: u32, w: usize, l: isize) -> Result<u32> {
    let mut result = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            h,
            msg,
            WPARAM(w),
            LPARAM(l),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            500,
            Some(&mut result),
        )
    };
    ensure!(sent.0 != 0, "Поле не ответило");
    Ok(result as u32)
}
fn edit_range(h: HWND, a: POINT, b: POINT) -> Result<Option<(u32, u32)>> {
    let class = pc::class(h).to_ascii_lowercase();
    if class != "edit" && !class.starts_with("windowsforms10.edit.") {
        return Ok(None);
    }
    guard(h)?;
    ensure!(
        unsafe { IsWindowEnabled(h).as_bool() } && edit_message(h, EM_GETPASSWORDCHAR, 0, 0)? == 0,
        "Поле недоступно"
    );
    let len = edit_message(h, WM_GETTEXTLENGTH, 0, 0)?;
    // Packed character indices have only 16 bits.
    if len >= u16::MAX as u32 {
        return Ok(None);
    }
    let mut rect = RECT::default();
    unsafe { GetClientRect(h, &mut rect)? };
    let position = |mut p: POINT| -> Result<u32> {
        ensure!(
            unsafe { ScreenToClient(h, &mut p).as_bool() },
            "Элемент изменился"
        );
        ensure!(
            rect.right > 0 && rect.bottom > 0 && rect.right <= 32768 && rect.bottom <= 32768,
            "Поле недоступно"
        );
        // Both endpoints are inside this HWND, possibly on its thin border.
        let x = p.x.clamp(0, rect.right - 1);
        let y = p.y.clamp(0, rect.bottom - 1);
        let index = edit_message(h, EM_CHARFROMPOS, 0, pack(x, y))? & 0xffff;
        ensure!(index <= len, "Элемент изменился");
        Ok(index)
    };
    Ok(Some((position(a)?, position(b)?)))
}
#[cfg(test)]
pub fn drag(root: HWND, a: POINT, b: POINT, stop: &AtomicBool) -> Result<()> {
    drag_checked(root, a, b, |_| check(stop)).map(drop)
}
pub fn drag_checked(
    root: HWND,
    a: POINT,
    b: POINT,
    mut guard: impl FnMut(POINT) -> Result<()>,
) -> Result<bool> {
    let h = child(root, a);
    if child(root, b) == h {
        if let Some((from, to)) = edit_range(h, a, b)? {
            guard(b)?;
            ensure!(
                child(root, a) == h && child(root, b) == h,
                "Элемент изменился"
            );
            edit_message(h, EM_SETSEL, from as usize, to as isize)?;
            let actual = edit_message(h, EM_GETSEL, 0, 0)?;
            ensure!(
                actual == (from.min(to) | (from.max(to) << 16)),
                "Выделение не подтверждено"
            );
            return Ok(from != to);
        }
    }
    let h = hover(root, a)?;
    let c = client(h, a);
    post(h, WM_LBUTTONDOWN, LEFT, pack(c.x, c.y))?;
    let mut last = c;
    let result = path(a, b).into_iter().try_for_each(|p| -> Result<()> {
        guard(p)?;
        let next = client(h, p);
        post(h, WM_MOUSEMOVE, LEFT, pack(next.x, next.y))?;
        last = next;
        thread::sleep(Duration::from_millis(16));
        Ok(())
    });
    // Release even if a workspace is revoked or a move failed.
    post(h, WM_LBUTTONUP, 0, pack(last.x, last.y))?;
    result.map(|_| false)
}
/// The field that has the focus inside the window, or the last clicked one.
pub(crate) fn focus(root: HWND, last: Option<HWND>) -> HWND {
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
pub(crate) fn popup(root: HWND) -> Option<bool> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let thread = GetWindowThreadProcessId(root, None);
        if thread == 0 {
            return None;
        }
        GetGUIThreadInfo(thread, &mut info).ok()?;
        if !info.flags.contains(GUI_POPUPMENUMODE) {
            return Some(false);
        }
        (info.hwndMenuOwner == root || IsChild(root, info.hwndMenuOwner).as_bool()).then_some(true)
    }
}
pub(crate) fn edit_selection(h: HWND) -> Option<(usize, usize)> {
    let class = pc::class(h).to_ascii_lowercase();
    if class != "edit" && !class.starts_with("windowsforms10.edit.") {
        return None;
    }
    guard(h).ok()?;
    if edit_message(h, EM_GETPASSWORDCHAR, 0, 0).ok()? != 0
        || edit_message(h, WM_GETTEXTLENGTH, 0, 0).ok()? >= 32768
    {
        return None;
    }
    let pair = edit_message(h, EM_GETSEL, 0, 0).ok()?;
    Some(((pair & 65535) as usize, (pair >> 16) as usize))
}
// Verify a changed range on the same field without reading its contents.
pub(crate) struct SelectionProbe {
    field: HWND,
    before: (usize, usize),
    expected: (usize, usize),
    double: bool,
}
impl SelectionProbe {
    pub fn pointer(root: HWND, p: POINT, end: POINT, op: &str) -> Option<Self> {
        if !matches!(op, "point" | "double" | "drag") {
            return None;
        }
        let field = child(root, p);
        if child(root, end) != field {
            return None;
        }
        let before = edit_selection(field)?;
        let (a, b) = edit_range(field, p, end).ok()??;
        if op == "drag" && a == b {
            return None;
        }
        Some(Self {
            field,
            before,
            expected: (a.min(b) as usize, a.max(b) as usize),
            double: op == "double",
        })
    }
    pub fn keys(field: HWND, keys: &[u16]) -> Option<Self> {
        if keys != [17, 65] {
            return None;
        }
        let before = edit_selection(field)?;
        let len = edit_message(field, WM_GETTEXTLENGTH, 0, 0).ok()? as usize;
        (len > 0).then_some(Self {
            field,
            before,
            expected: (0, len),
            double: false,
        })
    }
    pub fn confirmed(&self, field: HWND) -> bool {
        if field != self.field {
            return false;
        }
        let Some(now) = edit_selection(field) else {
            return false;
        };
        now != self.before
            && if self.double {
                now.0 <= self.expected.0 && self.expected.0 < now.1
            } else {
                now == self.expected
            }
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
        ensure!(focus(root, last) == h, "Поле ввода изменилось");
        guard(h)?;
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
    #[ignore = "requires the disposable document created by check/word.ps1"]
    fn word_document() -> Result<()> {
        let n = |key: &str| -> Result<i32> { Ok(std::env::var(key)?.parse()?) };
        let h = HWND(n("TALKING_WORD_HWND")? as isize as _);
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        ensure!(
            pid == n("TALKING_WORD_PID")? as u32
                && pc::class(h) == "OpusApp"
                && pc::title(h).contains("TalkingWordProbe"),
            "Not the disposable document"
        );
        let p = POINT {
            x: n("TALKING_WORD_X")?,
            y: n("TALKING_WORD_Y")?,
        };
        let mut before = POINT::default();
        unsafe { GetCursorPos(&mut before)? };
        let front = unsafe { GetForegroundWindow() };
        let child = click(h, p, "point")?;
        thread::sleep(Duration::from_millis(220));
        ensure!(pc::title(h).contains("TalkingWordProbe"), "Target changed");
        text(h, Some(child), "TEST", &AtomicBool::new(false))?;
        thread::sleep(Duration::from_millis(350));
        let mut after = POINT::default();
        unsafe { GetCursorPos(&mut after)? };
        println!(
            "child={}, pointer unchanged={}, focus unchanged={}",
            pc::class(child),
            before == after,
            front == unsafe { GetForegroundWindow() }
        );
        Ok(())
    }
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
    fn scroll_evidence_requires_the_requested_direction() -> Result<()> {
        unsafe {
            let field = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!(""),
                WS_POPUP | WS_VSCROLL,
                0,
                0,
                200,
                200,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            let set = |n| {
                let info = SCROLLINFO {
                    cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_RANGE | SIF_POS,
                    nMax: 100,
                    nPos: n,
                    ..Default::default()
                };
                windows::Win32::UI::Controls::SetScrollInfo(field, SB_VERT, &info, false);
            };
            set(10);
            let start =
                ScrollProbe::begin(field, POINT { x: 20, y: 20 }, 1).context("No scrollbar")?;
            assert!(!start.confirmed());
            set(5);
            assert!(!start.confirmed());
            set(12);
            assert!(start.confirmed());
            DestroyWindow(field)?;
        }
        Ok(())
    }
    #[test]
    fn edit_selection_without_activation() -> Result<()> {
        unsafe {
            let field = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("EDIT"),
                w!("Привет, мир"),
                WS_POPUP,
                10,
                10,
                340,
                32,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            let pos = |n| -> Result<POINT> {
                let x = edit_message(field, windows::Win32::UI::Controls::EM_POSFROMCHAR, n, 0)?
                    & 0xffff;
                let mut p = POINT { x: x as i32, y: 8 };
                ensure!(ClientToScreen(field, &mut p).as_bool(), "ClientToScreen");
                Ok(p)
            };
            let (left, right) = (pos(2)?, pos(5)?);
            let mut cursor = POINT::default();
            let foreground = GetForegroundWindow();
            GetCursorPos(&mut cursor)?;
            for (a, b) in [(left, right), (right, left)] {
                edit_message(field, EM_SETSEL, 0, 0)?;
                let probe = SelectionProbe::pointer(field, a, b, "drag").unwrap();
                let double = SelectionProbe::pointer(field, left, left, "double").unwrap();
                assert!(!probe.confirmed(field));
                assert!(drag_checked(field, a, b, |_| Ok(()))?);
                assert!(probe.confirmed(field));
                assert!(double.confirmed(field));
                let same = SelectionProbe::pointer(field, a, b, "drag").unwrap();
                assert!(!same.confirmed(field));
                assert_eq!(edit_message(field, EM_GETSEL, 0, 0)?, 2 | (5 << 16));
                assert_eq!(edit_selection(field), Some((2, 5)));
                let caret = SelectionProbe::pointer(field, left, left, "point").unwrap();
                edit_message(field, EM_SETSEL, 2, 2)?;
                assert!(caret.confirmed(field));
                let all = SelectionProbe::keys(field, &[17, 65]).unwrap();
                edit_message(field, EM_SETSEL, 0, -1)?;
                assert!(all.confirmed(field));
            }
            let mut after = POINT::default();
            GetCursorPos(&mut after)?;
            assert_eq!(foreground, GetForegroundWindow());
            assert_eq!(cursor, after);
            DestroyWindow(field)?;
        }
        Ok(())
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
            // Both directions, including a partial range with Cyrillic text.
            for (a, b) in [(12, 290), (290, 12)] {
                drag(root, at(a, 20), at(b, 20), &stop)?;
                assert_eq!(edit_message(edit, EM_GETSEL, 0, 0)?, 10 << 16);
            }
            let pos = |n| -> Result<POINT> {
                let x = edit_message(edit, windows::Win32::UI::Controls::EM_POSFROMCHAR, n, 0)?
                    & 0xffff;
                Ok(at(10 + x as i32, 20))
            };
            drag(root, pos(2)?, pos(5)?, &stop)?;
            assert_eq!(edit_message(edit, EM_GETSEL, 0, 0)?, 2 | (5 << 16));
            assert!(drag_checked(root, pos(0)?, pos(3)?, |_| bail!("cancelled")).is_err());
            assert_eq!(edit_message(edit, EM_GETSEL, 0, 0)?, 2 | (5 << 16));
            assert!(drag(root, at(15, 70), at(120, 70), &stop).is_err());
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
