// Only replace this instance's own file. No external paths or commands are accepted.
use crate::{archive::write, update::Release, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[cfg(windows)]
use std::{
    process::Command,
    time::{Duration, Instant},
};
struct Swap {
    target: PathBuf,
    previous: PathBuf,
}
struct Restart {
    swap: Swap,
    restart: bool,
    rollback: bool,
}
static PENDING: OnceLock<Restart> = OnceLock::new();

#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

fn unique(target: &Path, suffix: &str) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    target.with_file_name(format!(".BandGallery-{}-{n}.{suffix}", std::process::id()))
}
impl Swap {
    fn replace(target: &Path, release: &Release, bytes: &[u8]) -> Result<Self> {
        release.verify(bytes)?;
        if !fs::symlink_metadata(target)?.is_file() {
            return Err("目标不是普通文件".into());
        }
        let stage = unique(target, "tmp");
        let previous = unique(target, "bak");
        write(&stage, bytes, false)?;
        let result = (|| -> Result<Self> {
            release.verify(&fs::read(&stage)?)?;
            move_new(target, &previous)?;
            if let Err(e) = move_new(&stage, target) {
                move_new(&previous, target)
                    .map_err(|err| format!("替换失败，请从 {} 恢复 · {err}", previous.display()))?;
                return Err(e.into());
            }
            let swap = Self {
                target: target.into(),
                previous,
            };
            if let Err(e) = (|| -> Result<()> { release.verify(&fs::read(target)?) })() {
                swap.restore()?;
                return Err(e);
            }
            Ok(swap)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&stage);
        }
        result
    }
    fn restore(&self) -> Result<()> {
        let failed = unique(&self.target, "failed");
        move_new(&self.target, &failed)?;
        if let Err(e) = move_new(&self.previous, &self.target) {
            let _ = move_new(&failed, &self.target);
            return Err(format!("请从 {} 恢复旧版 · {e}", self.previous.display()).into());
        }
        let _ = fs::remove_file(failed);
        Ok(())
    }
}
pub fn prepare(dir: &Path, release: &Release, restart: bool, rollback: bool) -> Result<()> {
    if PENDING.get().is_some() {
        return Err("已有更新待完成".into());
    }
    let target = std::env::current_exe()?;
    let bytes = fs::read(dir.join("BandGallery.exe"))?;
    let swap = Swap::replace(&target, release, &bytes)?;
    PENDING
        .set(Restart {
            swap,
            restart,
            rollback,
        })
        .map_err(|_| "已在更新中")?;
    Ok(())
}

#[cfg(windows)]
mod signal {
    use super::*;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        System::Threading::{
            CreateEventW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
        },
    };
    const KEY: &str = "BANDGALLERY_UPDATE_PARENT";
    fn wide(id: u32) -> Vec<u16> {
        format!("Local\\BandGallery-Ready-{id}")
            .encode_utf16()
            .chain(Some(0))
            .collect()
    }
    struct Event(HANDLE);
    impl Drop for Event {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    pub fn notify() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            if let Some(id) = std::env::var(KEY).ok().and_then(|v| v.parse::<u32>().ok()) {
                let ev = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(id).as_ptr()) };
                if !ev.is_null() {
                    unsafe {
                        SetEvent(ev);
                        CloseHandle(ev);
                    }
                }
            }
        });
    }
    pub fn launch(target: &Path) -> Result<()> {
        let id = std::process::id();
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, wide(id).as_ptr()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let event = Event(handle);
        let mut command = Command::new(target);
        #[cfg(test)]
        command.args(["--exact", "install::tests::signal_child"]);
        let mut child = command.env(KEY, id.to_string()).spawn()?;
        let start = Instant::now();
        loop {
            if unsafe { WaitForSingleObject(event.0, 100) } == WAIT_OBJECT_0 {
                return Ok(());
            }
            // Never replace a still-running child on a timeout.
            match child.try_wait() {
                Ok(Some(code)) => return Err(format!("新版启动失败 · {code}").into()),
                Err(_) => return Ok(()),
                _ => {}
            }
            if start.elapsed() > Duration::from_secs(60) {
                return Ok(());
            }
        }
    }
}
#[cfg(windows)]
pub use signal::notify;
#[cfg(windows)]
pub fn finish() -> Result<()> {
    let Some(plan) = PENDING.get() else {
        return Ok(());
    };
    if !plan.restart {
        return Ok(());
    }
    if let Err(e) = signal::launch(&plan.swap.target) {
        if !plan.rollback {
            return Err(format!("{e}。旧版备份位于 {}", plan.swap.previous.display()).into());
        }
        plan.swap.restore()?;
        Command::new(&plan.swap.target).spawn()?;
        return Err(format!("{e}，已恢复旧版。").into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::tests::mock_release;
    #[test]
    fn verify_swap_and_restore() -> Result<()> {
        let d = unique(&std::env::temp_dir().join("test"), "case");
        fs::create_dir(&d)?;
        let target = d.join("邦邦 图库.exe");
        fs::write(&target, b"original")?;
        let r = mock_release();
        assert!(Swap::replace(&target, &r, b"MZ13").is_err());
        assert_eq!(fs::read(&target)?, b"original");
        let swap = Swap::replace(&target, &r, b"MZ12")?;
        assert_eq!(fs::read(&target)?, b"MZ12");
        assert_eq!(fs::read(&swap.previous)?, b"original");
        swap.restore()?;
        assert_eq!(fs::read(&target)?, b"original");
        fs::remove_dir_all(d)?;
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn signal_child() {
        signal::notify();
    }
    #[cfg(windows)]
    #[test]
    fn restart_handshake() -> Result<()> {
        signal::launch(&std::env::current_exe()?)
    }
    #[cfg(windows)]
    #[test]
    fn running_windows_image() -> Result<()> {
        const MARK: &str = "BANDGALLERY_SWAP_TEST";
        let current = std::env::current_exe()?;
        if std::env::var_os(MARK).is_some() {
            // This branch is exercised only by a private copy of the test binary.
            assert_eq!(current.file_name().unwrap(), "sandbox-swap-test.exe");
            assert!(current.starts_with(std::env::temp_dir()));
            let swap = Swap::replace(&current, &mock_release(), b"MZ12")?;
            swap.restore()?;
            return Ok(());
        }
        let d = unique(&std::env::temp_dir().join("test"), "case");
        fs::create_dir(&d)?;
        let copy = d.join("sandbox-swap-test.exe");
        fs::copy(&current, &copy)?;
        let result = Command::new(&copy)
            .env(MARK, "1")
            .args(["--exact", "install::tests::running_windows_image"])
            .status()?;
        assert!(result.success());
        assert_eq!(fs::read(copy)?, fs::read(current)?);
        fs::remove_dir_all(d)?;
        Ok(())
    }
}
