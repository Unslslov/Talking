use super::*;
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
/// What is drawn now. Every change takes the next turn, so a late guard of an
/// old drawing cannot wipe a new one.
#[derive(Default)]
pub struct Board {
    turn: u64,
    over: Option<(isize, RECT)>,
    /// Until then the pointer stays where the user asked to show it.
    guest: Option<Instant>,
}
/// What must not change below a drawing.
struct Still {
    rect: RECT,
    title: String,
}
impl Still {
    fn of(h: HWND) -> Option<Self> {
        unsafe {
            if !IsWindow(Some(h)).as_bool()
                || !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
            {
                return None;
            }
            let mut rect = RECT::default();
            GetWindowRect(h, &mut rect).ok()?;
            Some(Self {
                rect,
                title: name(&pc::title(h)),
            })
        }
    }
}
/// A title without the counter of new messages: "(3) Mail" is still "Mail".
fn name(title: &str) -> String {
    let rest = title
        .strip_prefix('(')
        .and_then(|v| v.split_once(')'))
        .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '+'));
    rest.map_or(title, |(_, v)| v).trim().to_owned()
}
/// The points where a shape must be visible.
fn spots(v: &draw::Shape) -> Vec<POINT> {
    let at = |x: i32, y: i32| POINT { x, y };
    match (v.kind, v.points.as_slice()) {
        ("box" | "circle", [a, b]) => vec![at((a.0 + b.0) / 2, (a.1 + b.1) / 2)],
        ("arrow" | "line", [a, b]) => vec![
            at(b.0, b.1),
            at(a.0, a.1),
            at((a.0 + b.0) / 2, (a.1 + b.1) / 2),
        ],
        (_, all) => all.iter().step_by(6).map(|p| at(p.0, p.1)).collect(),
    }
}
/// Whether another window lies above one of the points. Menus and dialogs of
/// the window itself do not count, and neither do the notices of Talking.
fn covered(h: HWND, spots: &[POINT]) -> bool {
    let mut own = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut own)) };
    let mut area = RECT::default();
    if unsafe { GetWindowRect(h, &mut area) }.is_err() {
        return true;
    }
    spots.iter().any(|p| {
        // A line may start at the very border.
        let p = POINT {
            x: p.x
                .clamp(area.left + 8, (area.right - 9).max(area.left + 8)),
            y: p.y.clamp(area.top + 8, (area.bottom - 9).max(area.top + 8)),
        };
        unsafe {
            let top = GetAncestor(WindowFromPoint(p), GA_ROOT);
            if top == h || top.is_invalid() || GetAncestor(top, GA_ROOTOWNER) == h {
                return false;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(top, Some(&mut pid));
            if pid == std::process::id() {
                return pc::title(top) == "Talking";
            }
            pid != own || !pc::title(top).is_empty()
        }
    })
}
impl Runtime {
    pub fn hide(&self) {
        if let Some(win) = self.app.get_webview_window("overlay") {
            if let Ok(h) = win.hwnd() {
                unsafe {
                    let _ = ShowWindow(HWND(h.0), SW_HIDE);
                }
            }
        }
    }
    /// Draws over a window. The drawing stays after the task and disappears as
    /// soon as it no longer fits what is below it. Clicks pass through.
    pub fn draw(
        self: &Arc<Self>,
        h: HWND,
        shapes: &[draw::Shape],
        page: bool,
        tab: Option<V>,
    ) -> Result<()> {
        self.clear_marks();
        let spots: Vec<POINT> = shapes.iter().flat_map(spots).collect();
        let first = spots.first().context("Нет меток")?;
        let guide = self.lock().guide;
        // The user asked to see this window, so it comes up without the focus.
        if covered(h, &spots) {
            ensure!(!guide, "Открой окно поверх остальных и повтори запрос");
            unsafe {
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS,
                );
            }
            thread::sleep(Duration::from_millis(150));
            ensure!(!covered(h, &spots), "Окно закрыто другим окном");
        }
        let still = Still::of(h).context("Окно свёрнуто")?;
        let (win, m) = self.cover(&RECT {
            left: first.x,
            top: first.y,
            right: first.x + 1,
            bottom: first.y + 1,
        })?;
        // Fractions of the monitor do not depend on its scale.
        let (w, height) = ((m.right - m.left) as f64, (m.bottom - m.top) as f64);
        let list: Vec<_> = shapes
            .iter()
            .map(|v| {
                let points: Vec<_> = v
                    .points
                    .iter()
                    .map(|(x, y)| [f64::from(x - m.left) / w, f64::from(y - m.top) / height])
                    .collect();
                json!({"kind":v.kind,"points":points,"label":v.label,"color":v.color})
            })
            .collect();
        let turn = {
            let mut b = self.board.lock().unwrap();
            b.turn += 1;
            b.over = Some((h.0 as isize, m));
            b.turn
        };
        win.emit("marks", json!(list))?;
        let rt = self.clone();
        let observation = {
            let d = self.lock();
            (page && !guide && d.options["no_image"] != true).then(|| d.metrics.clone())
        };
        let h = h.0 as isize;
        thread::spawn(move || {
            rt.guard(
                turn,
                HWND(h as _),
                still,
                &spots,
                page || guide,
                observation,
                tab,
            );
            rt.wipe(turn)
        });
        Ok(())
    }
    /// Returns when the drawing should disappear or another one has replaced it.
    #[allow(clippy::too_many_arguments)]
    fn guard(
        &self,
        turn: u64,
        h: HWND,
        still: Still,
        spots: &[POINT],
        page: bool,
        observation: Option<metrics::Metrics>,
        tab: Option<V>,
    ) {
        let mut eyes = observation.and_then(|metrics| {
            let mut eyes = watch::Eyes::new(metrics).ok()?;
            eyes.sharpen().ok()?;
            eyes.look(h.0 as isize).ok()?;
            Some(eyes)
        });
        let began = Instant::now();
        let mut checked = began;
        let mut first = None;
        let (mut hidden, mut other) = (0, 0);
        loop {
            thread::sleep(Duration::from_millis(100));
            if self.board.lock().unwrap().turn != turn {
                return;
            }
            if let Some(expected) = &tab {
                if began.elapsed() > Duration::from_secs(60) {
                    return;
                }
                if checked.elapsed() >= Duration::from_millis(450) {
                    if !pc::chrome(pc::guide::tab_check(expected)).is_ok_and(|v| v == *expected) {
                        return;
                    }
                    checked = Instant::now();
                }
            }
            let Some(now) = Still::of(h) else { return };
            if now.rect != still.rect || page && now.title != still.title {
                return;
            }
            // A menu may flash above the window for a moment.
            hidden = if covered(h, spots) { hidden + 1 } else { 0 };
            if hidden > 1 {
                return;
            }
            let Some(fine) = eyes.as_mut().and_then(|e| e.fine()) else {
                continue;
            };
            let old = first.get_or_insert_with(|| fine.clone());
            match watch::motion(old, &fine) {
                watch::Motion::Same => other = 0,
                watch::Motion::Scrolled => return,
                // A page may redraw itself once, a new page stays.
                watch::Motion::Replaced => {
                    other += 1;
                    if other > 3 {
                        return;
                    }
                }
            }
        }
    }
    /// Whether something is drawn now.
    pub fn drawn(&self) -> bool {
        self.board.lock().unwrap().over.is_some()
    }
    fn wipe(&self, turn: u64) {
        if self.board.lock().unwrap().turn == turn {
            self.clear_marks()
        }
    }
    pub fn clear_marks(&self) {
        {
            let mut b = self.board.lock().unwrap();
            b.turn += 1;
            if b.over.take().is_none() {
                return;
            }
        }
        // The page hides the window itself if the pointer is not there.
        if let Some(win) = self.app.get_webview_window("hints") {
            let _ = win.emit("marks", V::Null);
        }
    }
    /// The page has nothing to show.
    pub fn rest_hints(&self) {
        if self.drawn() {
            return;
        }
        if let Some(win) = self.app.get_webview_window("hints") {
            if let Ok(h) = win.hwnd() {
                unsafe {
                    let _ = ShowWindow(HWND(h.0), SW_HIDE);
                }
            }
        }
    }
    /// Moves the virtual pointer to the place where the next step happens. It is
    /// shown only if that place is really visible, not covered by another window.
    pub fn pointer(&self, h: HWND, p: POINT, op: &str) {
        let kind = s(&self.lock().options, "cursor").to_owned();
        if kind == "off" {
            return;
        }
        if unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) } != h {
            return self.clear_pointer();
        }
        let r = RECT {
            left: p.x,
            top: p.y,
            right: p.x + 1,
            bottom: p.y + 1,
        };
        // The same window shows both, so a step elsewhere ends the drawing.
        let over = self.board.lock().unwrap().over;
        if over.is_some_and(|(window, m)| {
            window != h.0 as isize
                || !(m.left..m.right).contains(&p.x)
                || !(m.top..m.bottom).contains(&p.y)
        }) {
            self.clear_marks()
        }
        let Ok((win, m)) = self.cover(&r) else { return };
        // Only now is the look really sent. A step in a covered place above
        // must not count, or the pointer keeps the look it had before.
        let ready = std::mem::replace(&mut self.lock().skin, true);
        if !ready {
            let _ = win.emit("skin", skin::skin(&kind));
        }
        let (w, h) = ((m.right - m.left) as f64, (m.bottom - m.top) as f64);
        let _ = win.emit(
            "pointer",
            json!({"x":f64::from(p.x-m.left)/w,"y":f64::from(p.y-m.top)/h,"op":op}),
        );
        // The picture arrives first, so the user sees where the click goes.
        thread::sleep(Duration::from_millis(170))
    }
    /// Shows the pointer on a monitor because the user wants to see it. Nothing
    /// is pressed there. It stays after the task for a while.
    pub fn present(&self, a: &V) -> Result<String> {
        const STAY: Duration = Duration::from_secs(12);
        let list = screens::list();
        let screen = match a["monitor"].as_u64() {
            Some(n) => list.iter().find(|v| u64::from(v.number) == n),
            None => list.iter().find(|v| v.main).or(list.first()),
        };
        let screen = screen.with_context(|| {
            let all: Vec<_> = list.iter().map(|v| v.number.to_string()).collect();
            format!("Такого монитора нет. Есть: {}", all.join(", "))
        })?;
        let part = |k: &str| a[k].as_f64().unwrap_or(50.).clamp(3., 97.) / 100.;
        self.clear_marks();
        let (win, _) = self.cover(&screen.rect)?;
        let kind = {
            let mut d = self.lock();
            d.skin = true;
            s(&d.options, "cursor").to_owned()
        };
        // A pointer that is turned off is still shown on request, as the usual arrow.
        let kind = if kind == "off" { "talking" } else { &kind };
        win.emit("skin", skin::skin(kind))?;
        win.emit(
            "pointer",
            json!({"x":part("x"),"y":part("y"),"op":"present","stay":STAY.as_millis() as u64}),
        )?;
        self.board.lock().unwrap().guest = Some(Instant::now() + STAY);
        Ok(screen.number.to_string())
    }
    pub fn presented(&self) -> bool {
        let guest = self.board.lock().unwrap().guest;
        guest.is_some_and(|t| t > Instant::now())
    }
    pub fn clear_pointer(&self) {
        self.board.lock().unwrap().guest = None;
        if let Some(win) = self.app.get_webview_window("hints") {
            let _ = win.emit("pointer", V::Null);
        }
    }
    /// Spreads the transparent window over the monitor that holds the area.
    fn cover(&self, area: &RECT) -> Result<(tauri::WebviewWindow, RECT)> {
        let win = self.app.get_webview_window("hints").context("hints")?;
        win.set_ignore_cursor_events(true)?;
        unsafe {
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(MonitorFromRect(area, MONITOR_DEFAULTTONEAREST), &mut mi).ok()?;
            let m = mi.rcMonitor;
            SetWindowPos(
                HWND(win.hwnd()?.0),
                Some(HWND_TOPMOST),
                m.left,
                m.top,
                m.right - m.left,
                m.bottom - m.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            Ok((win, m))
        }
    }
    pub fn popup(&self, text: &str, key: &str) -> Result<()> {
        self.notice("", text, key)
    }
    pub fn notice(&self, title: &str, text: &str, key: &str) -> Result<()> {
        let win = self.app.get_webview_window("overlay").context("overlay")?;
        let main = self.app.get_webview_window("main").context("main")?;
        let (w, h) = (
            win.outer_size()?.width as i32,
            win.outer_size()?.height as i32,
        );
        let (language, volume, offer) = {
            let d = self.lock();
            let word = |k| s(&d.options, k).to_owned();
            (word("language"), word("volume"), d.offer.clone())
        };
        win.emit("notice", json!({"key":key,"offer":offer,"text":tr(text),"title":tr(title),"language":language,"volume":volume}))?;
        unsafe {
            let monitor = MonitorFromWindow(HWND(main.hwnd()?.0), MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(monitor, &mut mi).ok()?;
            SetWindowPos(
                HWND(win.hwnd()?.0),
                Some(HWND_TOPMOST),
                mi.rcWork.right - w - 18,
                mi.rcWork.bottom - h - 18,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{w, PCWSTR};
    #[test]
    fn counters() {
        assert_eq!(name("(3) Mail - Google Chrome"), "Mail - Google Chrome");
        assert_eq!(name("(99+) Mail"), "Mail");
        assert_eq!(name("(draft) Mail"), "(draft) Mail");
        assert_ne!(name("Mail"), name("Search"));
    }
    unsafe fn open(title: PCWSTR, x: i32) -> HWND {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            w!("EDIT"),
            title,
            WS_POPUP | WS_VISIBLE,
            x,
            100,
            300,
            200,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    }
    /// What wipes a drawing: another window above it, a move, a minimize, a close.
    #[test]
    #[ignore = "opens a test window"]
    fn below_the_drawing() {
        unsafe {
            let below = open(w!("page"), 100);
            let at = |x: i32, y: i32| POINT { x, y };
            let spots = [at(150, 150), at(350, 250)];
            assert!(!covered(below, &spots));
            let above = open(w!("Talking"), 300);
            assert!(covered(below, &spots) && !covered(below, &spots[..1]));
            SetWindowPos(
                below,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
            .unwrap();
            assert!(!covered(below, &spots));
            let still = Still::of(below).unwrap();
            SetWindowPos(
                below,
                None,
                120,
                100,
                300,
                200,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
            assert_ne!(Still::of(below).unwrap().rect, still.rect);
            let _ = ShowWindow(below, SW_MINIMIZE);
            assert!(Still::of(below).is_none());
            DestroyWindow(above).unwrap();
            DestroyWindow(below).unwrap();
            assert!(Still::of(below).is_none());
        }
    }
}
