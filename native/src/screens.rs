//! Monitors of the computer, numbered as in the names DISPLAY1 and DISPLAY2.
use super::*;
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::*,
    },
};
pub struct Screen {
    pub number: u32,
    pub rect: RECT,
    pub main: bool,
}
pub fn list() -> Vec<Screen> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<Screen>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut info.monitorInfo).as_bool() {
            let digits: String = String::from_utf16_lossy(&info.szDevice)
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            list.push(Screen {
                number: digits.parse().unwrap_or(list.len() as u32 + 1),
                rect: info.monitorInfo.rcMonitor,
                main: info.monitorInfo.dwFlags & 1 != 0,
            })
        }
        BOOL(1)
    }
    let mut found: Vec<Screen> = vec![];
    unsafe {
        let data = LPARAM(&mut found as *mut Vec<Screen> as isize);
        let _ = EnumDisplayMonitors(None, None, Some(add), data);
    }
    found.sort_by_key(|v| v.number);
    found
}
/// Numbers and places, enough to tell one monitor from another.
pub fn describe(list: &[Screen]) -> V {
    let main = list.iter().find(|v| v.main).map(|v| v.rect);
    let main = main.unwrap_or_default();
    json!(list
        .iter()
        .map(|v| {
            let r = &v.rect;
            let place = if v.main {
                "основной"
            } else if r.right <= main.left {
                "слева от основного"
            } else if r.left >= main.right {
                "справа от основного"
            } else if r.bottom <= main.top {
                "над основным"
            } else {
                "под основным"
            };
            json!([v.number, place])
        })
        .collect::<Vec<_>>())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() {
        let screen = |number, left, main| Screen {
            number,
            rect: RECT {
                left,
                top: 0,
                right: left + 1920,
                bottom: 1080,
            },
            main,
        };
        let v = describe(&[screen(1, 0, true), screen(2, -1920, false)]);
        assert_eq!(v, json!([[1, "основной"], [2, "слева от основного"]]));
        assert!(list().iter().filter(|v| v.main).count() <= 1)
    }
}
