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
        .any(|k| unsafe { GetAsyncKeyState(k) as u16 & 0x8001 != 0 })
}
fn restore(to: HWND) {
    unsafe {
        let me = GetCurrentThreadId();
        // Windows lets only the owner of the foreground pass it on.
        let holder = owner(GetForegroundWindow()).0;
        let joined = holder != 0 && holder != me && AttachThreadInput(me, holder, true).as_bool();
        let _ = SetForegroundWindow(to);
        if joined {
            let _ = AttachThreadInput(me, holder, false);
        }
    }
}
impl Keeper {
    /// Guards the current window until dropped and a little longer, because
    /// programs often react with a delay. `told` runs at the first return.
    pub fn new(told: impl Fn() + Send + 'static) -> Self {
        let done = Flag::default();
        let flag = done.clone();
        thread::spawn(move || {
            let mut home = unsafe { GetForegroundWindow() };
            let mut end = None;
            let mut meant: Option<Instant> = None;
            let mut count = 0;
            // The state before the guard started does not count.
            intent();
            loop {
                if flag.load(SeqCst) {
                    let end =
                        end.get_or_insert_with(|| Instant::now() + Duration::from_millis(900));
                    if Instant::now() > *end {
                        return;
                    }
                }
                if intent() {
                    meant = Some(Instant::now())
                }
                let now = unsafe { GetForegroundWindow() };
                if REST.load(SeqCst) {
                    home = now
                }
                if !now.is_invalid() && now != home {
                    let by_user = meant.is_some_and(|t| t.elapsed() < Duration::from_millis(700));
                    let pid = owner(now).1;
                    if home.is_invalid()
                        || by_user
                        || pid == owner(home).1
                        || pid == std::process::id()
                        || !unsafe { IsWindow(Some(home)) }.as_bool()
                    {
                        home = now
                    } else {
                        restore(home);
                        count += 1;
                        if count == 1 {
                            told()
                        }
                        // Some full-screen programs insist. Fighting would only blink.
                        if count > 12 {
                            return;
                        }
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
