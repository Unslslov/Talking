//! The inner half of the agent's terminal. It already runs as a separate user of
//! Windows and takes more rights away before it starts the command: writing works
//! only where this very user has been let in by name, not where "all users" may
//! write. See sandbox.rs for the outer half.
use anyhow::{ensure, Context, Result};
use serde_json::Value as V;
use std::io::Read;
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::*,
        System::{Console::*, JobObjects::*, Threading::*},
    },
};
/// The answer of Windows about a token. The memory is aligned for any structure.
unsafe fn about(token: HANDLE, what: TOKEN_INFORMATION_CLASS) -> Result<Vec<u64>> {
    let mut size = 0;
    let _ = GetTokenInformation(token, what, None, 0, &mut size);
    ensure!(size > 0, "Token");
    let mut data = vec![0u64; size as usize / 8 + 1];
    let to = Some(data.as_mut_ptr().cast());
    GetTokenInformation(token, what, to, size, &mut size)?;
    Ok(data)
}
unsafe fn weaken() -> Result<HANDLE> {
    let mut own = HANDLE::default();
    let need = TOKEN_DUPLICATE
        | TOKEN_ASSIGN_PRIMARY
        | TOKEN_QUERY
        | TOKEN_ADJUST_DEFAULT
        | TOKEN_ADJUST_SESSIONID;
    OpenProcessToken(GetCurrentProcess(), need, &mut own)?;
    let user = about(own, TokenUser)?;
    let user = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
    let logon = about(own, TokenLogonSid)?;
    let logon = &*logon.as_ptr().cast::<TOKEN_GROUPS>();
    ensure!(logon.GroupCount > 0, "Logon");
    let mut world = [0u64; 9];
    let mut size = size_of_val(&world) as u32;
    let world = PSID(world.as_mut_ptr().cast());
    CreateWellKnownSid(WinWorldSid, None, Some(world), &mut size)?;
    let only = [user, logon.Groups[0].Sid, world].map(|sid| SID_AND_ATTRIBUTES {
        Sid: sid,
        Attributes: 0,
    });
    let mut weak = HANDLE::default();
    let flags = DISABLE_MAX_PRIVILEGE | LUA_TOKEN | WRITE_RESTRICTED;
    CreateRestrictedToken(own, flags, None, None, Some(&only), &mut weak)?;
    Ok(weak)
}
/// Everything the command starts ends with it and cannot touch other windows or
/// the clipboard.
unsafe fn cage() -> Result<HANDLE> {
    let job = CreateJobObjectW(None, None)?;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    limits.BasicLimitInformation.ActiveProcessLimit = 200;
    SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        (&raw const limits).cast(),
        size_of_val(&limits) as u32,
    )?;
    let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_EXITWINDOWS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    };
    SetInformationJobObject(
        job,
        JobObjectBasicUIRestrictions,
        (&raw const ui).cast(),
        size_of_val(&ui) as u32,
    )?;
    Ok(job)
}
/// Reads the command from the input and returns its exit code.
pub fn run() -> Result<i32> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let q: V = serde_json::from_str(&text)?;
    let line = q["line"].as_str().context("line")?;
    let folder = q["folder"].as_str().context("folder")?;
    // Git refuses to work in a folder of another user without this.
    for (name, value) in [
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "safe.directory"),
        ("GIT_CONFIG_VALUE_0", "*"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ] {
        std::env::set_var(name, value)
    }
    let shell = std::env::var("SystemRoot").context("SystemRoot")?
        + r"\System32\WindowsPowerShell\v1.0\powershell.exe";
    unsafe {
        let token = weaken()?;
        let job = cage()?;
        let (out, err) = (
            GetStdHandle(STD_OUTPUT_HANDLE)?,
            GetStdHandle(STD_ERROR_HANDLE)?,
        );
        for h in [out, err] {
            SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?
        }
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdOutput: out,
            hStdError: err,
            ..Default::default()
        };
        let mut line: Vec<u16> = format!("powershell.exe {line}\0").encode_utf16().collect();
        let mut new = PROCESS_INFORMATION::default();
        CreateProcessAsUserW(
            Some(token),
            &HSTRING::from(shell),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_SUSPENDED | CREATE_NO_WINDOW,
            None,
            &HSTRING::from(folder),
            &start,
            &mut new,
        )?;
        // Nothing runs outside the job, not even for a moment.
        if let Err(e) = AssignProcessToJobObject(job, new.hProcess) {
            let _ = TerminateProcess(new.hProcess, 1);
            return Err(e.into());
        }
        ResumeThread(new.hThread);
        WaitForSingleObject(new.hProcess, INFINITE);
        let mut code = 0;
        GetExitCodeProcess(new.hProcess, &mut code)?;
        Ok(code as i32)
    }
}
