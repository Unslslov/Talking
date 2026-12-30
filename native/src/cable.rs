//! Optional VB-Audio driver. Only the pinned, unmodified vendor package is accepted.
use super::*;
use cpal::traits::{DeviceTrait, HostTrait};
use sha2::{Digest, Sha256};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::CloseHandle,
        System::Registry::*,
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const INPUT: &str = "CABLE Input (VB-Audio Virtual Cable)";
pub const OUTPUT: &str = "CABLE Output (VB-Audio Virtual Cable)";
const HASH: &str = "bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90";
static BUSY: Mutex<()> = Mutex::new(());

fn package() -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("VBCABLE_Driver_Pack46.zip"))
}
fn extract(bytes: &[u8]) -> Result<tempfile::TempDir> {
    ensure!(
        format!("{:x}", Sha256::digest(bytes)) == HASH,
        "VB-CABLE checksum mismatch"
    );
    let dir = tempfile::tempdir()?;
    install::each(bytes, &mut |name, body| {
        ensure!(
            !name.contains(['\\', '/', ':']) && !matches!(name, "." | ".."),
            "Invalid driver package"
        );
        let mut f = fs::File::create_new(dir.path().join(name))?;
        std::io::copy(body, &mut f)?;
        Ok(())
    })?;
    ensure!(
        dir.path().join("VBCABLE_Setup_x64.exe").is_file(),
        "Missing setup"
    );
    Ok(dir)
}
fn reg(key: windows::core::PCWSTR, name: windows::core::PCWSTR) -> Option<u32> {
    let mut n = 0u32;
    let mut size = 4;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut n as *mut u32).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(n)
}
fn boot() -> Option<u32> {
    reg(w!("SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management\\PrefetchParameters"),w!("BootId"))
}
fn marker() -> PathBuf {
    home().join("vb-cable-install.json")
}
pub fn status() -> Result<V> {
    let host = cpal::default_host();
    let mic = host.default_input_device().and_then(|d| d.name().ok());
    let speakers = host.default_output_device().and_then(|d| d.name().ok());
    let capture = host
        .input_devices()?
        .any(|d| d.name().ok().as_deref() == Some(OUTPUT));
    let render = duplex::outputs()?
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d == INPUT);
    let installed = render
        || capture
        || reg(
            w!("SYSTEM\\CurrentControlSet\\Services\\VBAudioVACMME"),
            w!("Start"),
        )
        .is_some();
    let old: V = fs::read(marker())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let defaults = json!([mic, speakers]);
    let changed = old["defaults"].is_array() && old["defaults"] != defaults;
    let unsafe_default = defaults.as_array().unwrap().iter().any(|v| {
        v.as_str()
            .is_some_and(|s| s.contains("VB-Audio Virtual Cable"))
    });
    Ok(
        json!({"installed":installed,"ready":capture&&render,"bundled":package()?.is_file(),
        "restart":installed && old["boot"].is_number() && old["boot"]==json!(boot()),
        "defaults":defaults,"previous":old["defaults"],"changed":changed,"unsafeDefault":unsafe_default}),
    )
}
pub fn setup() -> Result<V> {
    let _guard = BUSY
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Setup already running"))?;
    let before = status()?;
    if before["installed"] == true {
        return Ok(before);
    }
    let dir = extract(&fs::read(package()?)?)?;
    let file = HSTRING::from(dir.path().join("VBCABLE_Setup_x64.exe").as_os_str());
    let cwd = HSTRING::from(dir.path().as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpDirectory: windows::core::PCWSTR(cwd.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let snapshot = json!({"boot":boot(),"defaults":before["defaults"]});
    unsafe {
        ShellExecuteExW(&mut info)?;
        ensure!(!info.hProcess.is_invalid(), "Installer did not start");
        WaitForSingleObject(info.hProcess, INFINITE);
        CloseHandle(info.hProcess)?;
    }
    let after = status()?;
    ensure!(
        after["installed"] == true,
        "VB-CABLE installation not detected"
    );
    save(&marker(), &serde_json::to_vec(&snapshot)?)?;
    status()
}
pub fn cli() -> i32 {
    match setup() {
        Ok(state) if state["unsafeDefault"] == true || state["changed"] == true => 2,
        Ok(_) => 0,
        Err(_) => 1,
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn rejects_modified_driver_before_extraction() {
        assert!(super::extract(b"invalid").is_err());
    }
    #[test]
    #[ignore = "requires an installed VB-CABLE"]
    fn installed_driver_is_ready() -> anyhow::Result<()> {
        let state = super::status()?;
        anyhow::ensure!(
            state["installed"] == true && state["ready"] == true && state["unsafeDefault"] == false,
            "Cable unavailable or selected as default"
        );
        Ok(())
    }
    #[test]
    #[ignore = "requires original vendor archive"]
    fn vendor_files() -> anyhow::Result<()> {
        let dir = super::extract(&std::fs::read(std::env::var("TALKING_CHECK_CABLE_ZIP")?)?)?;
        assert_eq!(dir.path().read_dir()?.count(), 31);
        Ok(())
    }
}
