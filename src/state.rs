use crate::photos::Photo;
use crate::{archive::*, Result};
use egui::Context;
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::{atomic::Ordering, Arc, Mutex},
    thread,
    time::Duration,
};
pub type Library = Arc<Mutex<State>>;
pub struct State {
    pub mask: u64,
    pub start: i64,
    pub on: bool,
    pub root: PathBuf,
    pub hours: i64,
    pub last: i64,
    pub retry: i64,
    pub blocked: bool,
    pub running: bool,
    pub editing: bool,
    pub warn: bool,
    pub stop: Stop,
    pub note: String,
    pub pct: f32,
    pub rows: VecDeque<(String, String)>,
    pub stats: Stats,
    pub photos: Arc<Vec<Photo>>,
    pub traffic: u64,
    pub delta: usize,
    pub action: String,
    pub revision: u64,
}
impl State {
    pub fn new(on: bool) -> Self {
        let mut s = Self {
            mask: everyone(on),
            start: 0,
            on,
            root: default_dir(on),
            hours: 0,
            last: 0,
            retry: 0,
            blocked: false,
            running: false,
            editing: false,
            warn: false,
            stop: Stop::default(),
            note: "正在读取图库".into(),
            pct: 0.,
            rows: VecDeque::new(),
            stats: Stats::default(),
            photos: Default::default(),
            traffic: 0,
            delta: 0,
            action: String::new(),
            revision: 0,
        };
        let init = (|| -> Result<()> {
            let p = config(on)?;
            if p.try_exists()? {
                s.root = normalize(&read(&p)?)?
            }
            let (h, t) = schedule(&s.root, on)?;
            s.hours = h;
            s.last = t;
            Ok(())
        })();
        if let Err(e) = init {
            s.block(&format!("请重新设置目录 · {e}"))
        }
        s
    }
    pub fn block(&mut self, msg: &str) {
        self.warn = true;
        self.blocked = true;
        self.hours = 0;
        self.note = msg.to_owned();
        self.log(msg)
    }
    pub fn log(&mut self, msg: &str) {
        let t = clock();
        self.rows.push_front((
            format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second()),
            msg.into(),
        ));
        self.rows.truncate(220)
    }
    pub fn due(&self) -> i64 {
        self.retry
            .max(self.last.max(self.start) + self.hours * 3600)
    }
}
pub fn period(h: i64) -> String {
    match h {
        24 => "1 天",
        168 => "7 天",
        360 => "半个月",
        720 => "一个月",
        _ => "关闭",
    }
    .into()
}
pub enum Task {
    Load,
    Sync(bool),
    Pack,
    Dates,
    Single(PathBuf, PathBuf),
    Scope(u64),
    Selected(Vec<PathBuf>),
    Move(PathBuf, bool, PathBuf),
}
pub fn launch(lib: &Library, ctx: &Context, task: Task) {
    let (on, root, stop, h, mask) = {
        let mut s = lib.lock().unwrap();
        if s.running || s.editing || s.blocked && !matches!(task, Task::Move(..)) {
            return;
        }
        if s.mask == 0 && matches!(task, Task::Sync(_)) {
            s.note = "请先在设置中选择要下载的角色".into();
            return;
        }
        s.running = true;
        s.warn = false;
        s.pct = 0.;
        s.stop = Stop::default();
        let msg = match task {
            Task::Load => "读取本地图库",
            Task::Sync(false) => "检查更新",
            Task::Sync(true) => "全量复查",
            Task::Pack => "按团打包",
            Task::Dates => "补充发布日期",
            Task::Single(..) => "下载单张原图",
            Task::Scope(_) => "指定范围下载",
            Task::Selected(_) => "打包所选图片",
            Task::Move(_, true, _) => "复制图库",
            Task::Move(..) => "切换目录",
        };
        s.note = msg.into();
        s.action = msg.into();
        s.delta = 0;
        s.log(msg);
        (s.on, s.root.clone(), s.stop.clone(), s.hours, s.mask)
    };
    let lib = lib.clone();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let tell = |update| {
            let mut s = lib.lock().unwrap();
            match update {
                Progress::Info(msg) => s.log(&msg),
                Progress::Step(msg, n, t) => {
                    s.note = msg;
                    s.pct = n as f32 / t.max(1) as f32
                }
                Progress::Count(stat, path, len) => {
                    s.stats = stat;
                    Arc::make_mut(&mut s.photos).push(Photo::new(path, len));
                    s.delta += 1;
                    s.revision += 1;
                }
                Progress::Traffic(n) => {
                    s.traffic += n;
                    return;
                }
            }
            drop(s);
            ctx.request_repaint()
        };
        #[cfg(windows)]
        let mut client = crate::net::Client::new(on, stop.clone());
        #[cfg(windows)]
        let mut get = |url: &str| client.get(url, &tell);
        #[cfg(not(windows))]
        let mut get = |_: &str| Err("当前平台仅供测试".into());
        let mut job = Job {
            mask,
            root: root.clone(),
            on,
            stop: stop.clone(),
            tell: &tell,
            get: &mut get,
        };
        let result = (|| -> Result<String> {
            match &task {
                Task::Load => Ok("就绪".into()),
                Task::Sync(review) => {
                    let report = job.sync(*review)?;
                    let t = now();
                    set_schedule(&root, on, h, t)?;
                    let mut s = lib.lock().unwrap();
                    s.last = t;
                    s.retry = 0;
                    Ok(report)
                }
                Task::Pack => job.pack(),
                Task::Dates => job.dates(),
                Task::Single(path, dest) => job.download_one(path, dest),
                Task::Scope(mask) => {
                    job.mask = *mask;
                    job.sync(false)
                }
                Task::Selected(paths) => job.pack_selected(paths),
                Task::Move(dest, copy, other) => {
                    validate(dest, on, other, copy.then_some(root.as_path()))?;
                    prepare(dest, on)?;
                    if *copy {
                        job.copy(dest)?
                    }
                    check(&stop)?;
                    let (_, last) = schedule(dest, on)?;
                    let hours = h;
                    let probe = Job {
                        mask,
                        root: dest.clone(),
                        on,
                        stop: stop.clone(),
                        tell: &tell,
                        get: &mut |_: &str| Err("仅读取索引".into()),
                    };
                    probe.load()?;
                    set_schedule(dest, on, hours, last)?;
                    check(&stop)?;
                    write(
                        &config(on)?,
                        dest.to_str().ok_or("路径不是有效 Unicode")?.as_bytes(),
                        true,
                    )?;
                    job.root = dest.clone();
                    let mut s = lib.lock().unwrap();
                    s.root = dest.clone();
                    s.blocked = false;
                    s.last = last;
                    s.hours = hours;
                    s.retry = 0;
                    s.stats = Stats::default();
                    s.photos = Default::default();
                    s.revision += 1;
                    Ok(if *copy {
                        "已复制并切换目录，原件保留"
                    } else {
                        "已切换目录"
                    }
                    .into())
                }
            }
        })();
        job.stop = Stop::default();
        let scan = job.load().map(|i| (i.stats, i.entries));
        let mut s = lib.lock().unwrap();
        let outcome = match scan {
            Ok((stats, pics)) => {
                s.stats = stats;
                s.photos = Arc::new(pics);
                s.revision += 1;
                result
            }
            Err(e) => result.and(Err(e)),
        };
        s.running = false;
        match outcome {
            Ok(msg) => {
                s.note = msg;
                s.pct = if matches!(task, Task::Load) { 0. } else { 1. };
                s.warn = false
            }
            Err(e) => {
                s.note = e.to_string();
                s.warn = !stop.load(Ordering::Relaxed);
                if matches!(task, Task::Sync(_)) {
                    s.retry = now() + 3600 * h.max(1)
                }
            }
        }
        let msg = s.note.clone();
        s.log(&msg);
        drop(s);
        ctx.request_repaint();
    });
}
pub fn setup_file() -> Result<PathBuf> {
    Ok(config(true)?.with_file_name("scope-v1.txt"))
}
pub fn saved_scope() -> Option<([u64; 2], i64)> {
    let text = read(&setup_file().ok()?).ok()?;
    let mut v = text.split_whitespace();
    let a = v.next()?.parse::<u64>().ok()?;
    let b = v.next()?.parse::<u64>().ok()?;
    let start = v.next()?.parse::<i64>().ok()?;
    if a > everyone(true) || b > everyone(false) || !(1..=253402300799).contains(&start) {
        return None;
    }
    Some(([a, b], start))
}
pub fn init(ctx: &Context) -> [Library; 2] {
    let mut a = State::new(true);
    let mut b = State::new(false);
    if let Err(e) = validate(&a.root, true, &b.root, None) {
        a.block(&e.to_string())
    }
    if let Err(e) = validate(&b.root, false, &a.root, None) {
        b.block(&e.to_string())
    }
    if let Some(([on, old], start)) = saved_scope() {
        a.mask = on;
        b.mask = old;
        a.start = start;
        b.start = start
    } else {
        a.editing = true;
        b.editing = true;
    }
    let libs = [Arc::new(Mutex::new(a)), Arc::new(Mutex::new(b))];
    for l in &libs {
        launch(l, ctx, Task::Load);
        // Timers keep running even if the OS suspends repainting a hidden window.
        let weak = Arc::downgrade(l);
        let ctx = ctx.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(5));
            let Some(lib) = weak.upgrade() else { break };
            let due = {
                let s = lib.lock().unwrap();
                s.mask != 0
                    && !s.blocked
                    && !s.editing
                    && !s.running
                    && s.hours > 0
                    && now() >= s.due()
            };
            if due {
                launch(&lib, &ctx, Task::Sync(false))
            }
        });
    }
    libs
}
pub fn folder(p: &std::path::Path) -> Result<()> {
    fs::create_dir_all(p)?;
    crate::windows::open(p)
}
