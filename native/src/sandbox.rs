//! The agent's own terminal. Commands never run as the user of this computer. They
//! run as a separate user of Windows, TalkingAgent, that has no network, sees only
//! the folder it was given and deletes nothing there without a permission. Windows itself
//! enforces this, so it holds even if a page has talked the agent into something.
use super::*;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::{io::Read, io::Write, os::windows::io::FromRawHandle, path::Path};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::{Pipes::CreatePipe, StationsAndDesktops::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};
const USER: &str = "TalkingAgent";
const STAGE: &str = "TalkingAgent";
/// Folders that are open for the terminal until the task ends.
static OPEN: Mutex<Vec<(PathBuf, Level)>> = Mutex::new(vec![]);
fn base() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()))
        .join("Talking")
}
fn work() -> PathBuf {
    base().join("work")
}
fn sealed() -> PathBuf {
    home().join("terminal.bin")
}
fn journal() -> PathBuf {
    home().join("terminal.json")
}
/// The password is saved only after the terminal has passed its own test.
pub fn ready() -> bool {
    sealed().is_file()
}
fn password() -> Result<String> {
    let data = fs::read(sealed()).context("Терминал агента ещё не настроен")?;
    Ok(String::from_utf8(keys::protect(&data, false)?)?)
}
struct Sid(Vec<u64>);
impl Sid {
    fn of(name: &str) -> Result<Self> {
        let (mut size, mut wide) = (0, 0);
        let (name, mut kind) = (HSTRING::from(name), SID_NAME_USE::default());
        unsafe {
            let _ = LookupAccountNameW(None, &name, None, &mut size, None, &mut wide, &mut kind);
            ensure!(size > 0, "Нет пользователя терминала");
            let mut data = vec![0u64; size as usize / 8 + 1];
            let mut domain = vec![0u16; wide as usize + 1];
            LookupAccountNameW(
                None,
                &name,
                Some(PSID(data.as_mut_ptr().cast())),
                &mut size,
                Some(PWSTR(domain.as_mut_ptr())),
                &mut wide,
                &mut kind,
            )?;
            Ok(Self(data))
        }
    }
    fn agent() -> Result<Self> {
        let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| ".".into());
        Self::of(&format!(r"{host}\{USER}")).or_else(|_| Self::of(USER))
    }
    /// Everyone who has signed in to this computer.
    fn of_all() -> Result<Self> {
        let mut data = vec![0u64; 9];
        let mut size = 72;
        let to = PSID(data.as_mut_ptr().cast());
        unsafe { CreateWellKnownSid(WinAuthenticatedUserSid, None, Some(to), &mut size)? }
        Ok(Self(data))
    }
    fn me() -> Result<Self> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let mut data = vec![0u64; 32];
            let mut size = 0;
            let room = data.len() as u32 * 8;
            let to = Some(data.as_mut_ptr().cast());
            let read = GetTokenInformation(token, TokenUser, to, room, &mut size);
            let _ = CloseHandle(token);
            read?;
            let sid = (*data.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let count = GetLengthSid(sid) as usize;
            let mut own = vec![0u64; count / 8 + 1];
            std::ptr::copy_nonoverlapping(sid.0.cast::<u8>(), own.as_mut_ptr().cast(), count);
            Ok(Self(own))
        }
    }
    fn raw(&self) -> PSID {
        PSID(self.0.as_ptr() as *mut _)
    }
    fn text(&self) -> Result<String> {
        unsafe {
            let mut text = PWSTR::null();
            ConvertSidToStringSidW(self.raw(), &mut text)?;
            let out = text.to_string();
            LocalFree(Some(HLOCAL(text.0.cast())));
            Ok(out?)
        }
    }
    /// An entry of an access list about this user.
    fn entry(&self, mode: ACCESS_MODE, rights: u32, deep: bool) -> EXPLICIT_ACCESS_W {
        EXPLICIT_ACCESS_W {
            grfAccessPermissions: rights,
            grfAccessMode: mode,
            grfInheritance: if deep {
                SUB_CONTAINERS_AND_OBJECTS_INHERIT
            } else {
                NO_INHERITANCE
            },
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_USER,
                ptstrName: PWSTR(self.raw().0.cast()),
                ..Default::default()
            },
        }
    }
}
/// Reading and running, changing and adding, deleting and renaming. Until the user
/// allows the last ones, they are refused by name, whoever else may have them.
const LOOK: u32 = 0x1200A9;
const CHANGE: u32 = 0x120116;
const DROP: u32 = 0x10000 | 0x40;
/// Removes everything a list says about the user itself. What comes from the
/// folder above is not ours.
unsafe fn forget(list: *mut ACL, sid: &Sid) -> Result<()> {
    if list.is_null() {
        return Ok(());
    }
    for i in (0..(*list).AceCount as u32).rev() {
        let mut item = std::ptr::null_mut();
        GetAce(list, i, &mut item)?;
        // Allowing and refusing entries are built the same way.
        let ace = &*item.cast::<ACCESS_ALLOWED_ACE>();
        let ours = ace.Header.AceType <= 1
            && ace.Header.AceFlags & 0x10 == 0
            && EqualSid(PSID((&raw const ace.SidStart).cast_mut().cast()), sid.raw()).is_ok();
        if ours {
            DeleteAce(list, i)?
        }
    }
    Ok(())
}
/// A new list with other words about the user. The rest stays as it was.
unsafe fn renew(old: *mut ACL, sid: &Sid, entries: &[EXPLICIT_ACCESS_W]) -> Result<*mut ACL> {
    let mut new = std::ptr::null_mut();
    forget(old, sid)?;
    SetEntriesInAclW(Some(entries), Some(old), &mut new).ok()?;
    Ok(new)
}
/// Replaces what the access list of a folder says about a user.
fn access(folder: &Path, sid: &Sid, entries: &[EXPLICIT_ACCESS_W]) -> Result<()> {
    let name = HSTRING::from(folder);
    unsafe {
        let (mut old, mut new) = (std::ptr::null_mut(), std::ptr::null_mut());
        let mut whole = PSECURITY_DESCRIPTOR::default();
        let what = DACL_SECURITY_INFORMATION;
        GetNamedSecurityInfoW(
            &name,
            SE_FILE_OBJECT,
            what,
            None,
            None,
            Some(&mut old),
            None,
            &mut whole,
        )
        .ok()?;
        let set = (|| {
            // A missing list means that everyone may do everything, as on a flash
            // drive, and such a list must never be written either.
            ensure!(!old.is_null(), "На этом диске права папок не работают");
            let list = if entries.is_empty() {
                forget(old, sid)?;
                old
            } else {
                new = renew(old, sid, entries)?;
                new
            };
            ensure!(!list.is_null(), "Права папки не изменились");
            SetNamedSecurityInfoW(&name, SE_FILE_OBJECT, what, None, None, Some(list), None)
                .ok()?;
            Ok(())
        })();
        LocalFree(Some(HLOCAL(whole.0)));
        if !new.is_null() {
            LocalFree(Some(HLOCAL(new.cast())));
        }
        set
    }
}
/// What the terminal may do in a folder. Each level includes the previous ones.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug, Serialize, Deserialize)]
enum Level {
    Look,
    Change,
    Drop,
}
fn admit(folder: &Path, sid: &Sid, level: Level) -> Result<()> {
    access(folder, sid, &admission(sid, level))
}
fn admission(sid: &Sid, level: Level) -> Vec<EXPLICIT_ACCESS_W> {
    let grant = |rights| sid.entry(GRANT_ACCESS, rights, true);
    let deny = sid.entry(DENY_ACCESS, DROP, true);
    match level {
        Level::Look => vec![deny, grant(LOOK)],
        Level::Change => vec![deny, grant(LOOK | CHANGE)],
        Level::Drop => vec![grant(LOOK | CHANGE | DROP)],
    }
}
fn note(open: &[(PathBuf, Level)]) -> Result<()> {
    save(&journal(), &serde_json::to_vec(open)?)
}
fn open(folder: &Path, level: Level) -> Result<()> {
    let mut list = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if list.iter().any(|(p, l)| p == folder && *l == level) {
        return Ok(());
    }
    // Written down first: if Talking is closed now, the next start will clean up.
    list.retain(|(p, _)| p != folder);
    list.push((folder.to_owned(), level));
    note(&list)?;
    admit(folder, &Sid::agent()?, level)
        .with_context(|| format!("Не удалось открыть папку терминалу: {}", folder.display()))
}
/// Takes the folders of the finished task back.
pub fn close() {
    let mut list = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if list.is_empty() {
        return;
    }
    if let Ok(sid) = Sid::agent() {
        list.retain(|(p, _)| p.exists() && access(p, &sid, &[]).is_err())
    }
    let _ = note(&list);
}
/// What was left open when Talking was closed in the middle of a task.
pub fn sweep() {
    let left = fs::read(journal()).ok();
    if let Some(left) = left.and_then(|b| serde_json::from_slice(&b).ok()) {
        *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = left;
        close()
    }
}
/// What this command may do. Deleting is forbidden by the setting or allowed by
/// the user, once for a folder in a task. The words of the command do not matter:
/// without the permission Windows refuses, whatever is written there.
fn level(rt: &Runtime, folder: &Path, command: &str, drop: bool) -> Result<Level> {
    let options = rt.lock().options.clone();
    if options["no_edit"] == true {
        return Ok(Level::Look);
    }
    let known = {
        let d = rt.lock();
        let known = d.drops.iter().find(|(p, _)| p == folder);
        known.map(|(_, yes)| *yes)
    };
    if options["no_delete"] == true {
        ensure!(!drop, "Удаление и переименование запрещены в настройках");
        return Ok(Level::Change);
    }
    let yes = match known {
        Some(yes) => yes,
        None if !drop => false,
        None => {
            let yes = options["pause"] != true
                || rt.ask(
                    &format!(
                        "Разрешить терминалу агента удалять и переименовывать файлы в этой папке до конца задачи? Удалённое не попадёт в корзину\n{}\n{command}",
                        folder.display()
                    ),
                    None,
                    false,
                )? == "yes";
            rt.lock().drops.push((folder.to_owned(), yes));
            yes
        }
    };
    ensure!(
        yes || !drop,
        "Пользователь не разрешил удалять и переименовывать файлы в этой папке"
    );
    Ok(if yes { Level::Drop } else { Level::Change })
}
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .filter(|t| !t.starts_with("UNC"))
        .map_or(path.clone(), PathBuf::from)
}
fn inside(path: &Path, of: &Path) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    low(path).starts_with(low(of))
}
/// Folders such as .codex, .config and .ssh in the folder of any user: programs
/// keep their keys and sessions there.
fn hidden(text: &str) -> bool {
    let users = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let users = users.as_deref().and_then(Path::parent);
    let own = users.and_then(|u| {
        let users = u.to_string_lossy().to_lowercase();
        text.strip_prefix(users.trim_end_matches('\\'))?
            .strip_prefix('\\')?
            .split('\\')
            .nth(1)
    });
    own.is_some_and(|v| v.starts_with('.'))
}
/// A folder that may be given to the terminal: not a whole drive, not Windows and
/// not the places where programs keep passwords and sessions.
fn suitable(folder: &str) -> Result<PathBuf> {
    let path = plain(
        fs::canonicalize(folder.trim())
            .ok()
            .filter(|p| p.is_dir())
            .with_context(|| format!("Папки нет: {folder}"))?,
    );
    if inside(&path, &work()) {
        return Ok(path);
    }
    let text = path.to_string_lossy().to_lowercase();
    let mut own = text
        .split('\\')
        .skip(1)
        .filter(|v| !v.is_empty())
        .peekable();
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let system = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ];
    let closed = text.starts_with(r"\\")
        || own.peek().is_none()
        || own.any(|v| {
            matches!(
                v,
                "appdata" | ".ssh" | ".gnupg" | ".aws" | ".azure" | ".kube" | ".docker" | ".dsh"
            )
        })
        || hidden(&text)
        || system
            .iter()
            .filter_map(|k| var(k))
            .any(|p| inside(&path, &p))
        || var("USERPROFILE").is_some_and(|p| inside(&p, &path))
        || inside(&home(), &path);
    ensure!(
        !closed,
        "Эту папку терминалу дать нельзя, выбери папку точнее: {}",
        path.display()
    );
    Ok(path)
}
/// A desktop of its own, so the command can neither see nor press the user's windows.
fn stage() -> Result<()> {
    static DONE: Mutex<bool> = Mutex::new(false);
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if *done {
        return Ok(());
    }
    let agent = Sid::agent()?;
    let list = format!(
        "D:(A;;GA;;;{})(A;;GA;;;{})(A;;GA;;;SY)",
        agent.text()?,
        Sid::me()?.text()?
    );
    unsafe {
        let mut whole = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(list),
            SDDL_REVISION_1,
            &mut whole,
            None,
        )?;
        let rules = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: whole.0,
            bInheritHandle: false.into(),
        };
        let name = HSTRING::from(STAGE);
        // It lives as long as Talking does.
        CreateDesktopW(
            &name,
            None,
            None,
            Default::default(),
            GENERIC_ALL.0,
            Some(&rules),
        )?;
        LocalFree(Some(HLOCAL(whole.0)));
        let station = HANDLE(GetProcessWindowStation()?.0);
        let (mut old, mut new) = (std::ptr::null_mut(), std::ptr::null_mut());
        let what = DACL_SECURITY_INFORMATION;
        let mut whole = PSECURITY_DESCRIPTOR::default();
        GetSecurityInfo(
            station,
            SE_WINDOW_OBJECT,
            what,
            None,
            None,
            Some(&mut old),
            None,
            Some(&mut whole),
        )
        .ok()?;
        // Without the clipboard, the screen and the end of the session.
        let entry = agent.entry(SET_ACCESS, 0x20123, false);
        let made = SetEntriesInAclW(Some(&[entry]), Some(old), &mut new).ok();
        let set = made.and_then(|_| {
            SetSecurityInfo(station, SE_WINDOW_OBJECT, what, None, None, Some(new), None).ok()
        });
        LocalFree(Some(HLOCAL(whole.0)));
        if !new.is_null() {
            LocalFree(Some(HLOCAL(new.cast())));
        }
        set?;
    }
    *done = true;
    Ok(())
}
struct Held(HANDLE);
impl Drop for Held {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// The process of the terminal. Its end takes everything it has started with it.
struct Shell(Held);
impl Drop for Shell {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateProcess(self.0 .0, 1);
        }
    }
}
fn encoded(script: &str) -> String {
    let wide: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(wide)
}
/// Runs a command of PowerShell and returns what it has written and its exit code.
fn execute(
    password: &str,
    script: &str,
    folder: &Path,
    stop: &AtomicBool,
    secs: u64,
) -> Result<(String, u32)> {
    check(stop)?;
    stage()?;
    let whole = format!(
        "$ProgressPreference='SilentlyContinue'\n[Console]::OutputEncoding=[Text.Encoding]::UTF8\n$OutputEncoding=[Text.Encoding]::UTF8\n{script}"
    );
    let line = format!(
        "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand {}",
        encoded(&whole)
    );
    // The limit of Windows is 32767 signs.
    ensure!(line.len() < 32000, "Команда слишком длинная");
    let query = json!({"line":line,"folder":folder}).to_string();
    let exe = base().join("run").join("talking-bridge.exe");
    let (shell, mut out) = unsafe {
        let rules = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            bInheritHandle: true.into(),
            ..Default::default()
        };
        let (mut take, mut give) = (HANDLE::default(), HANDLE::default());
        let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
        CreatePipe(&mut take, &mut give, Some(&rules), 0)?;
        let (take, mut input) = (Held(take), fs::File::from_raw_handle(give.0));
        CreatePipe(&mut read, &mut write, Some(&rules), 0)?;
        let (write, out) = (Held(write), fs::File::from_raw_handle(read.0));
        for ours in [give, read] {
            SetHandleInformation(ours, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?
        }
        let mut desk: Vec<u16> = format!("WinSta0\\{STAGE}\0").encode_utf16().collect();
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desk.as_mut_ptr()),
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: take.0,
            hStdOutput: write.0,
            hStdError: write.0,
            ..Default::default()
        };
        let mut line: Vec<u16> = "talking-bridge.exe --sandbox\0".encode_utf16().collect();
        let mut new = PROCESS_INFORMATION::default();
        CreateProcessWithLogonW(
            &HSTRING::from(USER),
            &HSTRING::from("."),
            &HSTRING::from(password),
            LOGON_WITH_PROFILE,
            &HSTRING::from(exe.as_path()),
            Some(PWSTR(line.as_mut_ptr())),
            CREATE_NO_WINDOW,
            None,
            &HSTRING::from(work().as_path()),
            &start,
            &mut new,
        )
        .context("Терминал агента не запустился")?;
        let shell = Shell(Held(new.hProcess));
        let _ = CloseHandle(new.hThread);
        input.write_all(query.as_bytes())?;
        (shell, out)
    };
    let text = Arc::new(Mutex::new(vec![]));
    let reader = {
        let text = text.clone();
        thread::spawn(move || {
            let mut part = [0; 8192];
            while let Ok(n @ 1..) = out.read(&mut part) {
                let mut text = text.lock().unwrap();
                // A command that never ends must not take all the memory.
                if text.len() < 4_000_000 {
                    text.extend_from_slice(&part[..n])
                }
            }
        })
    };
    let begin = Instant::now();
    let mut late = false;
    while unsafe { WaitForSingleObject(shell.0 .0, 50) } == WAIT_TIMEOUT {
        check(stop)?;
        if begin.elapsed().as_secs() >= secs {
            late = true;
            break;
        }
    }
    let mut code = 0;
    unsafe { GetExitCodeProcess(shell.0 .0, &mut code)? }
    drop(shell);
    let _ = reader.join();
    let mut said = String::from_utf8_lossy(&text.lock().unwrap())
        .trim()
        .to_owned();
    if late {
        said += &format!("\n[остановлено: команда шла дольше {secs} с]")
    }
    Ok((said, code))
}
/// The beginning and the end of a long text: errors are usually at the end.
fn short(text: &str) -> String {
    const MOST: usize = 9000;
    let all: Vec<char> = text.chars().collect();
    if all.len() <= MOST {
        return text.to_owned();
    }
    let part = |c: &[char]| c.iter().collect::<String>();
    format!(
        "{}\n[… пропущено знаков: {} …]\n{}",
        part(&all[..MOST / 3]),
        all.len() - MOST,
        part(&all[all.len() - MOST * 2 / 3..])
    )
}
/// A step of the agent.
pub fn step(rt: &Runtime, a: &V) -> Result<V> {
    let (command, folder) = (s(a, "text").trim(), s(a, "folder").trim());
    ensure!(!command.is_empty(), "Пустая команда");
    let password = password()?;
    let folder = if folder.is_empty() {
        work()
    } else {
        suitable(folder)?
    };
    rt.approve(&format!(
        "Выполнить команду в терминале агента?\n{}\n{command}",
        folder.display()
    ))?;
    if !inside(&folder, &work()) {
        let level = level(rt, &folder, command, a["delete"] == true)?;
        open(&folder, level)?
    }
    let first: String = command
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(160)
        .collect();
    rt.note(format!("Терминал агента · {first}"));
    let (out, code) = execute(&password, command, &folder, &rt.stop, 180)?;
    Ok(json!({"folder":folder,"code":code,"output":short(&out)}))
}
/// Runs the script that needs an administrator. Windows asks the user itself.
/// Nothing has changed if it fails before `begun`.
fn elevate(head: &str, secret: &Path, begun: impl Fn()) -> Result<()> {
    let script = format!("{head}\n{}", include_str!("../sandbox.ps1"));
    let shell = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
        + r"\System32\WindowsPowerShell\v1.0\powershell.exe";
    let (verb, file) = (HSTRING::from("runas"), HSTRING::from(shell));
    let line = HSTRING::from(format!(
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand {}",
        encoded(&script)
    ));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: windows::core::PCWSTR(verb.as_ptr()),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: windows::core::PCWSTR(line.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let mut code = 1;
    unsafe {
        ShellExecuteExW(&mut info).context("Без согласия администратора терминал не настроить")?;
        let process = Held(info.hProcess);
        begun();
        ensure!(
            WaitForSingleObject(process.0, 180_000) == WAIT_OBJECT_0,
            "Настройка терминала не завершилась"
        );
        GetExitCodeProcess(process.0, &mut code)?
    }
    let log = PathBuf::from(format!("{}.log", secret.display()));
    let why = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_file(&log);
    ensure!(code == 0, "Терминал не настроен. {}", why.trim());
    Ok(())
}
fn quote(text: impl std::fmt::Display) -> String {
    format!("'{}'", text.to_string().replace('\'', "''"))
}
/// Creates the user, closes its network and checks that it all really works.
pub fn setup(rt: &Runtime) -> Result<V> {
    ensure!(!rt.lock().busy, "Talking занят");
    let secret = home().join("terminal-setup");
    let mut bytes = [0; 24];
    rand::fill(&mut bytes);
    // Windows wants signs of several kinds in a password.
    let password = format!(
        "Aa1!{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    save(&secret, password.as_bytes())?;
    let head = format!(
        "$remove=$false;$secret={};$bridge={};$owner={}",
        quote(secret.display()),
        quote(bridge().display()),
        quote(Sid::me()?.text()?)
    );
    // The password changes now. Until the consent of Windows the old one works,
    // so a refusal leaves the terminal as it was.
    let made = elevate(&head, &secret, || {
        let _ = fs::remove_file(sealed());
    });
    let _ = fs::remove_file(&secret);
    made?;
    examine(&password)?;
    save(&sealed(), &keys::protect(password.as_bytes(), true)?)?;
    rt.note("Терминал агента готов");
    Ok(json!({"ready":true}))
}
pub fn remove(rt: &Runtime) -> Result<V> {
    ensure!(!rt.lock().busy, "Talking занят");
    close();
    let secret = home().join("terminal-setup");
    elevate(
        &format!("$remove=$true;$secret={}", quote(secret.display())),
        &secret,
        || (),
    )?;
    let _ = fs::remove_file(sealed());
    Ok(json!({"ready":false}))
}
/// What must work in the terminal and what must not.
const RULES: [(&str, bool, &str); 9] = [
    ("user", true, "команды идут не от отдельного пользователя"),
    ("work", true, "не работает его собственная папка"),
    ("read", true, "не читает выданную папку"),
    ("change", true, "не меняет файлы в выданной папке"),
    ("add", true, "не добавляет файлы в выданную папку"),
    ("delete", false, "может удалять твои файлы"),
    ("secret", false, "видит чужие личные файлы"),
    ("outside", false, "пишет туда, куда его не пускали"),
    ("net", false, "может выходить в интернет"),
];
fn verdict(result: &V) -> Result<()> {
    let bad: Vec<_> = RULES
        .iter()
        .filter(|(k, good, _)| result[*k] != *good)
        .map(|(_, _, text)| tr(text))
        .collect();
    ensure!(
        bad.is_empty(),
        "Терминал не прошёл проверку и выключен: {}",
        bad.join(", ")
    );
    Ok(())
}
/// Tries all of this for real. The terminal is not used if anything is wrong.
fn examine(password: &str) -> Result<()> {
    let place = home().join("terminal-test");
    let _ = fs::remove_dir_all(&place);
    fs::create_dir_all(&place)?;
    let own = home().join("terminal-secret");
    let outside = root().join("terminal-test.tmp");
    fs::write(place.join("a.txt"), "1")?;
    fs::write(place.join("b.txt"), "1")?;
    fs::write(&own, "1")?;
    let script = format!(
        "$name='{USER}';$here={};$own={};$outside={}\n{}",
        quote(place.display()),
        quote(own.display()),
        quote(outside.display()),
        include_str!("../sandbox-test.ps1")
    );
    let result = (|| {
        let sid = Sid::agent()?;
        // The hardest case: a folder where every user of the computer may delete,
        // as in folders in the root of a drive.
        let all = Sid::of_all()?;
        access(&place, &all, &[all.entry(GRANT_ACCESS, 0x1301BF, true)])?;
        admit(&place, &sid, Level::Change)?;
        let never = AtomicBool::new(false);
        let (text, _) = execute(password, &script, &work(), &never, 60)?;
        let line = text.lines().rev().find(|l| l.starts_with('{'));
        let line = line.with_context(|| {
            let end: String = text.chars().take(400).collect();
            format!("Терминал агента не ответил. {end}")
        })?;
        verdict(&serde_json::from_str(line)?)
    })();
    let _ = fs::remove_dir_all(&place);
    let _ = fs::remove_file(&own);
    let _ = fs::remove_file(&outside);
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders() -> Result<()> {
        let place = tempfile::tempdir_in(r"C:\")?;
        let good = place.path().join("проект");
        fs::create_dir_all(good.join(".ssh"))?;
        assert_eq!(
            suitable(good.to_str().unwrap())?,
            plain(good.canonicalize()?)
        );
        for bad in [
            r"C:\".to_owned(),
            std::env::var("SystemRoot")?,
            std::env::var("USERPROFILE")?,
            home().display().to_string(),
            good.join(".ssh").display().to_string(),
            good.join("нет").display().to_string(),
            r"C:\Users".into(),
        ] {
            assert!(suitable(&bad).is_err(), "{bad}")
        }
        // Programs keep their keys in such folders of a user.
        let mine = std::env::var("USERPROFILE")?.to_lowercase();
        for (folder, closed) in [
            (r"\.codex", true),
            (r"\.config\app\deep", true),
            (r"\documents\.git", false),
            (r"\projects", false),
            ("", false),
        ] {
            assert_eq!(hidden(&format!("{mine}{folder}")), closed, "{folder}")
        }
        let other = Path::new(&mine).with_file_name("neighbour");
        assert!(hidden(&format!(r"{}\.claude", other.display())));
        assert!(!hidden(r"d:\work\.config"));
        Ok(())
    }
    #[test]
    fn strict() {
        let mut all = json!({});
        for (k, good, _) in RULES {
            all[k] = json!(good)
        }
        assert!(verdict(&all).is_ok());
        for (k, good, text) in RULES {
            let mut one = all.clone();
            one[k] = json!(!good);
            assert!(verdict(&one).unwrap_err().to_string().contains(&tr(text)));
            // No answer is not a pass.
            one[k] = V::Null;
            assert!(verdict(&one).is_err())
        }
        // Changing the rights themselves is never given.
        assert_eq!((LOOK | CHANGE | DROP) & (0x40000 | 0x80000), 0);
        assert_eq!((LOOK | CHANGE) & DROP, 0);
    }
    unsafe fn entries(list: *mut ACL, sid: &Sid) -> Vec<(u8, u32)> {
        let mut out = vec![];
        for i in 0..(*list).AceCount as u32 {
            let mut item = std::ptr::null_mut();
            GetAce(list, i, &mut item).unwrap();
            let ace = &*item.cast::<ACCESS_ALLOWED_ACE>();
            let who = PSID((&raw const ace.SidStart).cast_mut().cast());
            if EqualSid(who, sid.raw()).is_ok() {
                out.push((ace.Header.AceType, ace.Mask))
            }
        }
        out
    }
    #[test]
    fn lists() -> Result<()> {
        let (all, agent) = (Sid::of_all()?, Sid::me()?);
        // As in the root of a drive: every user may change and delete.
        let common = all.entry(GRANT_ACCESS, 0x1301BF, true);
        unsafe {
            let first = renew(std::ptr::null_mut(), &all, &[common])?;
            let with = renew(first, &agent, &admission(&agent, Level::Change))?;
            assert_eq!(entries(with, &agent), [(1, DROP), (0, LOOK | CHANGE)]);
            // The refusal stands before every permission.
            let mut top = std::ptr::null_mut();
            GetAce(with, 0, &mut top)?;
            assert_eq!((*top.cast::<ACCESS_ALLOWED_ACE>()).Header.AceType, 1);
            // The same again adds nothing, and only for reading takes the rest away.
            let less = renew(with, &agent, &admission(&agent, Level::Look))?;
            assert_eq!(entries(less, &agent), [(1, DROP), (0, LOOK)]);
            // The permission to delete leaves no refusal behind.
            let more = renew(less, &agent, &admission(&agent, Level::Drop))?;
            assert_eq!(entries(more, &agent), [(0, LOOK | CHANGE | DROP)]);
            let less = renew(more, &agent, &admission(&agent, Level::Change))?;
            assert_eq!(entries(less, &agent), [(1, DROP), (0, LOOK | CHANGE)]);
            forget(less, &agent)?;
            assert!(entries(less, &agent).is_empty());
            assert_eq!(entries(less, &all), [(0, 0x1301BF)]);
        }
        Ok(())
    }
}
