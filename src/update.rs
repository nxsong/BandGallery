use crate::{
    archive::{config, now, read, write},
    Result,
};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO: &str = "nxsong/BandGallery";
pub const RELEASES: &str = "https://github.com/nxsong/BandGallery/releases/latest";
#[derive(Debug, Clone)]
pub struct Release {
    pub version: Version,
    pub notes: String,
    hash: String,
    pub len: u64,
}
impl Release {
    fn path(&self) -> String {
        format!(
            "/{REPO}/releases/download/v{}/BandGallery.exe",
            self.version
        )
    }
    fn verify(&self, bytes: &[u8]) -> Result<()> {
        if bytes.len() as u64 != self.len
            || !bytes.starts_with(b"MZ")
            || format!("sha256:{:x}", Sha256::digest(bytes)) != self.hash
        {
            return Err("更新文件校验失败，已拒绝保存".into());
        }
        Ok(())
    }
}
fn parse(bytes: &[u8]) -> Result<Option<Release>> {
    let data: serde_json::Value = serde_json::from_slice(bytes)?;
    if data["draft"] != false || data["prerelease"] != false {
        return Err("没有可用的正式版".into());
    }
    let tag = data["tag_name"]
        .as_str()
        .and_then(|x| x.strip_prefix('v'))
        .ok_or("无效版本号")?;
    let version = Version::parse(tag)?;
    if !version.pre.is_empty() || !version.build.is_empty() || version <= Version::parse(VERSION)? {
        return Ok(None);
    }
    let asset = data["assets"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|v| v["name"] == "BandGallery.exe" && v["state"] == "uploaded")
        })
        .ok_or("新版尚未提供 Windows 下载")?;
    let hash = asset["digest"]
        .as_str()
        .ok_or("缺少 SHA-256，无法安全下载")?;
    if !hash
        .strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err("校验信息无效".into());
    }
    let len = asset["size"]
        .as_u64()
        .filter(|s| (1..=67108864).contains(s))
        .ok_or("更新文件大小异常")?;
    let r = Release {
        version,
        notes: data["body"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(600)
            .collect(),
        hash: hash.to_lowercase(),
        len,
    };
    if asset["browser_download_url"] != format!("https://github.com{}", r.path()) {
        return Err("下载地址与指定仓库不符".into());
    }
    Ok(Some(r))
}
enum Outcome {
    Checked(Option<Release>),
    Saved(PathBuf),
}
#[cfg(windows)]
fn fetch(release: Option<Release>) -> Result<Outcome> {
    let mut net = crate::net::Client::new(false, Default::default());
    if let Some(r) = release {
        let bytes = net.github(&r.path(), true)?;
        r.verify(&bytes)?;
        let dir = config(true)?
            .with_file_name("Updates")
            .join(format!("v{}", r.version));
        let path = dir.join("BandGallery.exe");
        write(&path, &bytes, true)?;
        r.verify(&std::fs::read(&path)?)?;
        Ok(Outcome::Saved(dir))
    } else {
        let data = net.github(&format!("/repos/{REPO}/releases/latest"), false)?;
        Ok(Outcome::Checked(parse(&data)?))
    }
}
#[cfg(not(windows))]
fn fetch(_: Option<Release>) -> Result<Outcome> {
    Err("仅支持 Windows".into())
}
pub struct Updater {
    pub auto: bool,
    pub message: String,
    pub release: Option<Release>,
    pub folder: Option<PathBuf>,
    pub popup: bool,
    next: i64,
    rx: Option<Receiver<Result<Outcome>>>,
    manual: bool,
}
impl Updater {
    pub fn new() -> Self {
        let prefs = config(true)
            .and_then(|f| read(&f.with_file_name("updates.txt")))
            .unwrap_or_default();
        let mut fields = prefs.split_whitespace();
        let auto = fields.next() != Some("off");
        let next = fields
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
            .min(now() + 86400);
        Self {
            auto,
            next,
            message: "".into(),
            release: None,
            folder: None,
            popup: false,
            rx: None,
            manual: false,
        }
    }
    pub fn save(&self) -> Result<()> {
        write(
            &config(true)?.with_file_name("updates.txt"),
            format!("{} {}", if self.auto { "on" } else { "off" }, self.next).as_bytes(),
            true,
        )
    }
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn start(&mut self, ctx: &egui::Context, download: bool, manual: bool) {
        if self.busy() {
            return;
        }
        let release = if download {
            let Some(r) = self.release.clone() else {
                return;
            };
            Some(r)
        } else {
            None
        };
        self.manual = manual;
        self.message = if download {
            "正在下载并校验…"
        } else {
            "正在检查 GitHub… "
        }
        .into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch(release));
            ctx.request_repaint();
        });
    }
    pub fn tick(&mut self, ctx: &egui::Context, ready: bool) {
        if let Some(rx) = &self.rx {
            let outcome = match rx.try_recv() {
                Ok(v) => v,
                Err(TryRecvError::Empty) => return,
                Err(_) => Err("更新任务中断".into()),
            };
            self.rx = None;
            match outcome {
                Ok(Outcome::Checked(r)) => {
                    self.next = now() + 86400;
                    self.message = if let Some(v) = &r {
                        format!("发现新版本 v{}", v.version)
                    } else {
                        "已是最新版本".into()
                    };
                    if self.release.as_ref().map(|v| &v.version) != r.as_ref().map(|v| &v.version) {
                        self.folder = None;
                    }
                    self.release = r;
                    self.popup = self.release.is_some() && (self.manual || self.folder.is_none());
                }
                Ok(Outcome::Saved(dir)) => {
                    self.message = "SHA-256 校验通过，请打开目录并在退出后替换旧程序。".into();
                    self.folder = Some(dir);
                    self.popup = true;
                }
                Err(e) => {
                    self.next = now() + 3600;
                    self.message = format!("更新失败 · {e}");
                    self.popup = false;
                }
            }
            if let Err(e) = self.save() {
                self.message = format!("无法保存更新偏好 · {e}")
            }
        }
        if ready && self.auto && now() >= self.next && !self.popup {
            self.start(ctx, false, false)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(v: &str) -> serde_json::Value {
        serde_json::json!({"tag_name":format!("v{v}"),"draft":false,"prerelease":false,"body":"更新说明","assets":[{"name":"BandGallery.exe","size":4,"state":"uploaded","digest":format!("sha256:{:x}",Sha256::digest(b"MZ12")),"browser_download_url":format!("https://github.com/{REPO}/releases/download/v{v}/BandGallery.exe")}]})
    }
    #[test]
    fn update_version() {
        for ver in [VERSION, "0.9.0", "9.0.0-beta.1"] {
            assert!(parse(fixture(ver).to_string().as_bytes())
                .unwrap()
                .is_none())
        }
        let mut preview = fixture("99.1.0");
        preview["prerelease"] = true.into();
        assert!(parse(preview.to_string().as_bytes()).is_err());
    }
    #[test]
    fn update_integrity() {
        let mut v = fixture("99.1.0");
        let r = parse(v.to_string().as_bytes()).unwrap().unwrap();
        assert!(r.verify(b"MZ12").is_ok());
        assert!(r.verify(b"MZ13").is_err());
        assert!(r.verify(b"MZ").is_err());
        v["assets"][0]["browser_download_url"] = "https://example.com/file".into();
        assert!(parse(v.to_string().as_bytes()).is_err());
    }
}
