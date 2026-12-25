#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
mod archive;
mod install;
#[cfg(windows)]
mod net;
mod photos;
mod sites;
mod state;
mod ui;
mod update;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
fn main() {
    if let Err(e) = windows::run().and_then(|_| install::finish()) {
        windows::alert(&format!("启动失败 · {e}"))
    }
}
#[cfg(not(windows))]
mod windows {
    pub fn browse(_: isize) -> Option<std::path::PathBuf> {
        None
    }
    pub fn hide(_: isize) -> bool {
        true
    }
    pub fn take_exit() -> bool {
        false
    }
    pub fn open(_: &std::path::Path) -> super::Result<()> {
        Ok(())
    }
}
#[cfg(not(windows))]
fn main() {
    println!("Windows x64 desktop app. Run cargo test on this host.")
}
#[cfg(test)]
mod tests;
