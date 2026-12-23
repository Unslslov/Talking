use super::*;
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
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
    /// Draws arrows and labels over one monitor. Clicks pass through the window.
    pub fn marks(&self, marks: &[(RECT, String)]) -> Result<()> {
        let Some((first, _)) = marks.first() else {
            bail!("Нет меток")
        };
        let (win, m) = self.cover(first)?;
        // Fractions of the monitor do not depend on its scale.
        let (w, h) = ((m.right - m.left) as f64, (m.bottom - m.top) as f64);
        let list: Vec<_> = marks
            .iter()
            .filter(|(r, _)| {
                r.left < m.right && r.right > m.left && r.top < m.bottom && r.bottom > m.top
            })
            .map(|(r, label)| {
                json!({
                    "x": f64::from(r.left - m.left) / w,
                    "y": f64::from(r.top - m.top) / h,
                    "w": f64::from(r.right - r.left) / w,
                    "h": f64::from(r.bottom - r.top) / h,
                    "label": label
                })
            })
            .collect();
        win.emit("marks", json!(list))?;
        Ok(())
    }
    /// Moves the virtual pointer to the place where the next step happens. It is
    /// shown only if that place is really visible, not covered by another window.
    pub fn pointer(&self, h: HWND, p: POINT, op: &str) {
        let (kind, ready) = {
            let mut d = self.lock();
            let ready = std::mem::replace(&mut d.skin, true);
            (s(&d.options, "cursor").to_owned(), ready)
        };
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
        let Ok((win, m)) = self.cover(&r) else { return };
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
    pub fn clear_pointer(&self) {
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
    pub fn clear_marks(&self) {
        if let Some(win) = self.app.get_webview_window("hints") {
            if let Ok(h) = win.hwnd() {
                unsafe {
                    let _ = ShowWindow(HWND(h.0), SW_HIDE);
                }
            }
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
        win.emit("notice", json!({"key":key,"text":text,"title":title}))?;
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
