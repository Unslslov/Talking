//! Gives the focus back. A program that is clicked in the background may bring
//! itself forward, and the user's typing would then go to the wrong window.
use super::*;
use windows::Win32::{
    Foundation::HWND, System::Threading::*, UI::Input::KeyboardAndMouse::*,
    UI::WindowsAndMessaging::*,
};
pub struct Keeper(Flag);
/// A question to the user is open. It may wait for hours, and any window may
/// come forward meanwhile.
pub static REST: AtomicBool = AtomicBool::new(false);
fn owner(h: HWND) -> (u32, u32) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    (thread, pid)
}
/// Mouse buttons, Alt and Win: the ways a person switches windows.
fn intent() -> bool {
    [0x01, 0x02, 0x04, 0x12, 0x5b, 0x5c]
        .into_iter()
        .map(|k| unsafe { GetAsyncKeyState(k) as u16 & 0x8001 != 0 })
        // Consume pending presses on all keys, even when the first is down.
        .fold(false, |any, pressed| any | pressed)
}
pub(super) fn restore(to: HWND) {
    unsafe {
        // AttachThreadInput requires a message queue on both threads.
        // The keeper is a fresh worker, unlike the UI thread.
        let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
        let me = GetCurrentThreadId();
        // Windows lets only the owner of the foreground pass it on.
        let holder = owner(GetForegroundWindow()).0;
        let joined = holder != 0 && holder != me && AttachThreadInput(me, holder, true).as_bool();
        // The worker is neither the foreground thread nor the owner of the
        // destination. Join the destination only for the activation itself.
        let target = owner(to).0;
        let destination = target != 0
            && target != me
            && target != holder
            && AttachThreadInput(me, target, true).as_bool();
        let _accepted = SetForegroundWindow(to);
        if destination {
            let _ = AttachThreadInput(me, target, false);
        }
        #[cfg(test)]
        eprintln!(
            "restore joined={joined} destination={destination} accepted={}",
            _accepted.as_bool()
        );
        if joined {
            let _ = AttachThreadInput(me, holder, false);
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
struct Window {
    handle: isize,
    pid: u32,
}
impl Window {
    fn foreground() -> Option<Self> {
        let h = unsafe { GetForegroundWindow() };
        let pid = owner(h).1;
        (pid != 0).then_some(Self {
            handle: h.0 as isize,
            pid,
        })
    }
    fn hwnd(self) -> HWND {
        HWND(self.handle as _)
    }
    fn alive(self) -> bool {
        owner(self.hwnd()).1 == self.pid
    }
}
#[derive(Debug, PartialEq)]
enum Action {
    Wait,
    Restore(Window),
    Returned,
}
struct Guard {
    home: Window,
    pending: bool,
    reported: bool,
}
impl Guard {
    fn new(home: Window) -> Self {
        Self {
            home,
            pending: false,
            reported: false,
        }
    }
    fn observe(&mut self, now: Window, user: bool, rest: bool, alive: bool) -> Action {
        if rest || user || !alive {
            self.home = now;
            self.pending = false;
        } else if now == self.home {
            if std::mem::take(&mut self.pending) && !self.reported {
                self.reported = true;
                return Action::Returned;
            }
        } else if now.pid == self.home.pid || now.pid == std::process::id() {
            self.home = now;
            self.pending = false;
        } else {
            self.pending = true;
            return Action::Restore(self.home);
        }
        Action::Wait
    }
}
impl Keeper {
    /// Capture before the caller can start a step. Only a subsequent observation
    /// of the original window confirms that Windows actually returned focus.
    pub fn new(told: impl Fn() + Send + 'static) -> Self {
        let done = Flag::default();
        let Some(home) = Window::foreground() else {
            return Self(done);
        };
        let mut guard = Guard::new(home);
        intent();
        let mut meant: Option<Instant> = None;
        let flag = done.clone();
        thread::spawn(move || {
            let mut end = None;
            let mut count = 0;
            loop {
                if flag.load(SeqCst) {
                    let end =
                        end.get_or_insert_with(|| Instant::now() + Duration::from_millis(900));
                    if Instant::now() > *end {
                        return;
                    }
                }
                if intent() {
                    meant = Some(Instant::now());
                }
                if let Some(now) = Window::foreground() {
                    let user = meant.is_some_and(|t| t.elapsed() < Duration::from_millis(700));
                    let rest = REST.load(SeqCst);
                    let alive = now == guard.home || guard.home.alive();
                    #[cfg(test)]
                    let previous = guard.home;
                    let action = guard.observe(now, user, rest, alive);
                    #[cfg(test)]
                    if previous != now || action == Action::Returned {
                        eprintln!("focus home={previous:?} current={now:?} user={user} rest={rest} action={action:?}");
                    }
                    match action {
                        Action::Restore(to) => {
                            if count >= 12 {
                                return;
                            }
                            if intent() {
                                meant = Some(Instant::now());
                                guard.pending = false;
                            } else if !REST.load(SeqCst)
                                && Window::foreground() == Some(now)
                                && to.alive()
                            {
                                restore(to.hwnd());
                                count += 1;
                            } else {
                                guard.pending = false;
                            }
                        }
                        Action::Returned => told(),
                        Action::Wait => (),
                    }
                }
                thread::sleep(Duration::from_millis(8))
            }
        });
        Self(done)
    }
}
impl Drop for Keeper {
    fn drop(&mut self) {
        self.0.store(true, SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOME: Window = Window {
        handle: 1,
        pid: 0xfffffff0,
    };
    const OTHER: Window = Window {
        handle: 2,
        pid: 0xfffffff1,
    };
    #[test]
    fn report_only_a_confirmed_return_once() {
        let mut g = Guard::new(HOME);
        for _ in 0..2 {
            assert_eq!(g.observe(OTHER, false, false, true), Action::Restore(HOME));
        }
        assert_eq!(g.observe(HOME, false, false, true), Action::Returned);
        assert_eq!(g.observe(OTHER, false, false, true), Action::Restore(HOME));
        assert_eq!(g.observe(HOME, false, false, true), Action::Wait);
    }
    #[test]
    fn yield_to_user_dialog_or_replaced_window() {
        for (user, rest, alive) in [
            (true, false, true),
            (false, true, true),
            (false, false, false),
        ] {
            let mut g = Guard::new(HOME);
            assert_eq!(g.observe(OTHER, false, false, true), Action::Restore(HOME));
            assert_eq!(g.observe(OTHER, user, rest, alive), Action::Wait);
            assert_eq!(g.observe(OTHER, false, false, true), Action::Wait);
            assert_eq!(g.observe(HOME, false, false, true), Action::Restore(OTHER));
        }
    }
    #[test]
    fn allow_same_process_and_talking() {
        for pid in [HOME.pid, std::process::id()] {
            let mut g = Guard::new(HOME);
            let popup = Window { pid, ..OTHER };
            assert_eq!(g.observe(popup, false, false, true), Action::Wait);
            assert_eq!(g.home, popup);
        }
    }
}
