use egui::{ColorImage, Context, TextureHandle};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
};
#[derive(Clone)]
pub struct Photo {
    pub path: PathBuf,
    pub size: u64,
    pub band: String,
    pub person: String,
    pub kind: String,
    pub code: String,
    pub rarity: String,
    pub stage: usize,
    pub title: String,
    pub on: bool,
    pub extra: bool,
    pub key: String,
    pub picture_id: String,
    pub released: Option<time::Date>,
}
pub fn normalized(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_' | '・' | '　'))
        .map(|c| match c {
            '乐' | '樂' => '楽',
            '爱' => '愛',
            '灯' => '燈',
            '叶' => '葉',
            '丰' => '豊',
            '绫' => '綾',
            '兰' => '蘭',
            '亚' => '亜',
            '泽' => '沢',
            '仓' => '倉',
            '气' => '気',
            '团' => '団',
            '户' => '戸',
            '纱' => '紗',
            '园' => '園',
            '鸟' => '鳥',
            '宫' => '宮',
            '梦' => '夢',
            '种' => '種',
            '铃' | '鈴' => '鈴',
            '晓' => '暁',
            '鸣' => '鳴',
            '绘' => '絵',
            '训' => '訓',
            '后' => '後',
            '阶' => '階',
            '树' => '樹',
            '长' => '長',
            '岛' => '島',
            '桥' => '橋',
            '滨' => '浜',
            '广' => '広',
            '凛' => '凜',
            '穗' => '穂',
            '纪' => '紀',
            '茧' => '繭',
            '濑' => '瀬',
            '绿' => '緑',
            _ => c,
        })
        .collect()
}
pub fn labels(on: bool) -> [&'static str; 2] {
    if on {
        ["卡面", "快照"]
    } else {
        ["卡面", "Q 版小人"]
    }
}
pub fn bands(on: bool) -> &'static [&'static str] {
    if on {
        crate::sites::ON
    } else {
        crate::sites::BANDS
    }
}
pub fn name(b: &str) -> &str {
    b.split_once(". ").map_or(b, |x| x.1)
}
impl Photo {
    pub fn subject(&self) -> String {
        if self.person == "多人" {
            if let Some(tag) = self
                .path
                .file_stem()
                .and_then(|p| p.to_str())
                .and_then(|p| p.split(']').nth(2))
                .and_then(|v| v.strip_prefix('['))
            {
                return tag.to_owned();
            }
        }
        self.person.clone()
    }

    pub fn new(path: PathBuf, size: u64) -> Self {
        let parent = |n| {
            path.ancestors()
                .nth(n)
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let (band, person, dir) = (parent(3), parent(2), parent(1));
        let band = if band == "06. 合同" {
            "06. 跨团".into()
        } else {
            band
        };
        let person = if person == "集合" {
            "多人".into()
        } else {
            person
        };
        let extra = dir == "ちびキャラ" || dir == "スナップ";
        let on = dir == "カード" || dir == "スナップ";
        let kind = labels(on)[extra as usize].to_owned();
        let file = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut tail = file.as_ref();
        let mut tags = vec![];
        for _ in 0..3 {
            if let Some((tag, after)) = tail.strip_prefix('[').and_then(|s| s.split_once(']')) {
                tags.push(tag);
                tail = after
            } else {
                break;
            }
        }
        let code = tags.first().unwrap_or(&"").to_string();
        let rarity = if !on && extra {
            String::new()
        } else {
            tags.get(1)
                .filter(|x| on || x.starts_with('★'))
                .unwrap_or(&"")
                .to_string()
        };
        let stage = if on || extra {
            0
        } else if tail.contains("(特訓前)") {
            1
        } else if tail.contains("(特訓後)") {
            2
        } else {
            0
        };
        let title = if tail.trim().is_empty() {
            file.to_string()
        } else {
            tail.trim().to_owned()
        };
        let aliases = include_str!("people.txt")
            .lines()
            .find(|r| r.split_whitespace().next() == Some(person.as_str()))
            .unwrap_or_default();
        let key = normalized(&format!("{band} {person} {file} {aliases} {kind}"));
        // Preserve the pre-1.6.1 identifier for existing favorites.
        let id_kind = if on && !extra { "团员卡" } else { kind.as_str() };
        let picture_id = format!("{id_kind}/{}/{person}/{}", name(&band), parent(0));
        Self {
            picture_id,
            released: None,
            path,
            size,
            band,
            person,
            kind,
            code,
            rarity,
            stage,
            title,
            on,
            extra,
            key,
        }
    }
}
pub fn size(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if v < 1024. || unit == "TB" {
            return if v < 10. && unit != "B" {
                format!("{v:.2} {unit}")
            } else if unit == "B" {
                format!("{v:.0} B")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= 1024.
    }
    unreachable!()
}
#[derive(Clone)]
pub struct Pic {
    pub tex: TextureHandle,
    pub dims: [u32; 2],
}
type Key = (PathBuf, bool);
fn decode(path: &Path, big: bool) -> Option<(ColorImage, [u32; 2])> {
    let mut f = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10000);
    limits.max_image_height = Some(10000);
    limits.max_alloc = Some(160 << 20);
    f.limits(limits);
    let img = f.decode().ok()?;
    let dims = [img.width(), img.height()];
    let (w, h) = if big { (920, 880) } else { (420, 340) };
    let b = if img.width() > w || img.height() > h {
        img.thumbnail(w, h).into_rgba8()
    } else {
        img.into_rgba8()
    };
    Some((
        ColorImage::from_rgba_unmultiplied([b.width() as _, b.height() as _], b.as_raw()),
        dims,
    ))
}
// Only keep a bounded working set. Limit the queue to avoid decoding an entire library while scrolling.
pub struct Cache {
    tx: mpsc::Sender<Key>,
    rx: mpsc::Receiver<(Key, Option<Pic>)>,
    loaded: HashMap<Key, (u64, Option<Pic>)>,
    pending: HashSet<Key>,
    frame: u64,
}
impl Cache {
    pub fn new(ctx: &Context) -> Self {
        let (tx, rx) = mpsc::channel::<Key>();
        let q = Arc::new(Mutex::new(rx));
        let (ret, out) = mpsc::channel();
        for _ in 0..2 {
            let q = q.clone();
            let ret = ret.clone();
            let ctx = ctx.clone();
            thread::spawn(move || loop {
                let task = q.lock().unwrap().recv();
                let Ok(k) = task else { break };
                let pic = decode(&k.0, k.1).map(|(pixels, dims)| Pic {
                    tex: ctx.load_texture("gallery", pixels, Default::default()),
                    dims,
                });
                if ret.send((k, pic)).is_err() {
                    break;
                }
                ctx.request_repaint();
            });
        }
        Self {
            tx,
            rx: out,
            loaded: HashMap::new(),
            pending: HashSet::new(),
            frame: 0,
        }
    }
    pub fn begin(&mut self) {
        self.frame += 1;
        while let Ok((k, p)) = self.rx.try_recv() {
            self.pending.remove(&k);
            self.loaded.insert(k, (self.frame, p));
        }
        for (big, limit) in [(false, 112), (true, 5)] {
            let mut keys = self
                .loaded
                .iter()
                .filter(|(k, _)| k.1 == big)
                .map(|(k, v)| (v.0, k.clone()))
                .collect::<Vec<_>>();
            if keys.len() > limit {
                keys.sort_unstable_by_key(|k| k.0);
                let n = keys.len() - limit;
                for (age, k) in keys.into_iter().take(n) {
                    if age + 1 < self.frame {
                        self.loaded.remove(&k);
                    }
                }
            }
        }
    }
    pub fn get(&mut self, path: &Path, big: bool) -> Option<Pic> {
        let key = (path.to_owned(), big);
        if let Some((age, p)) = self.loaded.get_mut(&key) {
            *age = self.frame;
            return p.clone();
        }
        if self.pending.len() < if big { 14 } else { 12 } && self.pending.insert(key.clone()) {
            let _ = self.tx.send(key);
        }
        if big {
            self.loaded
                .get(&(path.to_owned(), false))
                .and_then(|(_, p)| p.clone())
        } else {
            None
        }
    }
    pub fn failed(&self, path: &Path, big: bool) -> bool {
        self.loaded
            .get(&(path.to_owned(), big))
            .is_some_and(|v| v.1.is_none())
    }
}
