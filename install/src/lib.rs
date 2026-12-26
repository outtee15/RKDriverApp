//! Puts RK Driver on this PC for the current user, and takes it off again.
//! Needs no administrator rights: everything lives in the user's own folders.
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, PostMessageW, RegisterWindowMessageW,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR};

pub const EXE: &str = "rk-driver.exe";
pub const SITE: &str = "https://github.com/outtee15/rk-driver-unofficial";
const LINK: &str = "RK Driver.lnk";
const WINDOWS: &str = r"Software\Microsoft\Windows\CurrentVersion";
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RKDriverUnofficial";

/// Window class of the copy in the system tray, and the message that ends it.
pub const TRAY_CLASS: &str = "RKDriverUnofficialTray";
pub const TRAY_STOP: &str = "RKDriverUnofficialTrayStop";

fn tray() -> Option<HWND> {
    // SAFETY: the string outlives the call.
    unsafe { FindWindowW(&HSTRING::from(TRAY_CLASS), None).ok() }
}

pub fn tray_runs() -> bool {
    tray().is_some()
}

/// Ends the copy in the system tray and waits until it is gone. Says whether there was one.
pub fn stop_tray() -> bool {
    let Some(window) = tray() else { return false };
    // SAFETY: the process handle is closed once; posting to a window that went away just fails.
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, id);
        let _ = PostMessageW(Some(window), RegisterWindowMessageW(&HSTRING::from(TRAY_STOP)), WPARAM(0), LPARAM(0));
        if let Ok(p) = process {
            WaitForSingleObject(p, 4000);
            let _ = CloseHandle(p);
        } else {
            // One that runs as administrator cannot be watched, only seen to be gone.
            for _ in 0..80 {
                if tray().is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
    true
}

/// The folders used, and the registry key for "Installed apps".
pub struct Places {
    pub dir: PathBuf,
    pub programs: PathBuf,
    pub desktop: PathBuf,
    pub key: String,
    /// Where Windows keeps what starts with it; see [`Startup`].
    pub windows: String,
}

fn folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: the returned string is copied, then freed as documented.
    unsafe {
        let p: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let text = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(text?.into())
    }
}

impl Places {
    pub fn of_user() -> Result<Self> {
        Ok(Places {
            dir: folder(&FOLDERID_LocalAppData)?.join("Programs").join("RK Driver"),
            programs: folder(&FOLDERID_Programs)?,
            desktop: folder(&FOLDERID_Desktop)?,
            key: KEY.into(),
            windows: WINDOWS.into(),
        })
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE)
    }

    pub fn start_link(&self) -> PathBuf {
        self.programs.join(LINK)
    }

    pub fn desktop_link(&self) -> PathBuf {
        self.desktop.join(LINK)
    }

    pub fn installed(&self) -> bool {
        self.exe().is_file()
    }

    /// Installs or updates. An existing desktop shortcut is never taken away.
    pub fn install(&self, app: &[u8], version: &str, desktop: bool) -> Result<()> {
        std::fs::create_dir_all(&self.dir).with_context(|| format!("Could not create {}", self.dir.display()))?;
        let new = self.dir.join("rk-driver.new");
        std::fs::write(&new, app).with_context(|| format!("Could not write to {}", self.dir.display()))?;
        if let Err(e) = replace(&new, &self.exe()) {
            let _ = std::fs::remove_file(&new);
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                bail!("RK Driver is open. Close it, then try again.");
            }
            return Err(e).context("Could not replace the old version");
        }
        std::fs::create_dir_all(&self.programs)?;
        write_link(&self.start_link(), &self.exe()).context("Could not add RK Driver to the Start menu")?;
        if desktop {
            write_link(&self.desktop_link(), &self.exe()).context("Could not add the desktop shortcut")?;
        }
        self.register(version, app.len()).context("Could not add RK Driver to Installed apps")
    }

    fn register(&self, version: &str, size: usize) -> Result<()> {
        let exe = self.exe().display().to_string();
        for (name, value) in [
            ("DisplayName", "RK Driver (unofficial)".to_string()),
            ("DisplayVersion", version.into()),
            ("Publisher", "outtee15".into()),
            ("DisplayIcon", exe.clone()),
            ("InstallLocation", self.dir.display().to_string()),
            ("UninstallString", format!("\"{exe}\" --uninstall")),
            ("QuietUninstallString", format!("\"{exe}\" --uninstall --quiet")),
            ("URLInfoAbout", SITE.into()),
        ] {
            let text: Vec<u16> = value.encode_utf16().chain([0]).collect();
            self.set(name, REG_SZ, text.as_ptr().cast(), text.len() * 2)?;
        }
        for (name, value) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", (size / 1024) as u32)] {
            self.set(name, REG_DWORD, (&raw const value).cast(), 4)?;
        }
        Ok(())
    }

    fn set(&self, name: &str, kind: REG_VALUE_TYPE, data: *const core::ffi::c_void, len: usize) -> Result<()> {
        // SAFETY: `data` points to `len` readable bytes in both callers.
        let r = unsafe {
            let (key, name) = (HSTRING::from(&self.key), HSTRING::from(name));
            RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, kind.0, Some(data), len as u32)
        };
        Ok(r.ok()?)
    }

    /// Opens the Start menu's folder with the shortcut selected.
    pub fn reveal(&self) -> Result<()> {
        // SAFETY: the item list is freed once, after its last use.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut item = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(self.start_link().as_path()), None, &mut item, 0, None)?;
            let r = SHOpenFolderAndSelectItems(item, None, 0);
            CoTaskMemFree(Some(item.cast()));
            Ok(r?)
        }
    }

    /// Removes the app. Runs from the installed exe itself, which Windows lets us
    /// move but not delete, so the last file goes away through the temp folder.
    /// Macros and settings in %APPDATA% are the user's and stay.
    pub fn uninstall(&self) -> Result<()> {
        let exe = self.exe();
        for link in [self.start_link(), self.desktop_link()] {
            // A shortcut of the same name to something else is not ours.
            if link.exists() && read_link(&link).is_ok_and(|t| same(&t, &exe)) {
                std::fs::remove_file(&link).with_context(|| format!("Could not remove {}", link.display()))?;
            }
        }
        // Only if it starts this copy.
        let startup = Startup { windows: self.windows.clone(), exe: exe.clone() };
        if startup.state() != Starts::Off {
            startup.set(false)?;
        }
        let aside = std::env::temp_dir().join(format!("rk-driver-removed-{}.exe", std::process::id()));
        if std::fs::remove_file(&exe).is_err() && exe.exists() {
            std::fs::rename(&exe, &aside).context("Could not remove the app")?;
            delete_soon(&aside);
        }
        // Only an empty folder goes; anything else in it was not put there by setup.
        let _ = std::fs::remove_dir(&self.dir);
        // SAFETY: plain call with a valid string.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.key)).ok()? };
        Ok(())
    }
}

/// Whether the app starts when the user signs in to Windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Starts {
    Off,
    On,
    /// On here, but switched off in the "Startup apps" of Windows, which has the last word.
    Blocked,
}

/// The entry for starting with Windows, for the current user only.
pub struct Startup {
    /// Registry key, a parameter so that tests stay away from the real one.
    pub windows: String,
    pub exe: PathBuf,
}

const ENTRY: &str = "RKDriverUnofficial";
/// Tells the app that Windows started it.
pub const STARTUP_ARG: &str = "--startup";

impl Startup {
    pub fn of_user() -> Result<Self> {
        Ok(Startup { windows: WINDOWS.into(), exe: std::env::current_exe()? })
    }

    fn run_key(&self) -> HSTRING {
        HSTRING::from(format!(r"{}\Run", self.windows))
    }

    fn command(&self) -> String {
        format!("\"{}\" {STARTUP_ARG}", self.exe.display())
    }

    pub fn state(&self) -> Starts {
        let mut text = [0u16; 1024];
        let mut size = size_of_val(&text) as u32;
        let name = HSTRING::from(ENTRY);
        // SAFETY: the buffer's size in bytes is passed along with it.
        let r = unsafe {
            let out = Some(text.as_mut_ptr().cast());
            RegGetValueW(HKEY_CURRENT_USER, &self.run_key(), &name, RRF_RT_REG_SZ, None, out, Some(&mut size))
        };
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        // An entry for a copy elsewhere is not this one's.
        if r.is_err() || !String::from_utf16_lossy(&text[..end]).eq_ignore_ascii_case(&self.command()) {
            return Starts::Off;
        }
        let approved = HSTRING::from(format!(r"{}\Explorer\StartupApproved\Run", self.windows));
        let mut data = [0u8; 64];
        let mut size = data.len() as u32;
        // SAFETY: as above.
        let r = unsafe {
            let out = Some(data.as_mut_ptr().cast());
            RegGetValueW(HKEY_CURRENT_USER, &approved, &name, RRF_RT_REG_BINARY, None, out, Some(&mut size))
        };
        // Windows writes an odd first byte for entries the user switched off there.
        if r.is_ok() && data[0] & 1 == 1 { Starts::Blocked } else { Starts::On }
    }

    pub fn set(&self, on: bool) -> Result<()> {
        let (key, name) = (self.run_key(), HSTRING::from(ENTRY));
        let text: Vec<u16> = self.command().encode_utf16().chain([0]).collect();
        // SAFETY: the text outlives the call and its size in bytes is given.
        let r = unsafe {
            if on {
                let data = Some(text.as_ptr().cast());
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, data, (text.len() * 2) as u32)
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name)
            }
        };
        if !on && r == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        r.ok().context("Could not change what starts with Windows")
    }
}

/// Windows keeps a program's file in use for a moment after the program has ended.
fn replace(new: &Path, old: &Path) -> std::io::Result<()> {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(4);
    loop {
        match std::fs::rename(new, old) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && std::time::Instant::now() < end => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

/// Deletes a file a few seconds after this program has ended.
fn delete_soon(file: &Path) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("cmd.exe")
        .raw_arg(format!("/D /C \"ping -n 4 127.0.0.1 >nul & del /q \"{}\"\"", file.display()))
        .current_dir(std::env::temp_dir())
        .creation_flags(NO_WINDOW)
        .spawn();
}

pub fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
    }
}

fn shell_link() -> Result<IShellLinkW> {
    // SAFETY: COM is started on this thread first; starting it twice is harmless.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        Ok(CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?)
    }
}

fn write_link(link: &Path, target: &Path) -> Result<()> {
    let l = shell_link()?;
    // SAFETY: all strings outlive the calls.
    unsafe {
        l.SetPath(&HSTRING::from(target))?;
        l.SetIconLocation(&HSTRING::from(target), 0)?;
        l.SetDescription(&HSTRING::from("Unofficial driver for Royal Kludge magnetic keyboards"))?;
        if let Some(dir) = target.parent() {
            l.SetWorkingDirectory(&HSTRING::from(dir))?;
        }
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)?;
        // Makes Explorer and the Start menu look again, also at the icon.
        let path = HSTRING::from(link);
        SHChangeNotify(SHCNE_CREATE, SHCNF_PATHW, Some(path.as_ptr().cast()), None);
        SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(path.as_ptr().cast()), None);
    }
    Ok(())
}

fn read_link(link: &Path) -> Result<PathBuf> {
    let l = shell_link()?;
    let mut buf = [0u16; 1024];
    // SAFETY: the buffer's length is passed along with it.
    unsafe {
        l.cast::<IPersistFile>()?.Load(PCWSTR(HSTRING::from(link).as_ptr()), STGM_READ)?;
        l.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Ok(String::from_utf16(&buf[..end])?.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_exists(p: &Places) -> bool {
        let mut size = 0;
        let (key, name) = (HSTRING::from(&p.key), HSTRING::from("DisplayName"));
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, None, Some(&mut size)).is_ok() }
    }

    fn places(name: &str) -> (PathBuf, Places) {
        let root = std::env::temp_dir().join(format!("rk install {name} {}", std::process::id()));
        std::fs::create_dir_all(root.join("desktop")).unwrap();
        let key = format!(r"Software\RKDriverTest-{name}-{}", std::process::id());
        let windows = format!(r"{key}-windows");
        let p =
            Places { dir: root.join("app"), programs: root.join("menu"), desktop: root.join("desktop"), key, windows };
        (root, p)
    }

    #[test]
    fn installs_updates_and_removes() {
        let (root, p) = places("cycle");
        p.install(b"one", "1", false).unwrap();
        assert!(p.installed() && key_exists(&p) && !p.desktop_link().exists());
        assert!(same(&read_link(&p.start_link()).unwrap(), &p.exe()));
        p.install(b"two", "2", true).unwrap();
        p.install(b"three", "3", false).unwrap();
        assert_eq!(std::fs::read(p.exe()).unwrap(), b"three");
        assert!(p.desktop_link().exists(), "an update keeps the desktop shortcut");
        p.uninstall().unwrap();
        assert!(!p.dir.exists() && !p.start_link().exists() && !p.desktop_link().exists() && !key_exists(&p));
        std::fs::remove_dir_all(root).unwrap();
    }

    fn forget(key: &str) {
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)).ok().unwrap() };
    }

    #[test]
    fn starts_with_windows_until_switched_off_or_removed() {
        let (root, p) = places("startup");
        p.install(b"app", "1", false).unwrap();
        let s = Startup { windows: p.windows.clone(), exe: p.exe() };
        s.set(false).unwrap();
        assert_eq!(s.state(), Starts::Off);
        s.set(true).unwrap();
        assert_eq!(s.state(), Starts::On);
        assert_eq!(s.command(), format!("\"{}\" --startup", p.exe().display()), "quoted, as the path has spaces");
        let other = Startup { windows: p.windows.clone(), exe: root.join("elsewhere.exe") };
        assert_eq!(other.state(), Starts::Off, "another copy's entry");
        // What Windows writes when the user switches it off, and on again, in Startup apps.
        for (first, state) in [(3u8, Starts::Blocked), (2, Starts::On), (3, Starts::Blocked)] {
            let data = [first, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
            let key = HSTRING::from(format!(r"{}\Explorer\StartupApproved\Run", p.windows));
            let r = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    &key,
                    &HSTRING::from(ENTRY),
                    REG_BINARY.0,
                    Some(data.as_ptr().cast()),
                    12,
                )
            };
            r.ok().unwrap();
            assert_eq!(s.state(), state);
        }
        p.uninstall().unwrap();
        assert_eq!(s.state(), Starts::Off, "gone with the app");
        forget(&p.windows);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The real registry entry of Windows. Leaves everything as it was.
    #[test]
    #[ignore = "changes what starts with Windows for a moment"]
    fn real_startup_entry() {
        let s = Startup::of_user().unwrap();
        assert_eq!(s.state(), Starts::Off);
        s.set(true).unwrap();
        let on = s.state();
        s.set(false).unwrap();
        assert_eq!((on, s.state()), (Starts::On, Starts::Off));
    }

    #[test]
    fn waits_for_a_program_that_is_just_ending() {
        let (root, p) = places("busy");
        let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32\\PING.EXE");
        p.install(&std::fs::read(ping).unwrap(), "1", false).unwrap();
        let run = |n: &str| {
            let quiet = std::process::Stdio::null();
            std::process::Command::new(p.exe()).args(["-n", n, "127.0.0.1"]).stdout(quiet).spawn().unwrap()
        };
        let mut short = run("2");
        p.install(b"new", "2", false).unwrap();
        assert_eq!(std::fs::read(p.exe()).unwrap(), b"new");
        short.wait().unwrap();
        p.uninstall().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn leaves_other_peoples_files_alone() {
        let (root, p) = places("others");
        p.install(b"app", "1", true).unwrap();
        let other = root.join("other.exe");
        std::fs::write(&other, "x").unwrap();
        write_link(&p.desktop_link(), &other).unwrap();
        std::fs::write(p.dir.join("notes.txt"), "mine").unwrap();
        p.uninstall().unwrap();
        assert!(p.desktop_link().exists() && p.dir.join("notes.txt").exists());
        assert!(!p.exe().exists() && !p.start_link().exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
