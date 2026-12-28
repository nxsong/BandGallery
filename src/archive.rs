use crate::{sites::*, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{SystemTime, UNIX_EPOCH},
};
#[path = "dates.rs"]
mod dates;
pub const HOURS: [i64; 5] = [0, 24, 168, 360, 720];
pub fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}
pub fn clock() -> time::OffsetDateTime {
    time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc())
}
pub fn meta(on: bool) -> &'static str {
    if on {
        "_ON"
    } else {
        "_GARUPA"
    }
}
pub fn default_dir(on: bool) -> PathBuf {
    PathBuf::from(if on {
        r"E:\BanGDream\ON"
    } else {
        r"E:\BanGDream\GARUPA"
    })
}
pub fn config(on: bool) -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("缺少本地配置目录")?)
            .join("BandGallery")
            .join(format!("{}.path", meta(on))),
    )
}
pub fn read(p: &Path) -> Result<String> {
    match fs::read_to_string(p) {
        Ok(s) => Ok(s.trim_start_matches('\u{feff}').to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}
pub fn normalize(s: &str) -> Result<PathBuf> {
    let s = s.trim().trim_matches('"').trim();
    #[cfg(windows)]
    let s = s.replace('/', r"\");
    let p = PathBuf::from(&s);
    if !p.is_absolute()
        || p.file_name().is_none()
        || p.components().any(|x| x == std::path::Component::ParentDir)
    {
        return Err("请选择磁盘内的完整文件夹路径".into());
    }
    #[cfg(windows)]
    if s.starts_with(r"\\?\")
        || s.starts_with(r"\\.\")
        || s[2..].split('\\').any(|x| {
            x.ends_with(['.', ' '])
                || x.contains([':', '*', '?', '"', '<', '>', '|'])
                || x.chars().any(char::is_control)
        })
    {
        return Err("文件夹名称无效".into());
    }
    let p: PathBuf = p.components().collect();
    if matches!(
        p.file_name()
            .unwrap()
            .to_string_lossy()
            .to_uppercase()
            .as_str(),
        "_ON" | "_GARUPA"
    ) {
        return Err("请选择包含索引文件夹的上一级目录".into());
    }
    Ok(p)
}
pub fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}
pub fn validate(dest: &Path, on: bool, other: &Path, copy: Option<&Path>) -> Result<()> {
    if same(dest, other) || dest.join(meta(!on)).exists() {
        return Err("请为两款游戏分别选择不同的图库目录".into());
    }
    if let Some(src) = copy {
        if dest.ancestors().any(|a| same(a, src)) || src.ancestors().any(|a| same(a, dest)) {
            return Err("复制时请选择与原图库互相独立的目录".into());
        }
    }
    Ok(())
}
pub fn schedule(root: &Path, on: bool) -> Result<(i64, i64)> {
    let settings = read(&root.join(meta(on)).join("interval.txt"))?;
    if settings.is_empty() {
        return Ok((0, 0));
    }
    let mut it = settings.lines();
    let hours = it.next().unwrap().trim().parse()?;
    let ticks: i64 = it.next().ok_or("缺少更新时间")?.trim().parse()?;
    // Round legacy intervals up so an upgrade never increases polling frequency.
    let hours = match hours {
        1 | 3 | 6 | 12 => 24,
        72 => 168,
        336 => 360,
        h => h,
    };
    if !HOURS.contains(&hours) || !(0..=3155378975999999999).contains(&ticks) {
        return Err("自动检查设置异常".into());
    }
    Ok((hours, (ticks / 10_000_000 - 62135596800).max(0)))
}
pub fn set_schedule(root: &Path, on: bool, h: i64, last: i64) -> Result<()> {
    let ticks = if last == 0 {
        0
    } else {
        (last + 62135596800) * 10_000_000
    };
    write(
        &root.join(meta(on)).join("interval.txt"),
        format!("{h}\r\n{ticks}\r\n").as_bytes(),
        true,
    )
}
fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
fn ensure_safe(p: &Path) -> Result<()> {
    if p.as_os_str().is_empty() {
        return Ok(());
    }
    match fs::symlink_metadata(p) {
        Ok(m) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err(format!("请使用独立目录，发现重解析点 {}", p.display()).into());
                }
            }
            if m.is_symlink() {
                return Err(format!("跳过链接 {}", p.display()).into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
fn safe_child(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut file = root.to_path_buf();
    for part in rel.split(['\\', '/']) {
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || part.contains([':', '\0', '*', '?', '"', '<', '>', '|'])
            || part.chars().any(char::is_control)
        {
            return Err("索引包含无效路径".into());
        }
        file.push(part);
        ensure_safe(&file)?;
    }
    Ok(file)
}
fn staged(path: &Path, replace: bool, save: impl FnOnce(&Path, File) -> Result<()>) -> Result<()> {
    let parent = path.parent().ok_or("文件路径无效")?;
    ensure_safe(parent)?;
    fs::create_dir_all(parent)?;
    ensure_safe(path)?;
    let temp = parent.join(format!(".band-{}-{}.part", std::process::id(), stamp()));
    let file = File::create_new(&temp)?;
    let result = (|| {
        save(&temp, file)?;
        if !replace && path.try_exists()? {
            return Err(format!("文件已存在 {}", path.display()).into());
        }
        #[cfg(not(windows))]
        if !replace {
            fs::hard_link(&temp, path)?;
            return Ok(());
        }
        #[cfg(windows)]
        if !replace {
            use std::os::windows::ffi::OsStrExt;
            let wide = |p: &Path| {
                p.as_os_str()
                    .encode_wide()
                    .chain(Some(0))
                    .collect::<Vec<_>>()
            };
            if unsafe {
                windows_sys::Win32::Storage::FileSystem::MoveFileW(
                    wide(&temp).as_ptr(),
                    wide(path).as_ptr(),
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
            return Ok(());
        }
        fs::rename(&temp, path)?;
        Ok(())
    })();
    let _ = fs::remove_file(temp);
    result
}
pub fn write(p: &Path, b: &[u8], replace: bool) -> Result<()> {
    staged(p, replace, |_, mut f| {
        f.write_all(b)?;
        f.sync_all()?;
        Ok(())
    })
}
pub fn prepare(p: &Path, on: bool) -> Result<()> {
    let d = p.join(meta(on));
    ensure_safe(&d)?;
    fs::create_dir_all(&d)?;
    let probe = d.join(format!("{}.tmp", stamp()));
    write(&probe, b"x", false)?;
    fs::remove_file(probe)?;
    Ok(())
}
fn append(path: &Path, text: &str) -> Result<()> {
    ensure_safe(path)?;
    let mut f = OpenOptions::new().append(true).create(true).open(path)?;
    let prefix = if f.metadata()?.len() == 0 {
        "\u{feff}"
    } else {
        ""
    };
    f.write_all(format!("{prefix}{text}\r\n").as_bytes())?;
    Ok(())
}
fn hash_file(path: &Path) -> Result<String> {
    let mut sha = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut sha)?;
    Ok(format!("{:X}", sha.finalize()))
}
fn extension(b: &[u8], on: bool) -> Result<&'static str> {
    let n = b.len();
    if n > 32 && b.starts_with(b"\x89PNG\r\n\x1a\n") && &b[n - 8..n - 4] == b"IEND" {
        if on
            && (u32::from_be_bytes(b[16..20].try_into()?) <= 320
                || u32::from_be_bytes(b[20..24].try_into()?) <= 320)
        {
            return Err("返回的是缩略图".into());
        }
        return Ok("png");
    }
    if !on {
        if n > 100 && b.starts_with(&[255, 216]) && b.ends_with(&[255, 217]) {
            return Ok("jpg");
        }
        if n > 24
            && b.starts_with(b"RIFF")
            && &b[8..12] == b"WEBP"
            && u32::from_le_bytes(b[4..8].try_into()?) as usize + 8 == n
        {
            return Ok("webp");
        }
        if n > 20 && b.starts_with(b"GIF") && b.ends_with(b";") {
            return Ok("gif");
        }
    }
    Err("图片不完整或格式异常".into())
}
#[derive(Default, Clone, Debug)]
pub struct Stats {
    pub art: usize,
    pub other: usize,
    pub bytes: u64,
    pub recent: Vec<PathBuf>,
}
impl Stats {
    fn add(&mut self, file: PathBuf, len: u64) {
        let dir = file
            .parent()
            .and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy();
        if dir == "ちびキャラ" || dir == "スナップ" {
            self.other += 1
        } else {
            self.art += 1
        }
        if dir != "ちびキャラ" {
            self.recent.insert(0, file);
            self.recent.truncate(12)
        }
        self.bytes += len;
    }
}
#[derive(Default)]
pub struct Index {
    pub entries: Vec<crate::photos::Photo>,
    known: HashMap<String, String>,
    hashes: HashMap<String, String>,
    files: BTreeMap<String, u64>,
    records: HashMap<String, String>,
    missing: bool,
    pub stats: Stats,
}
pub type Stop = Arc<AtomicBool>;
pub fn check(c: &Stop) -> Result<()> {
    if c.load(Ordering::Relaxed) {
        Err("已暂停".into())
    } else {
        Ok(())
    }
}
pub enum Progress {
    Info(String),
    Step(String, usize, usize),
    Count(Stats, PathBuf, u64),
    Traffic(u64),
}
pub fn everyone(on: bool) -> u64 {
    (1u64 << if on { 25 } else { 40 }) - 1
}
pub struct Job<'a> {
    pub root: PathBuf,
    pub mask: u64,
    pub on: bool,
    pub stop: Stop,
    pub tell: &'a dyn Fn(Progress),
    pub get: &'a mut dyn FnMut(&str) -> Result<Vec<u8>>,
}
impl Job<'_> {
    pub fn dir(&self) -> PathBuf {
        self.root.join(meta(self.on))
    }
    fn db(&self) -> PathBuf {
        self.dir()
            .join(if self.on { "catalog.tsv" } else { "cards.tsv" })
    }
    pub fn load(&self) -> Result<Index> {
        let mut i = Index::default();
        ensure_safe(&self.dir())?;
        let mut latest = HashMap::new();
        // A repaired file can have multiple historical rows. Only its latest mapping is authoritative.
        for (line, row) in read(&self.dir().join("images.tsv"))?.lines().enumerate() {
            let a: Vec<_> = row.split('\t').collect();
            if a.len() != 4 {
                continue;
            }
            if let Ok(len) = a[2].parse::<u64>() {
                latest.insert(
                    a[0].to_owned(),
                    (line, a[1].to_owned(), len, a[3].replace('\\', "/")),
                );
            }
        }
        let mut rows = latest.into_iter().collect::<Vec<_>>();
        rows.sort_by_key(|(_, v)| v.0);
        for (url, (_, hash, len, rel)) in rows {
            check(&self.stop)?;
            if !((if self.on { ON } else { BANDS }).contains(&rel.split('/').next().unwrap())
                || self.on && rel.starts_with("06. 合同/"))
                || !matches!(
                    rel.rsplit('.').next().unwrap().to_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp"
                )
            {
                continue;
            }
            let path = safe_child(&self.root, &rel)?;
            if !path.metadata().is_ok_and(|m| m.is_file() && m.len() == len) {
                i.missing = true;
                continue;
            }
            if i.files.insert(rel.clone(), len).is_none() {
                i.entries.push(crate::photos::Photo::new(path.clone(), len));
                i.stats.add(path, len)
            }
            i.hashes.insert(hash, rel.clone());
            if self.on && url.contains("(zh-Hant).png") {
                i.known
                    .entry(url.replace("(zh-Hant).png", ".png"))
                    .or_insert_with(|| rel.clone());
            }
            i.known.insert(url, rel);
        }
        for row in read(&self.db())?.lines() {
            let v: Vec<_> = row.split('\t').collect();
            if v.len() >= 3 {
                i.records.insert(v[0].into(), row.into());
            }
        }
        if self.on {
            let names = read(&self.dir().join("titles-ja.tsv"))?;
            let map: HashMap<_, _> = names.lines().filter_map(|v| v.split_once('\t')).collect();
            for photo in &mut i.entries {
                if let Ok(id) = photo.code.parse::<u32>() {
                    let key = format!("{}{id}", if photo.extra { "S" } else { "M" });
                    if let Some(title) = map.get(key.as_str()) {
                        photo.title = title.to_string();
                        photo.key.push_str(&crate::photos::normalized(title));
                    }
                }
            }
        }
        dates::apply(self, &mut i.entries)?;
        Ok(i)
    }
    pub fn download_one(&mut self, source: &Path, dest: &Path) -> Result<String> {
        let index = self.load()?;
        let (url, _) = index
            .known
            .iter()
            .find(|(_, r)| self.root.join(r) == source)
            .ok_or("原图链接未找到")?;
        let file = source.file_name().ok_or("文件名无效")?;
        let path = dest.join(file);
        let hash = hash_file(source)?;
        if path.try_exists()? {
            return Err("目标文件已存在，请选择其他文件夹".into());
        }
        let bytes = (self.get)(url)?;
        check(&self.stop)?;
        extension(&bytes, self.on)?;
        if format!("{:X}", Sha256::digest(&bytes)) != hash {
            return Err("原图与归档版本不一致，已停止保存".into());
        }
        write(&path, &bytes, false)?;
        Ok(format!("原图已下载 · {}", path.display()))
    }
    pub fn pack_selected(&self, paths: &[PathBuf]) -> Result<String> {
        if paths.is_empty() {
            return Err("请先选择图片".into());
        }
        let dest = safe_child(&self.root, &format!("ZIP/所选图片-{}.zip", stamp()))?;
        staged(&dest, false, |_, file| {
            let mut z = zip::ZipWriter::new(file);
            for (n, path) in paths.iter().enumerate() {
                check(&self.stop)?;
                ensure_safe(path)?;
                let base = path.ancestors().nth(4).ok_or("图片路径无效")?;
                let rel = path
                    .strip_prefix(base)?
                    .to_str()
                    .ok_or("无法识别图片路径")?
                    .replace('\\', "/");
                if rel
                    .split('/')
                    .any(|s| matches!(s, "" | "." | "..") || s.contains(':'))
                {
                    return Err("图片路径无效".into());
                }
                let game = if matches!(
                    path.parent()
                        .and_then(Path::file_name)
                        .and_then(|s| s.to_str()),
                    Some("カード" | "スナップ")
                ) {
                    "交织的乐章"
                } else {
                    "少女乐团派对"
                };
                z.start_file(
                    format!("{game}/{rel}"),
                    zip::write::FileOptions::default()
                        .compression_method(zip::CompressionMethod::Stored)
                        .large_file(true),
                )?;
                std::io::copy(&mut File::open(path)?, &mut z)?;
                (self.tell)(Progress::Step("打包所选图片".into(), n + 1, paths.len()));
            }
            check(&self.stop)?;
            z.finish()?.sync_all()?;
            Ok(())
        })?;
        Ok(format!("已打包 {} 张 · {}", paths.len(), dest.display()))
    }
    pub fn pack(&self) -> Result<String> {
        let i = self.load()?;
        if i.files.is_empty() {
            return Ok("还没有已归档的图片".into());
        }
        let folder = clock().format(time::macros::format_description!(
            "[year][month][day]-[hour][minute][second]-[subsecond digits:3]"
        ))?;
        let dest = safe_child(&self.root, &format!("ZIP/{folder}"))?;
        let mut bands = BTreeMap::<&str, Vec<&str>>::new();
        for rel in i.files.keys() {
            bands
                .entry(if rel.starts_with("06. 合同/") {
                    "06. 跨团"
                } else {
                    rel.split('/').next().unwrap()
                })
                .or_default()
                .push(rel)
        }
        let mut count = 0;
        for (band, files) in &bands {
            staged(&dest.join(format!("{band}.zip")), false, |_, f| {
                let mut z = zip::ZipWriter::new(f);
                for rel in files {
                    check(&self.stop)?;
                    if count % 10 == 0 {
                        (self.tell)(Progress::Step(format!("打包 {band}"), count, i.files.len()))
                    }
                    z.start_file(
                        rel.replacen("06. 合同/", "06. 跨团/", 1)
                            .replacen("/集合/", "/多人/", 1),
                        zip::write::FileOptions::default()
                            .compression_method(zip::CompressionMethod::Stored),
                    )?;
                    std::io::copy(&mut File::open(self.root.join(rel))?, &mut z)?;
                    count += 1;
                }
                z.finish()?.sync_all()?;
                Ok(())
            })?;
        }
        Ok(format!(
            "已按团生成 {} 个 ZIP · {}",
            bands.len(),
            dest.display()
        ))
    }
    pub fn copy(&self, dest: &Path) -> Result<()> {
        let i = self.load()?;
        if i.files.is_empty() {
            return Err("当前没有可复制的图片，可取消勾选后切换目录".into());
        }
        let mut files: Vec<_> = i.files.into_keys().collect();
        for name in [
            "images.tsv",
            if self.on { "catalog.tsv" } else { "cards.tsv" },
            "titles-ja.tsv",
            "dates.tsv",
            "full.time",
            "card-list.json",
            "interval.txt",
        ] {
            if self.dir().join(name).is_file() {
                files.push(format!("{}/{name}", meta(self.on)))
            }
        }
        for (n, rel) in files.iter().enumerate() {
            check(&self.stop)?;
            let src = safe_child(&self.root, rel)?;
            let target = safe_child(dest, rel)?;
            if n % 10 == 0 {
                (self.tell)(Progress::Step(
                    format!("复制并校验 {}/{}", n + 1, files.len()),
                    n,
                    files.len(),
                ))
            }
            let hash = hash_file(&src)?;
            if target.try_exists()? {
                if hash_file(&target)? != hash {
                    return Err(format!("同名文件内容不同，保留原件 · {rel}").into());
                }
            } else {
                staged(&target, false, |tmp, mut f| {
                    std::io::copy(&mut File::open(src)?, &mut f)?;
                    f.sync_all()?;
                    drop(f);
                    if hash_file(tmp)? != hash {
                        return Err("复制校验失败".into());
                    }
                    Ok(())
                })?
            }
        }
        Ok(())
    }

    fn fetch(&mut self, url: &str) -> Result<String> {
        check(&self.stop)?;
        Ok(String::from_utf8((self.get)(url)?)?)
    }
    fn save(&mut self, i: &mut Index, url: &str, stem: &str) -> Result<()> {
        check(&self.stop)?;
        if i.known.contains_key(url) {
            return Ok(());
        }
        let b = (self.get)(url)?;
        check(&self.stop)?;
        let ext = extension(&b, self.on)?;
        let hash = format!("{:X}", Sha256::digest(&b));
        let len = b.len() as u64;
        let rel = if let Some(r) = i.hashes.get(&hash) {
            r.clone()
        } else {
            let mut rel = format!("{stem}.{ext}");
            let mut path = safe_child(&self.root, &rel)?;
            if path.try_exists()? && hash_file(&path)? != hash {
                rel = format!("{stem} [{}].{ext}", &hash[..10]);
                path = safe_child(&self.root, &rel)?
            }
            if !path.try_exists()? {
                write(&path, &b, false)?
            } else if hash_file(&path)? != hash {
                return Err("同名文件内容不同".into());
            }
            if i.files.insert(rel.clone(), len).is_none() {
                i.stats.add(path.clone(), len);
                (self.tell)(Progress::Count(i.stats.clone(), path, len))
            }
            i.hashes.insert(hash.clone(), rel.clone());
            rel
        };
        append(
            &self.dir().join("images.tsv"),
            &format!("{url}\t{hash}\t{len}\t{}", rel.replace('/', "\\")),
        )?;
        i.known.insert(url.into(), rel);
        Ok(())
    }
    fn card(&mut self, i: &mut Index, key: &str, page: &str, card: Option<&Card>) -> Result<()> {
        let html = self.fetch(page)?;
        let assets = if let Some(c) = card {
            vec![(original(c, &html)?, c.stem.clone())]
        } else {
            garupa(key.parse()?, page, &html)?
        };
        // A short GARUPA link can omit the character slug. Verify again before fetching images.
        if !self.on && self.mask != everyone(false) {
            let owner = assets[0].1.split('/').nth(1).unwrap_or("");
            if !(0..40).any(|n| self.mask & (1 << n) != 0 && owner == member(n)) {
                return Ok(());
            }
        }
        if let Some(d) = dates::detail(&html, self.on) {
            append(&self.dir().join("dates.tsv"), &format!("{key}\t{d}"))?;
        }
        let mut row = format!("{key}\t{page}");
        for (url, stem) in &assets {
            self.save(i, url, stem)?;
            row.push('\t');
            row.push_str(url)
        }
        if i.records.get(key) != Some(&row) {
            append(&self.db(), &row)?;
            i.records.insert(key.into(), row);
        }
        (self.tell)(Progress::Info(format!(
            "已归档 {} · {} 张",
            assets[0].1.rsplit('/').next().unwrap(),
            assets.len()
        )));
        Ok(())
    }
    pub fn sync(&mut self, review: bool) -> Result<String> {
        if self.mask == 0 {
            return Ok("未勾选角色，本轮未联网".into());
        }
        prepare(&self.root, self.on)?;
        let mut i = self.load()?;
        let old = i.files.len();
        let stamp = self.dir().join("full.time");
        let mut seen = HashSet::new();
        let (mut page, mut last, mut stale, mut failed, mut bad) = (1, 1, 0, 0, 0);
        let list = self.dir().join("card-list.json");
        // Keep links even for unselected members. Only a completed pagination pass creates a complete cache.
        let cached: Vec<(usize, String)> = if self.on || review {
            vec![]
        } else {
            serde_json::from_str(&read(&list)?).unwrap_or_default()
        };
        let complete = !cached.is_empty()
            && cached.iter().all(|(id, url)| {
                !url.chars().any(char::is_control)
                    && [
                        "https://bandori.party/card/",
                        "https://www.bandori.party/card/",
                    ]
                    .iter()
                    .any(|prefix| {
                        url.strip_prefix(prefix)
                            .is_some_and(|tail| tail.starts_with(&format!("{id}/")))
                    })
            });
        let known: HashSet<_> = cached.iter().map(|(id, _)| *id).collect();
        let mut directory = Vec::new();
        let mut listed = HashSet::new();
        let prior = if self.on {
            None
        } else {
            read(&stamp)?
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<u64>().ok())
        };
        let full = review
            || (!self.on
                && !complete
                && (i.missing || prior.is_none_or(|mask| self.mask & !mask != 0)));
        let mut shortened = false;
        let mut on_cards = vec![];
        if self.on {
            for (section, snap) in [("member", false), ("support", true)] {
                (self.tell)(Progress::Step(
                    if snap {
                        "读取快照图鉴"
                    } else {
                        "读取团员卡图鉴"
                    }
                    .into(),
                    0,
                    1,
                ));
                let html = self.fetch(&format!("{H}/intl/ja/{section}-cards/"))?;
                let items = catalog(&html, snap)?;
                (self.tell)(Progress::Info(format!(
                    "{} · {} 条",
                    if snap { "快照" } else { "团员卡" },
                    items.len()
                )));
                on_cards.extend(items)
            }
            let mut names = String::new();
            for c in &on_cards {
                if let Some((_, title)) = c.stem.split_once("] ") {
                    names.push_str(&format!("{}\t{}\r\n", c.key, title));
                }
            }
            write(&self.dir().join("titles-ja.tsv"), names.as_bytes(), true)?;
        } else {
            (self.tell)(Progress::Info(
                if full {
                    "扫描全部列表页"
                } else {
                    "检查最近更新"
                }
                .into(),
            ))
        }
        while page <= last {
            check(&self.stop)?;
            let mut rows = if self.on {
                std::mem::take(&mut on_cards)
            } else {
                let url = if page == 1 {
                    format!("{G}/cards/")
                } else {
                    format!("{G}/cards/?page={page}")
                };
                (self.tell)(Progress::Step(format!("读取第 {page} 页"), page - 1, last));
                let (end, mut items) = pages(&self.fetch(&url)?)?;
                if items.iter().all(|(id, _)| listed.contains(id)) {
                    return Err("返回重复页面，已停止".into());
                }
                if complete {
                    stale = if items.iter().all(|(id, _)| known.contains(id)) {
                        stale + 1
                    } else {
                        0
                    };
                    if stale >= 2 && page < last {
                        // Replay older links locally to repair missing files or expand the requested scope.
                        items.extend(cached.iter().cloned());
                        shortened = true;
                    }
                }
                directory.extend(items.iter().filter(|(id, _)| listed.insert(*id)).cloned());
                // Pin the first page count. A disabled last-page arrow may still link one page beyond it.
                if page == 1 {
                    if end < 2 {
                        return Err("未识别到分页".into());
                    }
                    last = end
                }
                items
                    .into_iter()
                    .map(|(id, page)| Card {
                        mask: u64::MAX,
                        key: id.to_string(),
                        page,
                        stem: String::new(),
                    })
                    .collect::<Vec<_>>()
            };
            let n = rows.len();
            let mut fresh = false;
            let before = seen.len();
            for (k, c) in rows.drain(..).enumerate() {
                check(&self.stop)?;
                if !seen.insert(c.key.clone()) {
                    continue;
                }
                if c.mask & self.mask == 0 {
                    continue;
                }
                if !review
                    && i.records
                        .get(&c.key)
                        .is_some_and(|row| row.split('\t').skip(2).all(|u| i.known.contains_key(u)))
                {
                    bad = 0;
                    continue;
                }
                // Most replayed links are already archived. Resolve the character only for work that remains.
                if !self.on
                    && self.mask != everyone(false)
                    && person(&c.page, "").is_ok_and(|n| self.mask & (1u64 << n) == 0)
                {
                    continue;
                }
                fresh = true;
                let (info, x, total) = if self.on {
                    (
                        format!("{}/{}   {}", k + 1, n, c.stem.rsplit('/').next().unwrap()),
                        k,
                        n,
                    )
                } else {
                    (
                        format!("第 {page}/{last} 页    卡片 #{}", c.key),
                        page - 1,
                        last,
                    )
                };
                (self.tell)(Progress::Step(info, x, total));
                match self.card(&mut i, &c.key, &c.page, self.on.then_some(&c)) {
                    Ok(()) => bad = 0,
                    Err(e) => {
                        check(&self.stop)?;
                        let err = e.to_string();
                        if err.starts_with("停止访问") {
                            return Err(e);
                        }
                        bad += 1;
                        failed += 1;
                        append(
                            &self.dir().join("errors.log"),
                            &format!("{} {} {err}", clock(), c.page),
                        )?;
                        (self.tell)(Progress::Info(format!("待复查 {} · {err}", c.key)));
                        if !self.on && !complete && stamp.try_exists()? {
                            fs::remove_file(&stamp)?
                        }
                        if bad >= 4 {
                            return Err("连续失败 4 次，已停止。请查看 errors.log".into());
                        }
                    }
                }
            }
            if seen.len() == before {
                return Err("返回重复页面，已停止".into());
            }
            if shortened {
                break;
            }
            if !complete && !full && !self.on {
                stale = if fresh { 0 } else { stale + 1 };
                if stale >= 2 && page < last {
                    shortened = true;
                    break;
                }
            }
            page += 1;
        }
        check(&self.stop)?;
        if !self.on && (complete || !shortened) {
            if cached != directory {
                write(&list, &serde_json::to_vec(&directory)?, true)?;
            }
        }
        if !self.on && (full || complete) && failed == 0 {
            write(
                &stamp,
                format!("{} {}", seen.len(), self.mask).as_bytes(),
                true,
            )?
        }
        let report = format!(
            "检查 {} 条，新增归档 {} 张",
            seen.len(),
            i.files.len() - old
        );
        if !self.on {
            (self.tell)(Progress::Info(format!(
                "本轮联网读取 {} 个列表页",
                page.min(last)
            )))
        }
        if failed > 0 {
            return Err(format!("{report}，待复查 {failed} 条").into());
        }
        Ok(report)
    }
}
