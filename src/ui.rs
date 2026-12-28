use crate::{archive::*, photos::*, state::*, windows};
use egui::{Color32 as C, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
#[path = "menus.rs"]
mod menus;
#[path = "palette.rs"]
mod palette;
#[path = "selection.rs"]
mod selection;
use selection::*;
const RED: C = C::from_rgb(223, 61, 85);
const WHITE: C = C::WHITE;
const BLUE: C = C::from_rgb(0, 103, 181);
fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn txt(ui: &Ui, x: f32, y: f32, s: &str, size: f32, c: C) {
    ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        s,
        FontId::proportional(size),
        c,
    );
}
fn line(ui: &mut Ui, rect: Rect, s: &str, size: f32, c: C, id: &str) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), FontId::proportional(size), c);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    if galley.elided {
        ui.interact(
            rect,
            ui.id().with((id, rect.left() as i32, rect.top() as i32)),
            Sense::hover(),
        )
        .on_hover_text(s);
    }
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.),
        galley,
        c,
    );
}
fn theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
        .join("Fonts");
    let mut n = 0;
    for file in [
        "msyh.ttc",
        "msyh.ttf",
        "msjh.ttc",
        "YuGothM.ttc",
        "meiryo.ttc",
        "simsun.ttc",
        #[cfg(not(windows))]
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ] {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            let name = format!("cjk{n}");
            let mut data = FontData::from_owned(bytes);
            if file.contains("NotoSansCJK") {
                data.index = 2
            }
            fonts.font_data.insert(name.clone(), data.into());
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .push(name);
            n += 1;
            if n == 3 {
                break;
            }
        }
    }
    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy)]
struct Ink {
    bg: C,
    base: C,
    panel: C,
    side: C,
    stroke: C,
    text: C,
    dim: C,
    button: C,
    accent: C,
    active: C,
    hover: C,
    well: C,
}
fn rgb(n: u32) -> C {
    C::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
impl Ink {
    fn new(mix: f32) -> Self {
        let take = |l, d| rgb(l).lerp_to_gamma(rgb(d), mix);
        Self {
            bg: take(0xeff4f8, 0x1c1e21),
            base: take(0xe8f2fc, 0x1d232a),
            panel: take(0xfcfcfd, 0x27282b),
            side: take(0xf6f9fc, 0x22252a),
            stroke: take(0xdce3ea, 0x373a40),
            text: take(0x171b22, 0xf5f6f8),
            dim: take(0x5e6979, 0xaeb8c7),
            button: BLUE,
            accent: take(0x006cb7, 0x62c6ff),
            active: take(0xe1effc, 0x233f53),
            hover: take(0xeaf0f6, 0x32353c),
            well: take(0xedf2f7, 0x191c20),
        }
    }
}
// Store one timestamp per surface, so rapid changes restart the same short transition.
fn arrival(ctx: &Context, id: Id, key: usize) -> f32 {
    let now = ctx.input(|i| i.time);
    let started = ctx.data_mut(|d| {
        let v = d.get_temp_mut_or_insert_with(id, || (key, now));
        if v.0 != key {
            *v = (key, now)
        }
        v.1
    });
    let t = ((now - started) / 0.20).clamp(0., 1.) as f32;
    if t < 1. {
        ctx.request_repaint()
    }
    1. - (1. - t).powi(3)
}
fn box_at(ui: &Ui, a: Rect, c: C, b: C) {
    ui.painter()
        .rect(a, 8, c, Stroke::new(1.0_f32, b), StrokeKind::Inside);
}
fn right_txt(ui: &Ui, x: f32, y: f32, s: &str, font: f32, c: C) {
    ui.painter().text(
        pos2(x, y),
        Align2::RIGHT_CENTER,
        s,
        FontId::proportional(font),
        c,
    );
}
fn center(ui: &Ui, a: Rect, s: &str, font: f32, c: C) {
    ui.painter().text(
        a.center(),
        Align2::CENTER_CENTER,
        s,
        FontId::proportional(font),
        c,
    );
}
fn rule(ui: &Ui, x: f32, y: f32, w: f32, h: f32, c: C) {
    ui.painter().rect_filled(r(x, y, w, h), 0, c);
}
fn icon(ui: &Ui, k: &str, m: Pos2, c: C) {
    let p = ui.painter();
    let st = Stroke::new(1.35_f32, c);
    let a = |x, y| m + vec2(x, y);
    let l = |x, y, u, v| {
        p.line_segment([a(x, y), a(u, v)], st);
    };
    let b = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(a(x, y), vec2(w, h)),
            1,
            st,
            StrokeKind::Middle,
        );
    };
    match k {
        "卡面" => {
            b(-7., -5.5, 14., 11.);
            p.circle_filled(a(-3.5, -2.), 1.3, c);
            l(-6., 4., -1., -0.5);
            l(-1., -0.5, 1., 1.);
            l(1., 1., 4., -2.);
            l(4., -2., 7., 1.);
        }
        "Q 版小人" => {
            p.circle_stroke(a(0., -2.), 5., st);
            p.circle_filled(a(-2., -2.), 0.85, c);
            p.circle_filled(a(2., -2.), 0.85, c);
            l(-2., 3., -4., 7.);
            l(2., 3., 4., 7.);
            l(-4., 7., 4., 7.);
            l(-2., 4., -6., 3.);
            l(2., 4., 6., 3.);
        }
        "团员卡" => {
            b(-5.5, -7., 11., 14.);
            p.circle_stroke(a(0., -2.), 2.1, st);
            l(-3., 4., -1.5, 2.);
            l(-1.5, 2., 1.5, 2.);
            l(1.5, 2., 3., 4.);
        }
        "快照" => {
            b(-7., -4., 14., 10.);
            p.circle_stroke(a(0., 1.), 3., st);
            l(-3., -4., -2., -6.);
            l(-2., -6., 2., -6.);
            l(2., -6., 3., -4.);
        }
        "search" => {
            p.circle_stroke(a(-1.6, -1.6), 5., st);
            l(2., 2., 7., 7.);
        }
        "grid" => {
            for i in [-6.5, 1.5] {
                for j in [-6.5, 1.5] {
                    b(i, j, 5., 5.)
                }
            }
        }
        "list" => {
            for y in [-5., 0., 5.] {
                l(-6., y, -5., y);
                l(-2., y, 7., y);
            }
        }
        "panel" => {
            b(-7., -6., 14., 12.);
            l(2., -6., 2., 6.)
        }
        "open" => {
            b(-6., -4., 10., 10.);
            p.rect_filled(
                Rect::from_min_size(a(-1., -6.), vec2(8., 7.)),
                0,
                ui.visuals().panel_fill,
            );
            l(-1., 1., 6., -6.);
            l(0., -6., 6., -6.);
            l(6., -6., 6., 0.);
        }
        "folder" => {
            p.add(Shape::closed_line(
                vec![
                    a(-7., -5.),
                    a(-2., -5.),
                    a(0., -3.),
                    a(7., -3.),
                    a(7., 5.),
                    a(-7., 5.),
                ],
                st,
            ));
            l(-7., -1., 7., -1.)
        }
        "image" => {
            b(-7., -6., 14., 12.);
            p.circle_stroke(a(3., -2.), 1.35, st);
            l(-7., 4., -2., -1.);
            l(-2., -1., 4., 5.);
        }
        "copy" => {
            b(-3., -3., 9., 10.);
            l(-6., 3., -6., -6.);
            l(-6., -6., 2., -6.)
        }
        "clock" => {
            p.circle_stroke(m, 6.6, st);
            l(0., -4., 0., 0.);
            l(0., 0., 3., 2.)
        }
        "more" => {
            for x in [-5., 0., 5.] {
                p.circle_filled(a(x, 0.), 1.2, c);
            }
        }
        "down" => {
            l(-4., -2., 0., 2.);
            l(0., 2., 4., -2.)
        }
        "next" => {
            l(-2., -4., 2., 0.);
            l(2., 0., -2., 4.)
        }
        "min" => l(-5., 0., 5., 0.),
        "max" => b(-5., -5., 10., 10.),
        "close" => {
            l(-5., -5., 5., 5.);
            l(-5., 5., 5., -5.)
        }
        "restore" => {
            b(-6., -3., 9., 9.);
            l(-3., -6., 6., -6.);
            l(6., -6., 6., 3.)
        }
        "asc" => {
            l(-6., -4., 1., -4.);
            l(-6., 0., -1., 0.);
            l(-6., 4., -3., 4.);
            l(4., -5., 4., 6.);
            l(1., -2., 4., -5.);
            l(4., -5., 7., -2.)
        }
        "desc" => {
            l(-6., -4., 1., -4.);
            l(-6., 0., -1., 0.);
            l(-6., 4., -3., 4.);
            l(4., -5., 4., 6.);
            l(1., 3., 4., 6.);
            l(4., 6., 7., 3.)
        }
        _ => {}
    }
}
fn tool(ui: &mut Ui, t: Ink, a: Rect, k: &str, tip: &str, on: bool) -> bool {
    let resp = ui
        .interact(a, ui.id().with((k, tip)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let close = tip == "关闭窗口" && resp.hovered();
    if on || resp.hovered() {
        ui.painter().rect_filled(
            a,
            5,
            if close {
                RED
            } else if on {
                t.active
            } else {
                t.hover
            },
        );
    }
    icon(
        ui,
        k,
        a.center(),
        if close {
            WHITE
        } else if on {
            t.accent
        } else {
            t.text
        },
    );
    resp.on_hover_text(tip).clicked()
}
fn button(ui: &mut Ui, t: Ink, a: Rect, label: &str, main: bool, enabled: bool) -> bool {
    let resp = ui.interact(
        a,
        ui.id().with((label, a.left() as i32, a.top() as i32)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let warmth =
        ui.ctx()
            .animate_bool_with_time(resp.id.with("hover"), enabled && resp.hovered(), 0.115);
    let press = ui.ctx().animate_bool_with_time(
        resp.id.with("press"),
        resp.is_pointer_button_down_on(),
        0.085,
    );
    let a = a.shrink(1.1 * press);
    let fill = if !enabled {
        t.well
    } else if main {
        t.button.lerp_to_gamma(C::BLACK, warmth * 0.12)
    } else {
        t.panel.lerp_to_gamma(t.hover, warmth)
    };
    let fg = if !enabled {
        t.dim
    } else if main {
        WHITE
    } else {
        t.text
    };
    ui.painter().rect(
        a,
        5,
        fill,
        Stroke::new(1.0_f32, if main && enabled { fill } else { t.stroke }),
        StrokeKind::Inside,
    );
    center(ui, a, label, 14., fg);
    enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn image(ui: &Ui, pic: &Pic, area: Rect, cover: bool) {
    let [w, h] = pic.dims;
    let s = vec2(w as f32, h as f32);
    let q = area.size() / s;
    let mut uv = r(0., 0., 1., 1.);
    let mut rect = area;
    if cover {
        uv = Rect::from_center_size(pos2(0.5, 0.5), q / q.x.max(q.y))
    } else {
        rect = Rect::from_center_size(area.center(), s * q.x.min(q.y))
    }
    ui.painter()
        .add(epaint::RectShape::filled(rect, 5, WHITE).with_texture(pic.tex.id(), uv));
}
fn timestamp(at: i64) -> String {
    if at == 0 {
        return "暂无记录".into();
    }
    time::OffsetDateTime::from_unix_timestamp(at)
        .ok()
        .map(|d| d.to_offset(clock().offset()))
        .map_or_else(
            || "—".into(),
            |d| {
                format!(
                    "{:02}-{:02}  {:02}:{:02}",
                    d.month() as u8,
                    d.day(),
                    d.hour(),
                    d.minute()
                )
            },
        )
}
fn due(s: &State) -> String {
    if s.mask == 0 {
        "未选择角色".into()
    } else if s.hours == 0 {
        "仅手动更新".into()
    } else if s.running {
        "更新中".into()
    } else if s.due() <= now() {
        "即将检查".into()
    } else {
        format!("下次检查  {}", timestamp(s.due()))
    }
}
#[derive(Default)]
struct Meter {
    speed: u64,
    prev: Option<(Instant, u64)>,
    dir: PathBuf,
}
impl Meter {
    fn record(&mut self, s: &State) {
        if self.dir != s.root {
            *self = Self {
                dir: s.root.clone(),
                ..Default::default()
            }
        }
        let speed = if let Some((t, n)) = self.prev {
            let dt = t.elapsed().as_secs_f64();
            if dt < 1. {
                return;
            }
            s.traffic.saturating_sub(n) as f64 / dt
        } else {
            0.
        };
        self.prev = Some((Instant::now(), s.traffic));
        self.speed = speed as u64;
    }
    fn draw(&self, ui: &Ui, t: Ink, w: f32, s: &State, merged: Option<(usize, usize)>) {
        let a = r(12., 81., w - 24., 72.);
        box_at(ui, a, t.panel, t.stroke);
        let cw = a.width() / 3.;
        let names = labels(s.on);
        let st = &s.stats;
        let (names, art, extra) = if let Some((old, new)) = merged {
            (["少女乐团派对", "交织的乐章"], old, new)
        } else {
            (names, st.art, st.other)
        };
        let vals = [
            (art + extra).to_string(),
            art.to_string(),
            extra.to_string(),
        ];
        let p = ui.painter();
        for (i, ((label, c), value)) in [
            ("图库总数", 0x009ed4),
            (names[0], 0x9163ee),
            (names[1], 0xe29a23),
        ]
        .into_iter()
        .zip(vals)
        .enumerate()
        {
            let c = rgb(c);
            let x = a.left() + cw * i as f32;
            if i > 0 {
                rule(ui, x, a.top() + 1., 1., a.height() - 2., t.stroke)
            }
            p.circle_filled(pos2(x + 17., 100.), 3.3, c);
            txt(ui, x + 28., 100., label, 13., t.dim);
            let n = &value;
            let out = p.text(
                pos2(x + 14., 129.),
                Align2::LEFT_CENTER,
                n,
                FontId::proportional(if n.len() > 6 { 21. } else { 25. }),
                t.text,
            );
            txt(ui, out.right() + 6., 132., "张", 13., t.dim);
        }
    }
}
struct Editor {
    idx: usize,
    path: String,
    copy: bool,
    error: String,
}
#[derive(Default)]
struct Filter {
    favorites_only: bool,
    other_revision: Option<u64>,
    grades: BTreeSet<String>,
    stage: usize,
    order: usize,
    levels: Vec<String>,
    lookup: BTreeMap<String, String>,
    revision: Option<u64>,
    band: String,
    person: String,
    kind: usize,
    expanded: BTreeSet<String>,
    selected: PathBuf,
    query: String,
}
fn member_order(name: &str) -> usize {
    if name == "多人" {
        return usize::MAX;
    }
    include_str!("people.txt")
        .lines()
        .position(|l| {
            l.split_whitespace()
                .next()
                .is_some_and(|n| n.split('（').next() == name.split('（').next())
        })
        .unwrap_or(1000)
}
fn priority(v: &str) -> u16 {
    match v {
        "★1" => 1,
        "★2" => 2,
        "★3" => 3,
        "★4" => 4,
        "★5" => 5,
        "N" => 6,
        "R" => 7,
        "SR" => 8,
        "SSR" => 9,
        "UR" => 10,
        "BD" => 11,
        "EX" => 12,
        "未知" => 100,
        _ => 90,
    }
}
impl Filter {
    fn update(&mut self, on: bool, rev: u64, photos: &[Photo]) {
        if self.revision == Some(rev) {
            return;
        }
        self.revision = Some(rev);
        self.lookup.clear();
        let mut types = BTreeSet::new();
        if on {
            for p in photos {
                if !p.rarity.is_empty() {
                    types.insert(p.rarity.clone());
                }
            }
        } else {
            for p in photos {
                if !p.extra && !p.rarity.is_empty() {
                    self.lookup.insert(p.code.clone(), p.rarity.clone());
                }
            }
            types.extend(photos.iter().map(|p| self.grade(p).to_string()));
        }
        if photos.iter().any(|p| self.grade(p) == "未知") {
            types.insert("未知".into());
        }
        self.grades.retain(|v| types.contains(v));
        self.levels = types.into_iter().collect();
        self.levels.sort_by_key(|v| priority(v));
    }
    fn combined(&mut self, old: &State, new: &State) {
        if self.revision == Some(old.revision) && self.other_revision == Some(new.revision) {
            return;
        }
        let saved = std::mem::take(&mut self.grades);
        self.revision = None;
        self.update(false, old.revision, &old.photos);
        self.other_revision = Some(new.revision);
        let mut levels = std::mem::take(&mut self.levels)
            .into_iter()
            .collect::<BTreeSet<_>>();
        levels.extend(new.photos.iter().map(|p| self.grade(p).to_owned()));
        self.grades = saved.intersection(&levels).cloned().collect();
        self.levels = levels.into_iter().collect();
        self.levels.sort_by_key(|v| priority(v));
    }
    fn grade<'a>(&'a self, p: &'a Photo) -> &'a str {
        if !p.rarity.is_empty() {
            &p.rarity
        } else if p.kind == "Q 版小人" {
            self.lookup.get(&p.code).map_or("未知", String::as_str)
        } else {
            "未知"
        }
    }
    fn sort(&self, items: &mut [&Photo]) {
        if self.order >= 3 {
            items.sort_by_key(|p| {
                let d = p.released.map(|d| d.to_julian_day()).unwrap_or_default();
                (
                    p.released.is_none(),
                    if self.order == 3 { -d } else { d },
                    p.code.parse::<u64>().unwrap_or_default(),
                )
            });
        } else if self.order != 0 {
            items.sort_by_key(|p| {
                let rank = priority(self.grade(p));
                if rank >= 100 || self.order == 2 {
                    rank
                } else {
                    100 - rank
                }
            })
        }
    }
    fn bar(&mut self, ui: &mut Ui, t: Ink, rect: Rect, on: bool) -> (f32, bool) {
        let mut x = rect.left();
        let mut y = rect.top();
        let mut changed = false;
        let label = if on { "稀有度" } else { "星级" };
        txt(ui, x, y + 14., label, 13., t.dim);
        x += if on { 51. } else { 37. };
        let mut choose = None;
        for v in std::iter::once("全部").chain(self.levels.iter().map(String::as_str)) {
            let width = if v == "全部" || v == "未知" || v.len() >= 5 {
                46.
            } else {
                40.
            };
            if x + width > rect.right() {
                x = rect.left();
                y += 34.;
            }
            let a = r(x, y, width, 28.);
            let resp = ui
                .interact(a, ui.id().with(("grade", v)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let active = if v == "全部" {
                self.grades.is_empty()
            } else {
                self.grades.contains(v)
            };
            ui.painter().rect(
                a,
                5,
                if active {
                    t.active
                } else if resp.hovered() {
                    t.hover
                } else {
                    t.panel
                },
                Stroke::new(1.0_f32, if active { t.accent } else { t.stroke }),
                StrokeKind::Inside,
            );
            center(ui, a, v, 13., if active { t.accent } else { t.text });
            if resp.clicked() {
                choose = Some(v.to_owned())
            }
            x += width + 4.;
        }
        if let Some(v) = choose {
            if v == "全部" {
                self.grades.clear()
            } else if !self.grades.remove(&v) {
                self.grades.insert(v);
            }
            changed = true;
        }
        let show_stage = !on && self.kind != 2;
        let need = if show_stage { 221. } else { 111. };
        if x + need > rect.right() {
            y += 34.;
        }
        let mut child =
            ui.new_child(UiBuilder::new().max_rect(r(rect.right() - need, y - 1., need, 31.)));
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            if show_stage {
                let options = ["全部状态", "特训前", "特训后"];
                ComboBox::from_id_salt("stage")
                    .width(104.)
                    .selected_text(options[self.stage])
                    .show_ui(ui, |ui| {
                        for (n, label) in options.iter().enumerate() {
                            changed |= ui.selectable_value(&mut self.stage, n, *label).clicked();
                        }
                    })
                    .response
                    .on_hover_text("选择特训状态后只显示明确标记该状态的卡面");
            }
            let options = if on {
                [
                    "归档顺序",
                    "稀有度降序",
                    "稀有度升序",
                    "发布 新到旧",
                    "发布 旧到新",
                ]
            } else {
                [
                    "归档顺序",
                    "星级降序",
                    "星级升序",
                    "发布 新到旧",
                    "发布 旧到新",
                ]
            };
            ComboBox::from_id_salt("rank")
                .width(109.)
                .selected_text(options[self.order])
                .show_ui(ui, |ui| {
                    for (n, label) in options.iter().enumerate() {
                        changed |= ui.selectable_value(&mut self.order, n, *label).clicked();
                    }
                });
        });
        (y - rect.top() + 37., changed)
    }

    fn kind_index(&self, p: &Photo) -> usize {
        if self.other_revision.is_some() {
            match p.kind.as_str() {
                "卡面" => 1,
                "Q 版小人" => 2,
                "团员卡" => 3,
                _ => 4,
            }
        } else {
            p.extra as usize + 1
        }
    }
    fn available(&mut self, entries: &[&Photo], q: &str) -> [usize; 5] {
        let prev = self.kind;
        self.kind = 0;
        let grades = std::mem::take(&mut self.grades);
        let mut counts = [0; 5];
        let mut types = BTreeSet::new();
        for p in entries.iter().copied().filter(|p| self.accept(p, q)) {
            let k = self.kind_index(p);
            counts[0] += 1;
            counts[k] += 1;
            if prev == 0 || prev == k {
                types.insert(self.grade(p));
            }
        }
        let levels: Vec<_> = types.into_iter().map(str::to_owned).collect();
        self.kind = prev;
        self.levels = levels;
        self.levels.sort_by_key(|v| priority(v));
        self.grades = grades
            .into_iter()
            .filter(|v| self.levels.contains(v))
            .collect();
        counts
    }
    fn accept(&self, p: &Photo, q: &str) -> bool {
        (self.band.is_empty() || name(&self.band) == name(&p.band))
            && (self.person.is_empty() || identity(&self.person) == identity(&p.person))
            && (self.kind == 0 || self.kind == self.kind_index(p))
            && (self.grades.is_empty() || self.grades.contains(self.grade(p)))
            && (self.stage == 0 || p.stage == self.stage)
            && q.split_whitespace().all(|term| p.key.contains(term))
    }
    fn reset(&mut self) {
        self.person.clear();
        self.band.clear();
        self.selected.clear();
        self.kind = 0;
        self.grades.clear();
        self.stage = 0;
        self.favorites_only = false;
        self.query.clear()
    }
}
#[path = "wizard.rs"]
mod wizard;
use wizard::Wizard;
#[derive(Clone, Copy, PartialEq, Debug)]
enum CloseAction {
    Ask,
    Tray,
    Exit,
}
impl CloseAction {
    fn label(self) -> &'static str {
        match self {
            Self::Ask => "每次询问",
            Self::Tray => "收至托盘",
            Self::Exit => "退出程序",
        }
    }
    fn load() -> Self {
        match config(true)
            .and_then(|f| read(&f.with_file_name("close-action.txt")))
            .unwrap_or_default()
            .trim()
        {
            "tray" => Self::Tray,
            "exit" => Self::Exit,
            _ => Self::Ask,
        }
    }
    fn save(self) -> crate::Result<()> {
        let data = match self {
            Self::Ask => "ask",
            Self::Tray => "tray",
            Self::Exit => "exit",
        };
        write(
            &config(true)?.with_file_name("close-action.txt"),
            data.as_bytes(),
            true,
        )
    }
}
pub struct Gallery {
    wizard: Option<Wizard>,
    show_wizard: bool,
    pub libs: [Library; 2],
    idx: usize,
    logo: TextureHandle,
    hwnd: isize,
    tray: bool,
    editor: Option<Editor>,
    closing: bool,
    updater: crate::update::Updater,
    first_launch: bool,
    close_action: CloseAction,
    ask_close: bool,
    remember: bool,
    page: usize,
    settings_tab: usize,
    queued: Vec<(usize, Task)>,
    filters: [Filter; 3],
    cross: bool,
    favorites: BTreeSet<String>,
    pictures: SavedPictures,
    batch: Batch,
    meters: [Meter; 2],
    cache: Cache,
    mode: usize,
    details: bool,
    grid: bool,
    newest: bool,
    zoom: f32,
    rail: f32,
    inspector_width: f32,
    again: bool,
    err: String,
    reset_scroll: bool,
    style: Option<bool>,
}
impl Gallery {
    pub fn new(ctx: &Context, hwnd: isize, tray: bool) -> Self {
        theme(ctx);
        let img = image::load_from_memory(include_bytes!("../Brand.png"))
            .unwrap()
            .into_rgba8();
        let logo = ctx.load_texture(
            "brand",
            ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], img.as_raw()),
            Default::default(),
        );
        let mut g = Self {
            libs: init(ctx),
            wizard: None,
            show_wizard: false,
            idx: 1,
            logo,
            hwnd,
            tray,
            editor: None,
            closing: false,
            updater: crate::update::Updater::new(),
            first_launch: false,
            close_action: CloseAction::load(),
            ask_close: false,
            remember: false,
            page: 0,
            settings_tab: 0,
            queued: vec![],
            filters: Default::default(),
            cross: false,
            favorites: load_favorites(),
            pictures: SavedPictures::load(),
            batch: Batch::default(),
            meters: Default::default(),
            cache: Cache::new(ctx),
            mode: 0,
            details: true,
            grid: true,
            newest: true,
            zoom: 166.,
            rail: 0.,
            inspector_width: 0.,
            again: false,
            err: String::new(),
            reset_scroll: false,
            style: None,
        };
        if let Ok(file) = config(true) {
            if let Ok(s) = read(&file.with_file_name("appearance.txt")) {
                let v: Vec<usize> = s
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if v.len() >= 5 {
                    g.inspector_width = v.get(6).copied().unwrap_or_default() as f32;
                    g.rail = v.get(5).copied().unwrap_or_default() as f32;
                    g.mode = v[0].min(2);
                    g.grid = v[1] != 0;
                    g.details = v[2] != 0;
                    g.zoom = v[3].clamp(124, 248) as f32;
                    g.cross = v.get(7) == Some(&1);
                    g.newest = v[4] != 0
                }
            }
        }
        if g.libs[0].lock().unwrap().editing {
            g.first_launch = true;
            g.wizard = Wizard::start(&g.libs, true, g.mode);
        }
        g
    }
    fn set_close(&mut self, action: CloseAction) -> bool {
        if let Err(e) = action.save() {
            self.err = format!("无法保存关闭偏好 · {e}");
            return false;
        }
        self.close_action = action;
        true
    }
    fn request_close(&mut self, explicit_exit: bool) {
        if self.closing {
            return;
        }
        let action = if explicit_exit {
            CloseAction::Exit
        } else {
            self.close_action
        };
        self.act_on_close(action, false);
    }
    fn act_on_close(&mut self, action: CloseAction, remember: bool) {
        if action == CloseAction::Ask || (action == CloseAction::Tray && !self.tray) {
            if !self.ask_close {
                self.remember = false;
            }
            self.ask_close = true;
            return;
        }
        self.ask_close = false;
        if remember && !self.set_close(action) {
            return;
        }
        if action == CloseAction::Tray {
            if !windows::hide(self.hwnd) {
                self.tray = false;
                self.err = "无法创建托盘图标，窗口已保留。请重新选择关闭方式。".into()
            }
        } else {
            self.closing = true;
            for l in &self.libs {
                let mut s = l.lock().unwrap();
                s.editing = true;
                s.stop.store(true, Ordering::Relaxed);
            }
        }
    }
    fn close_dialog(&mut self, ctx: &Context) {
        let mut choice = None;
        let mut cancel = false;
        let response = Modal::new(Id::new("close-action")).show(ctx, |ui| {
            ui.set_width(396.);
            ui.spacing_mut().item_spacing.y = 12.;
            ui.heading("关闭邦邦图库");
            ui.label(if self.tray {
                "收至托盘后，下载和自动检查会继续。退出将停止当前任务。"
            } else {
                "系统托盘暂不可用。退出将停止当前任务。"
            });
            ui.checkbox(&mut self.remember, "记住我的选择");
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.tray,
                        Button::new(RichText::new("收至托盘").color(WHITE))
                            .fill(BLUE)
                            .min_size(vec2(130., 34.)),
                    )
                    .clicked()
                {
                    choice = Some(CloseAction::Tray)
                }
                if ui.add_sized([126., 34.], Button::new("退出程序")).clicked() {
                    choice = Some(CloseAction::Exit)
                }
                cancel = ui.add_sized([116., 34.], Button::new("取消")).clicked();
            });
        });
        if let Some(a) = choice {
            self.act_on_close(a, self.remember)
        } else if cancel || response.should_close() {
            self.ask_close = false
        }
    }
    fn preferences(&mut self) {
        let value = format!(
            "{} {} {} {} {} {} {} {}",
            self.mode,
            self.grid as u8,
            self.details as u8,
            self.zoom as u32,
            self.newest as u8,
            self.rail as u32,
            self.inspector_width as u32,
            self.cross as u8
        );
        if let Err(e) = config(true)
            .and_then(|p| write(&p.with_file_name("appearance.txt"), value.as_bytes(), true))
        {
            self.err = format!("无法保存外观设置 · {e}")
        }
    }
    fn result(&mut self, r: crate::Result<()>) {
        if let Err(e) = r {
            self.err = e.to_string()
        }
    }
    fn change_dir(&mut self, s: &mut State) {
        self.editor = Some(Editor {
            idx: usize::from(!s.on),
            path: s.root.display().to_string(),
            copy: false,
            error: String::new(),
        });
        s.editing = true;
    }

    fn header(&mut self, ui: &mut Ui, t: Ink, w: f32) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let sw = (w * 0.34).clamp(305., 495.);
        let mid = (w - sw) / 2.;
        for (x, len) in [(5., mid - 10.), (mid + sw + 4., w - mid - sw - 146.)] {
            let resp = ui.interact(
                r(x, 5., len, 32.),
                ui.id().with(x as i32),
                Sense::click_and_drag(),
            );
            if resp.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!max))
            } else if resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag)
            }
        }
        p.image(
            self.logo.id(),
            r(16., 9., 25., 25.),
            r(0., 0., 1., 1.),
            WHITE,
        );
        txt(ui, 51., 22., "邦邦图库", 16., t.text);
        if self.wizard.is_none() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
                self.page = 0;
                ctx.memory_mut(|m| m.request_focus(Id::new("find")))
            }
            let boxr = r(mid, 7., sw, 30.);
            let focused = ctx.memory(|m| m.has_focus(Id::new("find")));
            p.rect(
                boxr,
                5,
                t.panel,
                Stroke::new(1.0_f32, if focused { t.accent } else { t.stroke }),
                StrokeKind::Inside,
            );
            icon(ui, "search", pos2(mid + 17., 22.), t.dim);
            let view = if self.cross { 2 } else { self.idx };
            let q = &mut self.filters[view].query;
            // egui moves the caret on any mouse button. Preserve selected text for its context menu.
            let before = if ctx.input(|i| i.pointer.button_pressed(PointerButton::Secondary)) {
                TextEdit::load_state(&ctx, Id::new("find")).filter(|s| {
                    s.cursor
                        .char_range()
                        .is_some_and(|r| r.primary.index != r.secondary.index)
                })
            } else {
                None
            };
            let resp = ui.put(
                r(mid + 33., 9., sw - 92., 26.),
                TextEdit::singleline(q)
                    .id(Id::new("find"))
                    .frame(false)
                    .hint_text(RichText::new("搜索角色、乐队、卡名或编号").color(t.dim))
                    .font(FontId::proportional(14.))
                    .vertical_align(Align::Center),
            );
            if let Some(state) = before.filter(|_| resp.hovered()) {
                TextEdit::store_state(&ctx, resp.id, state);
            }
            if menus::search_menu(&resp, q) || resp.changed() || resp.gained_focus() {
                self.page = 0;
                self.reset_scroll = true
            }
            if !q.is_empty() {
                if tool(
                    ui,
                    t,
                    r(mid + sw - 29., 10., 24., 24.),
                    "close",
                    "清空搜索",
                    false,
                ) || focused && ctx.input(|i| i.key_pressed(Key::Escape))
                {
                    q.clear();
                    self.reset_scroll = true
                }
            } else {
                p.rect_stroke(
                    r(mid + sw - 51., 13., 44., 18.),
                    3,
                    Stroke::new(1.0_f32, t.stroke),
                    StrokeKind::Inside,
                );
                center(ui, r(mid + sw - 51., 13., 44., 18.), "Ctrl+F", 11., t.dim);
            }
        }
        if tool(ui, t, r(w - 138., 4., 44., 33.), "min", "最小化", false) {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
        }
        if tool(
            ui,
            t,
            r(w - 93., 4., 44., 33.),
            if max { "restore" } else { "max" },
            "最大化或还原",
            false,
        ) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max))
        }
        if tool(ui, t, r(w - 48., 4., 44., 33.), "close", "关闭窗口", false) {
            self.request_close(false);
        }
        if self.wizard.is_some() {
            return;
        }
        let mut x = 12.;
        for (i, label) in ["图库", "下载任务", "设置"].iter().enumerate() {
            let tw = if i == 1 { 82. } else { 56. };
            let a = r(x, 45., tw, 31.);
            let rsp = ui
                .interact(a, ui.id().with(("tab", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if rsp.clicked() {
                self.page = i
            }
            if rsp.hovered() {
                p.rect_filled(a, 4, t.hover);
            }
            center(
                ui,
                a,
                label,
                14.,
                if self.page == i { t.text } else { t.dim },
            );

            x += tw + 1.;
        }
        let pos =
            ctx.animate_value_with_time(Id::new("tab-line"), [40., 110., 180.][self.page], 0.17);
        p.rect_filled(r(pos - 10., 73., 20., 3.), 2, t.accent);
        if self.page >= 2 {
            return;
        }
        let start = w - if self.cross { 247. } else { 491. };
        let toggle = r(start - 126., 45., 118., 30.);
        let click = ui
            .interact(toggle, Id::new("combined-view"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        txt(ui, toggle.left(), 60., "合并展示", 14., t.text);
        let amount = ctx.animate_bool_with_time(Id::new("combined-slide"), self.cross, 0.15);
        let track = r(start - 57., 50., 40., 20.);
        p.rect(
            track,
            10,
            t.well.lerp_to_gamma(t.button, amount),
            Stroke::new(1.0_f32, if self.cross { t.button } else { t.dim }),
            StrokeKind::Inside,
        );
        p.circle_filled(
            pos2(track.left() + 10. + amount * 20., 60.),
            6.5,
            t.dim.lerp_to_gamma(WHITE, amount),
        );
        if click.clicked() {
            let from = &self.filters[if self.cross { 2 } else { self.idx }];
            let (query, is_saved, person) =
                (from.query.clone(), from.favorites_only, from.person.clone());
            self.cross = !self.cross;
            self.preferences();
            let f = &mut self.filters[if self.cross { 2 } else { self.idx }];
            f.reset();
            f.query = query;
            if is_saved {
                f.favorites_only = true;
                f.person = person;
            }
            self.batch = Batch::default();
            self.reset_scroll = true;
        }
        if !self.cross {
            p.rect(
                r(start, 45., 242., 30.),
                6,
                t.panel,
                Stroke::new(1.0_f32, t.stroke),
                StrokeKind::Inside,
            );
            let game = ctx.animate_bool_with_time(Id::new("game-switch"), self.idx == 0, 0.19);
            p.rect_filled(r(start + 3. + 118. * game, 48., 117., 24.), 4, t.active);
            for (pos, i) in [1usize, 0].into_iter().enumerate() {
                let a = r(start + 3. + pos as f32 * 118., 48., 117., 24.);
                let rsp = ui
                    .interact(a, ui.id().with(("game", i)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if rsp.clicked() && i != self.idx {
                    let favorites = self.filters[self.idx].favorites_only;
                    if favorites {
                        self.filters[i].reset();
                        self.filters[i].favorites_only = true;
                    }
                    self.batch = Batch::default();
                    self.idx = i;
                    self.reset_scroll = true;
                }
                if i != self.idx && rsp.hovered() {
                    p.rect_filled(a, 4, t.hover.gamma_multiply(0.6));
                }
                center(
                    ui,
                    a,
                    if i == 0 {
                        "交织的乐章"
                    } else {
                        "少女乐团派对"
                    },
                    13.,
                    if i == self.idx { t.accent } else { t.dim },
                );
            }
        }
        let targets = if self.cross {
            vec![1, 0]
        } else {
            vec![self.idx]
        };
        let mut running = false;
        let mut roots = vec![];
        for &idx in &targets {
            let s = self.libs[idx].lock().unwrap();
            running |= s.running;
            if !s.blocked {
                roots.push(s.root.clone())
            }
        }
        if button(
            ui,
            t,
            r(w - 237., 45., 105., 30.),
            if self.cross {
                "打开两个目录"
            } else {
                "打开目录"
            },
            false,
            !roots.is_empty(),
        ) {
            for root in &roots {
                self.result(folder(root))
            }
        }
        let label = match (self.cross, running) {
            (true, true) => "全部暂停",
            (true, false) => "全部更新",
            (false, true) => "暂停任务",
            (false, false) => "立即更新",
        };
        if button(
            ui,
            t,
            r(w - 123., 45., 111., 30.),
            label,
            true,
            !roots.is_empty() || running,
        ) {
            for idx in targets {
                if running {
                    let s = self.libs[idx].lock().unwrap();
                    if s.running {
                        s.stop.store(true, Ordering::Relaxed)
                    }
                } else {
                    launch(&self.libs[idx], &ctx, Task::Sync(false))
                }
            }
        }
    }
    fn tree(&mut self, ui: &mut Ui, t: Ink, a: Rect, s: &State, entries: &[&Photo]) {
        let view = if self.cross { 2 } else { self.idx };
        let f = &mut self.filters[view];
        let mut groups = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
        let mut total = [0usize; 5];
        let mut saved = BTreeMap::<&str, usize>::new();
        let mut action = None;
        let mut fav_count = 0;
        for item in entries {
            if self.pictures.has(item) {
                *saved.entry(identity(&item.person)).or_default() += 1;
                fav_count += 1;
            }
            *groups
                .entry(band_key(&item.band, self.cross))
                .or_default()
                .entry(&item.person)
                .or_default() += 1;
            total[0] += 1;
            total[item.extra as usize
                + 1
                + if self.cross && game(item) == "交织的乐章" {
                    2
                } else {
                    0
                }] += 1;
        }
        if f.favorites_only && !f.person.is_empty() && !saved.contains_key(identity(&f.person)) {
            f.reset();
            f.favorites_only = true;
            self.reset_scroll = true;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(a.shrink2(vec2(7., 9.))));
        ScrollArea::vertical()
            .id_salt(("tree", self.idx))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                let mut row = |ui: &mut Ui,
                               id: &str,
                               label: &str,
                               num: usize,
                               active: bool,
                               indent: f32,
                               k: &str,
                               c: C| {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 33.), Sense::click());
                    let y = rect.center().y;
                    let select = ui.ctx().animate_bool_with_time(
                        ui.id().with(("chosen", self.idx, id)),
                        active,
                        0.16,
                    );
                    let hover =
                        ui.ctx()
                            .animate_bool_with_time(resp.id.with("hot"), resp.hovered(), 0.11);
                    if hover > 0. || select > 0. {
                        ui.painter().rect_filled(
                            rect,
                            5,
                            t.side
                                .lerp_to_gamma(t.hover, hover)
                                .lerp_to_gamma(t.active, select),
                        );
                    }
                    if select > 0. {
                        ui.painter().rect_filled(
                            r(rect.left() + 1., y - 9. * select, 3., 18. * select),
                            2,
                            t.accent.gamma_multiply(select),
                        );
                    }
                    let indent = indent + select * 3.;
                    let x = rect.left() + indent;
                    if !k.is_empty() {
                        icon(
                            ui,
                            k,
                            pos2(x + 10., y),
                            if active { t.accent } else { t.dim },
                        );
                    }
                    let x = if k == "next" || k == "down" || k == "dot" {
                        ui.painter().circle(
                            pos2(x + 24., y),
                            3.7,
                            c,
                            Stroke::new(0.65_f32, t.text.gamma_multiply(0.30)),
                        );
                        x + 35.
                    } else if k.is_empty() {
                        if let Some(member) = palette::member(label) {
                            ui.painter().circle(
                                pos2(x - 10., y),
                                3.4,
                                member.primary(),
                                Stroke::new(0.6_f32, t.text.gamma_multiply(0.3)),
                            );
                        }
                        x
                    } else {
                        x + 26.
                    };
                    let reserve = if num >= 1000 {
                        43.
                    } else if num >= 100 {
                        33.
                    } else {
                        28.
                    };
                    line(
                        ui,
                        r(x, y - 13., rect.right() - x - reserve, 26.),
                        label,
                        13.3,
                        if active { t.accent } else { t.text },
                        id,
                    );
                    right_txt(ui, rect.right() - 7., y, &num.to_string(), 11.5, t.dim);
                    let band = matches!(k, "next" | "down" | "dot");
                    if (band && label != "跨团")
                        || (k.is_empty() && palette::member(label).is_some())
                    {
                        menus::sidebar(&resp, label, band, view, &self.favorites, &mut action)
                    }
                    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                };
                let head = |ui: &mut Ui, st: &str| {
                    let (_, rr) = ui.allocate_space(vec2(140., 28.));
                    txt(ui, rr.left() + 10., rr.center().y, st, 12., t.dim);
                };
                head(ui, "分类");
                let labels = labels(s.on);
                let categories: &[&str] = if self.cross {
                    &["全部图片", "卡面", "Q 版小人", "团员卡", "快照"]
                } else {
                    &["全部图片", labels[0], labels[1]]
                };
                for (i, label) in categories.iter().enumerate() {
                    if row(
                        ui,
                        label,
                        label,
                        total[i],
                        !f.favorites_only && f.kind == i && f.band.is_empty(),
                        10.,
                        if i == 0 { "grid" } else { label },
                        t.dim,
                    ) {
                        f.favorites_only = false;
                        f.kind = i;
                        f.band.clear();
                        f.person.clear();
                        f.selected.clear();
                        self.reset_scroll = true;
                    }
                }
                if row(
                    ui,
                    "favorites",
                    "我的收藏",
                    fav_count,
                    f.favorites_only && f.person.is_empty(),
                    10.,
                    "image",
                    t.accent,
                ) {
                    f.reset();
                    f.favorites_only = true;
                    self.reset_scroll = true;
                }
                if f.favorites_only {
                    let mut members = saved.iter().collect::<Vec<_>>();
                    members.sort_by_key(|(person, _)| member_order(person));
                    for (&person, &count) in members {
                        if row(
                            ui,
                            &format!("pic-{person}"),
                            person,
                            count,
                            f.person == person,
                            40.,
                            "",
                            t.accent,
                        ) {
                            f.reset();
                            f.favorites_only = true;
                            f.person = person.into();
                            self.reset_scroll = true;
                        }
                    }
                }
                if !f.favorites_only
                    && groups.values().any(|people| {
                        people
                            .keys()
                            .any(|person| self.favorites.contains(identity(person)))
                    })
                {
                    head(ui, "已收藏角色");
                    for (&band, people) in &groups {
                        for (&person, &count) in people {
                            if self.favorites.contains(identity(person))
                                && row(
                                    ui,
                                    &format!("fav-{person}"),
                                    person,
                                    count,
                                    f.person == person && f.band == band,
                                    40.,
                                    "",
                                    t.accent,
                                )
                            {
                                f.reset();
                                f.band = band.into();
                                f.person = person.into();
                                self.reset_scroll = true;
                            }
                        }
                    }
                }
                ui.add_space(9.);
                ui.separator();
                ui.add_space(5.);
                if !f.favorites_only {
                    let mut first = true;
                    for (&band, people) in &groups {
                        let label = name(band);
                        if !self.favorites.contains(&format!("band:{label}")) {
                            continue;
                        }
                        if first {
                            head(ui, "已收藏乐队");
                            first = false;
                        }
                        if row(
                            ui,
                            &format!("pinned-{band}"),
                            label,
                            people.values().sum(),
                            f.band == band && f.person.is_empty(),
                            5.,
                            "dot",
                            palette::color(band).map_or(t.dim, |v| v.primary()),
                        ) {
                            f.reset();
                            f.band = band.into();
                            f.expanded.insert(band.into());
                            self.reset_scroll = true;
                        }
                    }
                }
                head(ui, "乐队与角色");
                let all_bands = bands(false)
                    .iter()
                    .chain(bands(true).iter().filter(|b| name(b) == "跨团"))
                    .copied()
                    .collect::<Vec<_>>();
                for &band in if self.cross {
                    all_bands.as_slice()
                } else {
                    bands(s.on)
                } {
                    let group = groups.get(band);
                    let n = group.map_or(0, |g| g.values().sum());
                    if (!s.on || self.cross) && n == 0 {
                        continue;
                    }
                    let expanded = f.expanded.contains(band);
                    let color = palette::color(band).map_or(t.dim, |c| c.primary());
                    if row(
                        ui,
                        band,
                        name(band),
                        n,
                        f.band == band && f.person.is_empty(),
                        5.,
                        if n == 0 {
                            "dot"
                        } else if expanded {
                            "down"
                        } else {
                            "next"
                        },
                        color,
                    ) {
                        if expanded {
                            f.expanded.remove(band);
                        } else {
                            f.expanded.insert(band.into());
                        }
                        f.kind = 0;
                        f.favorites_only = false;
                        f.band = band.into();
                        f.person.clear();
                        f.selected.clear();
                        self.reset_scroll = true;
                    }
                    let openness = ui.ctx().animate_bool_with_time(
                        ui.id().with(("open", self.idx, band)),
                        expanded,
                        0.16,
                    );
                    if let Some(g) = group.filter(|_| openness > 0.) {
                        let start = ui.next_widget_position();
                        let height = 35. * g.len() as f32 * openness;
                        let mut rows =
                            ui.new_child(UiBuilder::new().id_salt(("members", band)).max_rect(
                                Rect::from_min_size(
                                    start,
                                    vec2(ui.available_width(), 35. * g.len() as f32),
                                ),
                            ));
                        rows.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_size(
                            start,
                            vec2(ui.available_width(), height),
                        )));
                        rows.set_opacity(openness);
                        ui.allocate_space(vec2(ui.available_width(), (height - 2.).max(0.)));
                        let mut members = g.iter().collect::<Vec<_>>();
                        members.sort_by_key(|(who, _)| member_order(who));
                        for (&person, &n) in members {
                            if row(
                                &mut rows,
                                person,
                                person,
                                n,
                                f.person == person && f.band == band,
                                40.,
                                "",
                                color,
                            ) {
                                f.kind = 0;
                                f.favorites_only = false;
                                f.band = band.into();
                                f.person = person.into();
                                f.selected.clear();
                                self.reset_scroll = true;
                            }
                        }
                    }
                }
            });
        match action {
            Some(menus::Action::Favorite(key)) => {
                let res = save_favorites(&mut self.favorites, &key);
                self.result(res);
            }
            Some(menus::Action::Download(idx, mask)) => self.queued.push((idx, Task::Scope(mask))),
            None => {}
        }
    }
    fn inspector(&mut self, ui: &mut Ui, t: Ink, a: Rect, s: &mut State, item: Option<&Photo>) {
        let mut ch = ui.new_child(UiBuilder::new().max_rect(a.shrink2(vec2(15., 9.))));
        ScrollArea::vertical()
            .id_salt(("inspector", self.idx, item.map(|v| &v.path)))
            .auto_shrink([false, false])
            .show(&mut ch, |ui| {
                let x = ui.max_rect().left();
                let mut y = ui.max_rect().top();
                let w = ui.available_width() - 4.;
                icon(
                    ui,
                    if item.is_some() { "image" } else { "folder" },
                    pos2(x + 9., y + 17.),
                    t.dim,
                );
                txt(
                    ui,
                    x + 29.,
                    y + 17.,
                    if item.is_some() {
                        "图片详情"
                    } else {
                        "图库信息"
                    },
                    16.,
                    t.text,
                );
                y += 45.;
                if let Some(it) = item {
                    {
                        let saved = self.pictures.has(it);
                        if button(
                            ui,
                            t,
                            r(x + w - 85., y - 42., 85., 28.),
                            if saved {
                                "取消收藏"
                            } else {
                                "收藏图片"
                            },
                            saved,
                            true,
                        ) {
                            if let Err(e) = self.pictures.toggle(it) {
                                self.err = e.to_string()
                            }
                        }
                    }
                    let mut dims = "读取中".to_owned();
                    let preview = self.cache.get(&it.path, true);
                    let limit = (a.height() * 0.395).clamp(148., 320.);
                    let height = preview.as_ref().map_or(limit, |pic| {
                        (w * pic.dims[1] as f32 / pic.dims[0] as f32).clamp(104., limit)
                    });
                    let area = r(x, y, w, height);
                    ui.painter().rect_filled(area, 6, t.well);
                    if let Some(pic) = preview {
                        image(ui, &pic, area, false);
                        dims = format!("{} × {}", pic.dims[0], pic.dims[1]);
                    } else if self.cache.failed(&it.path, true) {
                        dims = "未知".into();
                        center(ui, area, "无法预览", 13., t.dim);
                    }
                    let preview_response =
                        ui.interact(area, ui.id().with("inspect_img"), Sense::click());
                    self.image_menu(&preview_response, it);
                    if preview_response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("打开原图")
                        .clicked()
                    {
                        self.result(windows::open(&it.path))
                    }
                    y += area.height() + 8.;
                    line(ui, r(x, y, w, 24.), &it.title, 15., t.text, "ititle");
                    y += 32.;
                    let ext = it
                        .path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_uppercase();
                    for (k, v) in [
                        ("游戏", game(it).to_owned()),
                        (
                            "发布",
                            it.released
                                .map(|d| d.to_string())
                                .unwrap_or_else(|| "未知".into()),
                        ),
                        ("角色", it.subject()),
                        ("乐队", name(&it.band).to_owned()),
                        (
                            "类型",
                            format!(
                                "{}  {}  #{}",
                                it.kind,
                                self.filters[if self.cross { 2 } else { self.idx }].grade(it),
                                it.code
                            ),
                        ),
                        ("尺寸", dims),
                        ("文件", format!("{ext}   ·   {}", size(it.size))),
                    ] {
                        txt(ui, x, y + 10., k, 13., t.dim);
                        line(ui, r(x + 47., y, w - 47., 20.), &v, 13., t.text, k);
                        y += 24.;
                    }
                    y += 10.;
                    if button(ui, t, r(x, y, w - 79., 32.), "打开原图", true, true) {
                        self.result(windows::open(&it.path))
                    }
                    if tool(
                        ui,
                        t,
                        r(x + w - 71., y, 32., 32.),
                        "folder",
                        "打开所在文件夹",
                        false,
                    ) {
                        if let Some(dir) = it.path.parent() {
                            self.result(windows::open(dir))
                        }
                    }
                    if tool(
                        ui,
                        t,
                        r(x + w - 34., y, 32., 32.),
                        "copy",
                        "复制文件路径",
                        false,
                    ) {
                        ui.ctx().copy_text(it.path.display().to_string())
                    }
                    y += 46.;
                }
                rule(ui, x, y, w, 1., t.stroke);
                y += 21.;
                if self.cross {
                    if let Some(dir) = item.and_then(|p| p.path.parent()) {
                        txt(ui, x, y, "图片位置", 13., t.dim);
                        line(
                            ui,
                            r(x, y + 10., w, 26.),
                            &dir.to_string_lossy(),
                            13.,
                            t.text,
                            "picture-dir",
                        );
                        y += 42.;
                    }
                    ui.allocate_space(vec2(w, y - ui.max_rect().top()));
                    return;
                }
                txt(ui, x, y, "保存位置", 13., t.dim);
                y += 10.;
                line(
                    ui,
                    r(x, y, w, 26.),
                    &s.root.to_string_lossy(),
                    13.,
                    t.text,
                    "iloc",
                );
                y += 35.;
                if button(ui, t, r(x, y, w, 30.), "更改目录", false, !s.running) {
                    self.change_dir(s)
                }
                y += 49.;
                icon(ui, "clock", pos2(x + 8., y), t.dim);
                line(
                    ui,
                    r(x + 24., y - 12., w - 24., 24.),
                    &due(s),
                    13.,
                    t.dim,
                    "itime",
                );
                y += 22.;
                ui.allocate_space(vec2(w, y - ui.max_rect().top()));
            });
    }

    fn gallery(&mut self, ui: &mut Ui, t: Ink, a: Rect, s: &mut State) -> Option<Task> {
        let mut task = None;

        let mut right = 0.;
        let mut light = false;
        let reveal = ui
            .ctx()
            .animate_bool_with_time(Id::new("detail-reveal"), self.details, 0.19);
        if reveal > 0. {
            let limit = (a.width() - self.rail.clamp(182., 420.) - 475.).clamp(233., 465.);
            right = if self.inspector_width == 0. {
                (a.width() * 0.235).clamp(233., 366.)
            } else {
                self.inspector_width
            }
            .clamp(233., limit);
            if self.details && reveal >= 0.999 {
                let handle = ui
                    .interact(
                        r(a.right() - right - 4., a.top() + 4., 9., a.height() - 8.),
                        Id::new("detail-width"),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::ResizeHorizontal)
                    .on_hover_text("拖动调整详情宽度，双击恢复默认");
                light = handle.hovered() || handle.dragged();
                if handle.dragged() {
                    right = (right - handle.drag_delta().x).clamp(233., limit);
                    self.inspector_width = right;
                }
                if handle.double_clicked() {
                    self.inspector_width = 0.;
                    self.preferences()
                } else if handle.drag_stopped() {
                    self.preferences()
                }
            }
        }
        let full_width = right;
        right *= reveal;
        let min = 166.;
        let max = (a.width() - right - 490.).clamp(195., 420.);
        let mut left = if self.rail == 0. {
            (a.width() * 0.174).clamp(182., 241.)
        } else {
            self.rail
        }
        .clamp(min, max);
        let split = ui
            .interact(
                r(a.left() + left - 4., a.top() + 4., 9., a.height() - 8.),
                Id::new("rail-width"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text("拖动调整宽度，双击恢复默认");
        if split.dragged() {
            left = (left + split.drag_delta().x).clamp(min, max);
            self.rail = left;
        }
        if split.double_clicked() {
            self.rail = 0.;
            self.preferences()
        } else if split.drag_stopped() {
            self.preferences()
        }
        let tx = a.left() + left;
        let end = a.right() - right;
        let y = a.top();
        let h = a.height();
        ui.painter()
            .rect_filled(r(a.left() + 1., y + 1., left - 1., h - 2.), 7, t.side);
        rule(ui, tx, y + 1., 1., h - 2., t.stroke);
        let view = if self.cross { 2 } else { self.idx };
        let local = s.photos.clone();
        let mut entries = local.iter().collect::<Vec<_>>();
        let alternate;
        if self.cross {
            let other = self.libs[1 - self.idx].lock().unwrap();
            alternate = other.photos.clone();
            let (old, new) = if s.on { (&*other, &*s) } else { (&*s, &*other) };
            self.filters[2].combined(old, new);
            entries.extend(alternate.iter());
        } else {
            self.filters[view].update(s.on, s.revision, &local);
        }
        self.tree(ui, t, r(a.left() + 1., y, left - 6., h), s, &entries);
        if self.filters[view].favorites_only {
            entries.retain(|p| self.pictures.has(p));
        }
        if button(
            ui,
            t,
            r(end - 217., y + 9., 60., 29.),
            if self.batch.enabled {
                "完成"
            } else {
                "多选"
            },
            self.batch.enabled,
            true,
        ) {
            self.batch = Batch {
                enabled: !self.batch.enabled,
                ..Default::default()
            };
        }
        let glow = ui.ctx().animate_bool_with_time(
            Id::new("rail-glow"),
            split.hovered() || split.dragged(),
            0.12,
        );
        ui.painter().rect_filled(
            r(tx - 1.5, y + h / 2. - 24., 3., 48.),
            2,
            if glow > 0. {
                t.accent.gamma_multiply(glow)
            } else {
                t.dim.gamma_multiply(0.4)
            },
        );
        for (i, k, label, active) in [
            (0, "panel", "详情面板", self.details),
            (1, "list", "列表视图", !self.grid),
            (2, "grid", "网格视图", self.grid),
            (
                3,
                if self.newest { "desc" } else { "asc" },
                "切换归档顺序",
                false,
            ),
        ] {
            if tool(
                ui,
                t,
                r(end - 42. - i as f32 * 35., y + 9., 31., 29.),
                k,
                label,
                active,
            ) {
                match i {
                    0 => self.details = !self.details,
                    1 => self.grid = false,
                    2 => self.grid = true,
                    _ => self.newest = !self.newest,
                }
                self.reset_scroll = true;
                self.preferences()
            }
        }
        if self.grid {
            let mut zoom = self.zoom;
            if button(
                ui,
                t,
                r(end - 286., y + 9., 29., 29.),
                "−",
                false,
                zoom > 124.,
            ) {
                zoom -= 16.;
            }
            if button(
                ui,
                t,
                r(end - 254., y + 9., 29., 29.),
                "+",
                false,
                zoom < 248.,
            ) {
                zoom += 16.;
            }
            if ui.is_enabled() && ui.rect_contains_pointer(r(tx, y, end - tx, h)) {
                ui.input(|input| {
                    for event in &input.events {
                        if let Event::MouseWheel {
                            delta,
                            modifiers,
                            unit,
                        } = event
                        {
                            if modifiers.ctrl && delta.y != 0. {
                                zoom += match unit {
                                    MouseWheelUnit::Line => delta.y * 16.,
                                    MouseWheelUnit::Point => delta.y * 0.4,
                                    MouseWheelUnit::Page => delta.y * 48.,
                                };
                            }
                        }
                    }
                });
            }
            zoom = zoom.round().clamp(124., 248.);
            if zoom != self.zoom {
                self.zoom = zoom;
                self.preferences();
            }
        }
        let f = &mut self.filters[view];
        let q = f
            .query
            .split_whitespace()
            .map(normalized)
            .collect::<Vec<_>>()
            .join(" ");
        let person_tabs = !f.band.is_empty() || self.cross && !f.person.is_empty();
        let favorite_action =
            !f.favorites_only && !f.person.is_empty() && palette::member(&f.person).is_some();
        if self.cross || f.kind == 2 {
            f.stage = 0;
        }
        let mut counts = f.available(&entries, &q);
        let mut tabs = 0.;
        if person_tabs {
            let opts: &[(usize, &str)] = if self.cross {
                &[
                    (0, "全部"),
                    (1, "卡面"),
                    (2, "Q 版小人"),
                    (3, "团员卡"),
                    (4, "快照"),
                ]
            } else if s.on {
                &[(1, "团员卡"), (2, "快照")]
            } else {
                &[(1, "卡面"), (2, "Q 版小人")]
            };
            if !self.cross && f.kind == 0 {
                f.kind = if counts[1] == 0 && counts[2] > 0 {
                    2
                } else {
                    1
                };
                counts = f.available(&entries, &q);
            }
            let width = end - tx - 28.;
            let wrap = favorite_action && self.cross && width < 570.;
            let cell = ((width - if favorite_action && !wrap { 108. } else { 0. })
                / opts.len() as f32)
                .min(125.);
            let start = tx + 14.;
            let offset = opts.iter().position(|(n, _)| *n == f.kind).unwrap_or(0) as f32;
            let anim = ui
                .ctx()
                .animate_value_with_time(Id::new(("kinds", view)), offset, 0.15);
            ui.painter()
                .rect_filled(r(start + cell * anim, y + 52., cell - 3., 30.), 5, t.active);
            for (pos, &(k, label)) in opts.iter().enumerate() {
                let rect = r(start + cell * pos as f32, y + 52., cell - 3., 30.);
                let resp = ui
                    .interact(rect, ui.id().with(("kind", view, k)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let selected = f.kind == k;
                if !selected && resp.hovered() {
                    ui.painter().rect_filled(rect, 5, t.hover);
                }
                let value = format!("{}  {}", label, counts[k]);
                let display = if value.chars().count() as f32 * 10. + 10. > cell {
                    label
                } else {
                    &value
                };
                center(
                    ui,
                    rect,
                    display,
                    13.,
                    if selected { t.accent } else { t.dim },
                );
                if resp.on_hover_text(value.clone()).clicked() {
                    f.kind = k;
                    f.stage = 0;
                    f.selected.clear();
                    self.reset_scroll = true;
                    f.available(&entries, &q);
                }
            }
            tabs = 39.;
            if favorite_action {
                let saved = self.favorites.contains(identity(&f.person));
                if button(
                    ui,
                    t,
                    r(end - 113., y + 52. + if wrap { 36. } else { 0. }, 98., 29.),
                    if saved {
                        "取消收藏"
                    } else {
                        "收藏角色"
                    },
                    saved,
                    true,
                ) {
                    if let Err(e) = save_favorites(&mut self.favorites, &f.person) {
                        self.err = e.to_string()
                    }
                }
                if wrap {
                    tabs += 36.;
                }
            }
        }
        let prior_order = f.order;
        let (bar, changed) = f.bar(
            ui,
            t,
            r(tx + 14., y + 54. + tabs, end - tx - 28., 31.),
            s.on || self.cross,
        );
        if f.order >= 3 && prior_order != f.order {
            for idx in [1, 0] {
                if (self.cross || idx == self.idx)
                    && entries
                        .iter()
                        .any(|p| p.released.is_none() && (game(p) == "交织的乐章") == (idx == 0))
                {
                    self.queued.push((idx, Task::Dates));
                }
            }
        }
        let mut shift = tabs + bar;
        if changed {
            self.reset_scroll = true;
            f.selected.clear();
        }
        let has_filters = !f.grades.is_empty() || f.stage != 0;
        let no_saved = f.favorites_only && entries.is_empty();
        let mut items: Vec<&Photo> = entries.into_iter().filter(|p| f.accept(p, &q)).collect();
        if self.newest {
            items.reverse()
        }
        f.sort(&mut items);
        if ui
            .ctx()
            .input(|i| i.modifiers.command && i.key_pressed(Key::A))
            && !ui.ctx().wants_keyboard_input()
        {
            self.batch.enabled = true;
        }
        if self.batch.enabled {
            task = self.batch.toolbar(
                ui,
                t,
                r(tx + 14., y + 54. + shift, end - tx - 28., 31.),
                &items,
                !s.running && !s.blocked,
            );
            shift += 36.;
        }
        let title = if f.favorites_only && f.person.is_empty() {
            "我的收藏"
        } else if !f.person.is_empty() {
            &f.person
        } else if !q.is_empty() {
            "搜索结果"
        } else if !f.band.is_empty() {
            name(&f.band)
        } else if f.kind > 0 {
            if self.cross {
                ["卡面", "Q 版小人", "团员卡", "快照"][f.kind - 1]
            } else {
                labels(s.on)[f.kind - 1]
            }
        } else {
            "全部图片"
        };
        line(
            ui,
            r(
                tx + 16.,
                y + 10.,
                end - tx - if self.grid { 308. } else { 240. },
                27.,
            ),
            &format!("{title}    ·    {} 张", items.len()),
            15.,
            t.text,
            "galleryname",
        );
        rule(ui, tx + 1., y + 47., end - tx - 1., 1., t.stroke);
        let area = r(tx + 9., y + 55. + shift, end - tx - 18., h - 62. - shift);
        if items.is_empty() {
            let m = area.center();
            let empty = s.photos.is_empty() && !self.cross && !f.favorites_only;
            let msg = if no_saved {
                "暂无收藏图片"
            } else if s.running {
                "正在整理图库"
            } else if s.blocked {
                "请检查图库目录"
            } else if empty {
                "还没有归档图片"
            } else if has_filters {
                "没有符合筛选条件的图片"
            } else if person_tabs && q.is_empty() {
                if self.cross {
                    match f.kind {
                        1 => "当前分类暂无卡面",
                        2 => "当前分类暂无 Q 版小人",
                        3 => "当前分类暂无团员卡",
                        4 => "当前分类暂无快照",
                        _ => "当前分类暂无图片",
                    }
                } else {
                    match (s.on, f.kind) {
                        (false, 1) => "当前分类暂无卡面",
                        (false, _) => "当前分类暂无 Q 版小人",
                        (true, 1) => "当前分类暂无团员卡",
                        (true, _) => "当前分类暂无快照",
                    }
                }
            } else {
                "没有匹配的图片"
            };
            ui.painter().circle_filled(m - vec2(0., 61.), 28., t.active);
            icon(
                ui,
                if empty { "image" } else { "search" },
                m - vec2(0., 61.),
                t.accent,
            );
            center(
                ui,
                Rect::from_center_size(m - vec2(0., 9.), vec2(200., 23.)),
                msg,
                18.,
                t.text,
            );
            center(
                ui,
                Rect::from_center_size(m + vec2(0., 21.), vec2(250., 25.)),
                if no_saved {
                    "点击缩略图上的星标，收藏单张图片"
                } else if empty {
                    if s.on {
                        "交织的乐章  ·  团员卡与快照"
                    } else {
                        "少女乐团派对  ·  卡面与 Q 版小人"
                    }
                } else if has_filters {
                    "可调整星级、稀有度或特训状态"
                } else if person_tabs && q.is_empty() {
                    "可切换上方分类查看其他图片"
                } else {
                    "试试其他关键词或切换乐队"
                },
                13.,
                t.dim,
            );
            if !no_saved
                && !s.running
                && (!person_tabs || !q.is_empty() || empty || has_filters)
                && button(
                    ui,
                    t,
                    Rect::from_center_size(m + vec2(0., 67.), vec2(128., 33.)),
                    if s.blocked {
                        "选择目录"
                    } else if empty {
                        "开始归档"
                    } else {
                        "清除筛选"
                    },
                    true,
                    true,
                )
            {
                if s.blocked {
                    self.change_dir(s)
                } else if empty {
                    task = Some(Task::Sync(false))
                } else {
                    if has_filters {
                        self.filters[view].grades.clear();
                        self.filters[view].stage = 0;
                    } else {
                        if self.filters[view].favorites_only {
                            self.filters[view].query.clear()
                        } else {
                            self.filters[view].reset();
                        }
                    }
                    self.reset_scroll = true
                }
            }
        } else {
            let mut active_path = self.filters[view].selected.clone();
            let sel = &mut active_path;
            if !items.iter().any(|p| p.path == *sel) {
                *sel = items[0].path.clone();
            }
            let cols = if self.grid {
                (area.width() / self.zoom).floor().max(1.) as usize
            } else {
                1
            };
            let cw = (area.width() - 8.) / cols as f32;
            let height = if self.grid {
                (cw * 0.74).clamp(98., 196.) + 54.
            } else {
                55.
            };
            let mut child = ui.new_child(UiBuilder::new().max_rect(area));
            child.spacing_mut().item_spacing.y = 0.;
            let mut scroll = ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("tiles", self.idx));
            if std::mem::take(&mut self.reset_scroll) {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            let mut open = None;
            scroll.show_rows(
                &mut child,
                height,
                items.len().div_ceil(cols),
                |ui, range| {
                    for row in range {
                        let (_, rr) = ui.allocate_space(vec2(cw * cols as f32, height));
                        for col in 0..cols {
                            let k = row * cols + col;
                            let Some(it) = items.get(k) else { break };
                            let a = r(
                                rr.left() + cw * col as f32 + 3.,
                                rr.top() + 3.,
                                cw - 6.,
                                height - 6.,
                            );
                            let resp = ui
                                .interact(a, ui.id().with(("tile", k)), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            self.image_menu(&resp, it);
                            if resp.clicked() || resp.double_clicked() {
                                let modifiers = ui.input(|i| i.modifiers);
                                if self.batch.enabled || modifiers.command || modifiers.shift {
                                    if !self.batch.enabled {
                                        self.batch.enabled = true;
                                        if let Some(first) =
                                            items.iter().position(|p| p.path == *sel)
                                        {
                                            if first != k {
                                                self.batch.pick(&items, first, false);
                                            }
                                        }
                                    }
                                    if !resp.double_clicked() {
                                        self.batch.pick(&items, k, modifiers.shift);
                                    }
                                }
                                *sel = it.path.clone()
                            }
                            if resp.double_clicked() && !self.batch.enabled {
                                open = Some(it.path.clone())
                            }
                            let active = if self.batch.enabled {
                                self.batch.paths.contains(&it.path)
                            } else {
                                it.path == *sel
                            };
                            if active || resp.hovered() {
                                ui.painter().rect(
                                    a,
                                    7,
                                    if active { t.active } else { t.hover },
                                    Stroke::new(1.0_f32, if active { t.accent } else { t.stroke }),
                                    StrokeKind::Inside,
                                );
                            }
                            let pic_area = if self.grid {
                                a.shrink(5.)
                                    .shrink2(vec2(0., 21.))
                                    .translate(vec2(0., -21.))
                            } else {
                                r(a.left() + 6., a.top() + 4., 62., 41.)
                            };
                            ui.painter().rect_filled(pic_area, 5, t.well);
                            if let Some(pic) = self.cache.get(&it.path, false) {
                                image(ui, &pic, pic_area, self.grid && it.kind != "Q 版小人")
                            } else if self.cache.failed(&it.path, false) {
                                center(ui, pic_area, "无预览", 12., t.dim)
                            } else {
                                icon(ui, "image", pic_area.center(), t.dim)
                            }
                            if self.batch.enabled {
                                let b = r(pic_area.left() + 3., pic_area.top() + 3., 18., 18.);
                                ui.painter().rect(
                                    b,
                                    4,
                                    if active { t.button } else { t.panel },
                                    Stroke::new(1.0_f32, t.stroke),
                                    StrokeKind::Inside,
                                );
                                if active {
                                    ui.painter().add(Shape::line(
                                        vec![
                                            b.min + vec2(4., 9.),
                                            b.min + vec2(8., 13.),
                                            b.min + vec2(14., 5.),
                                        ],
                                        Stroke::new(2.0_f32, WHITE),
                                    ));
                                }
                            }
                            if self.cross && self.grid {
                                let tag = r(pic_area.right() - 89., pic_area.top() + 4., 85., 21.);
                                ui.painter()
                                    .rect_filled(tag, 4, t.panel.gamma_multiply(0.94));
                                center(ui, tag, game(it), 11.5, t.text);
                            }
                            if ui.rect_contains_pointer(a) && ui.is_enabled() {
                                let star = if self.grid {
                                    r(pic_area.right() - 30., pic_area.bottom() - 30., 28., 28.)
                                } else {
                                    r(a.right() - 112., a.center().y - 14., 28., 28.)
                                };
                                let saved = self.pictures.has(it);
                                let action = ui
                                    .interact(
                                        star,
                                        ui.id().with(("star", &it.path)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(if saved {
                                        "取消收藏图片"
                                    } else {
                                        "收藏图片"
                                    });
                                ui.painter().rect_filled(
                                    star,
                                    6,
                                    if action.hovered() {
                                        t.active
                                    } else {
                                        t.panel.gamma_multiply(0.95)
                                    },
                                );
                                center(
                                    ui,
                                    star,
                                    if saved { "★" } else { "☆" },
                                    19.,
                                    if saved { t.accent } else { t.text },
                                );
                                if action.clicked() {
                                    if let Err(e) = self.pictures.toggle(it) {
                                        self.err = e.to_string()
                                    }
                                    ui.ctx().request_repaint();
                                }
                            }
                            let x = if self.grid {
                                a.left() + 8.
                            } else {
                                a.left() + 79.
                            };
                            let y = a.bottom() - 43.;
                            let title_width = if self.grid {
                                a.right() - x - 6.
                            } else {
                                a.right() - x - 117.
                            };
                            line(
                                ui,
                                r(x, y, title_width, 21.),
                                &it.title,
                                13.7,
                                t.text,
                                "atitle",
                            );
                            let by = if self.cross && !self.grid {
                                format!("{} · {}", game(it), it.subject())
                            } else {
                                it.subject()
                            };
                            line(
                                ui,
                                r(x, y + 20., title_width, 19.),
                                &format!(
                                    "{}  #{}   {}",
                                    self.filters[if self.cross { 2 } else { self.idx }].grade(it),
                                    it.code,
                                    by
                                ),
                                12.,
                                t.dim,
                                "aby",
                            );
                            if !self.grid {
                                right_txt(
                                    ui,
                                    a.right() - 10.,
                                    a.center().y,
                                    &size(it.size),
                                    13.,
                                    t.dim,
                                )
                            }
                            resp.on_hover_text(
                                it.path.file_name().unwrap_or_default().to_string_lossy(),
                            );
                        }
                    }
                },
            );
            self.filters[view].selected = active_path;
            if let Some(path) = open {
                self.result(windows::open(&path))
            }
        }
        if right > 2. {
            ui.painter()
                .rect_filled(r(end + 1., y + 1., right - 2., h - 2.), 7, t.side);
            rule(ui, end, y + 1., 1., h - 2., t.stroke);
            ui.painter().rect_filled(
                r(end - 1.5, y + h / 2. - 24., 3., 48.),
                2,
                if light {
                    t.accent
                } else {
                    t.dim.gamma_multiply(0.4)
                },
            );
            let item = items
                .iter()
                .find(|p| p.path == self.filters[view].selected)
                .copied();
            let mut pane = ui.new_child(
                UiBuilder::new()
                    .id_salt("details-in")
                    .max_rect(r(end, y, full_width, h)),
            );
            pane.set_clip_rect(ui.clip_rect().intersect(r(end, y, right, h)));
            pane.set_opacity(reveal * ui.opacity());
            if reveal < 0.99 {
                pane.disable()
            }
            self.inspector(&mut pane, t, r(end, y, full_width, h), s, item);
        }
        task
    }
    fn logs(&mut self, ui: &mut Ui, t: Ink, a: Rect, s: &State) {
        let mut child = ui.new_child(UiBuilder::new().max_rect(a.shrink(10.)));
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("logs", s.on, self.page))
            .show_rows(&mut child, 29., s.rows.len(), |ui, range| {
                for k in range {
                    let (time, msg) = &s.rows[k];
                    let (_, rr) = ui.allocate_space(vec2(a.width() - 34., 29.));
                    let c = if msg.contains("待复查") || msg.contains("失败") {
                        RED
                    } else {
                        t.dim
                    };
                    if k % 2 == 1 {
                        ui.painter().rect_filled(rr, 3, t.side);
                    }
                    txt(ui, rr.left() + 9., rr.center().y, time, 13., t.dim);
                    line(
                        ui,
                        r(rr.left() + 94., rr.top(), rr.width() - 100., 29.),
                        msg,
                        13.5,
                        if c == RED { c } else { t.text },
                        &format!("log{k}"),
                    );
                }
            });
    }
    fn other(&mut self, ui: &mut Ui, t: Ink, a: Rect, s: &mut State) -> Option<Task> {
        let x = a.left() + 25.;
        let y = a.top() + 28.;
        let end = a.right() - 25.;
        let b = end - x;
        let mut job = None;
        let title = if !self.cross {
            "当前任务"
        } else if s.on {
            "交织的乐章"
        } else {
            "少女乐团派对"
        };
        txt(ui, x, y, title, 18., t.text);
        right_txt(ui, end, y, &format!("本轮新增  {} 张", s.delta), 14., t.dim);
        line(
            ui,
            r(x, y + 24., b - 76., 26.),
            &s.note,
            14.,
            if s.warn { RED } else { t.text },
            "progress",
        );
        right_txt(
            ui,
            end,
            y + 37.,
            &format!("{:.0} %", s.pct * 100.),
            14.,
            t.accent,
        );
        ui.painter().rect_filled(r(x, y + 61., b, 5.), 3, t.well);
        if s.pct > 0. {
            ui.painter()
                .rect_filled(r(x, y + 61., b * s.pct, 5.), 3, t.accent);
        }
        if button(
            ui,
            t,
            r(x, y + 88., 114., 32.),
            "全量复查",
            false,
            !s.running && !s.blocked,
        ) {
            job = Some(Task::Sync(true))
        }
        if button(
            ui,
            t,
            r(x + 125., y + 88., 114., 32.),
            "按团打包",
            false,
            !s.running && !s.blocked,
        ) {
            job = Some(Task::Pack)
        }
        if button(
            ui,
            t,
            r(x + 250., y + 88., 130., 32.),
            "补充发布日期",
            false,
            !s.running && !s.blocked && !s.photos.is_empty(),
        ) {
            job = Some(Task::Dates);
        }
        if !self.cross {
            right_txt(ui, end, y + 104., &due(s), 14., t.dim);
        }
        rule(ui, x, y + 141., b, 1., t.stroke);
        txt(ui, x, y + 166., "活动记录", 15., t.text);
        if self.cross {
            right_txt(ui, end, y + 166., &due(s), 13., t.dim);
        } else {
            right_txt(ui, end, y + 166., "本次运行  ·  最近 220 条", 13., t.dim);
        }
        self.logs(ui, t, r(x - 9., y + 177., b + 18., a.height() - 220.), s);

        job
    }
    fn about(&self, ui: &mut Ui, t: Ink, a: Rect) {
        box_at(ui, a, t.panel, t.stroke);
        let x = a.left() + 25.;
        let y = a.top() + 22.;
        let b = a.width() - 50.;
        ui.painter().image(
            self.logo.id(),
            r(x, y + 6., 58., 58.),
            r(0., 0., 1., 1.),
            WHITE,
        );
        txt(ui, x + 76., y + 20., "邦邦图库   Band Gallery", 23., t.text);
        txt(ui, x + 76., y + 50., crate::update::VERSION, 14., t.dim);
        rule(ui, x, y + 92., b, 1., t.stroke);
        for (i, (k, v)) in [
            ("少女乐团派对资料来源", "https://bandori.party/cards/"),
            ("交织的乐章资料来源", "https://haneoka.org/intl/ja/"),
            (
                "使用说明",
                "非官方个人图库工具。请遵守来源站点规则与素材权利要求。",
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = y + 125. + i as f32 * 44.;
            txt(ui, x, y, k, 14., t.dim);
            if v.starts_with("https://") {
                let a = ui.painter().text(
                    pos2(x + 182., y),
                    Align2::LEFT_CENTER,
                    *v,
                    FontId::proportional(14.),
                    t.accent,
                );
                let link = ui
                    .interact(a, ui.id().with(("source", i)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if link.hovered() {
                    rule(ui, a.left(), a.bottom(), a.width(), 1., t.accent);
                }
                if link.clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(*v));
                }
            } else {
                txt(ui, x + 182., y, v, 14., t.text);
            }
        }
    }
    fn update_popup(&mut self, ctx: &Context) {
        let Some(v) = self.updater.release.clone() else {
            return;
        };
        let mut dismiss = false;
        let resp = Modal::new(Id::new("software-update")).show(ctx, |ui| {
            ui.set_width(440.);
            ui.spacing_mut().item_spacing.y = 12.;
            ui.heading(format!("邦邦图库  v{}", v.version));
            if let Some(folder) = self.updater.folder.clone() {
                ui.label(&self.updater.message);
                if ui.button("重试安装").clicked() {
                    self.updater.pending = true;
                    dismiss = true;
                }
                ui.label(folder.display().to_string());
                if ui.button("打开下载目录").clicked() {
                    self.result(windows::open(&folder))
                }
            } else {
                ScrollArea::vertical().max_height(182.).show(ui, |ui| {
                    ui.label(&v.notes);
                });
                ui.label(format!(
                    "从 GitHub 下载  ·  {}  ·  {}",
                    size(v.len),
                    if self.updater.restart {
                        "安装完成后重启"
                    } else {
                        "安装完成后退出"
                    }
                ));
                ui.label("图库任务结束后安装，保留原有设置和图片。");
                if ui.button("立即更新").clicked() {
                    self.updater.start(ctx, true, true);
                    dismiss = true
                }
            }
            if ui.button("关闭").clicked() {
                dismiss = true
            }
        });
        if dismiss || resp.should_close() {
            self.updater.popup = false
        }
    }
    fn edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let lib = &self.libs[ed.idx];
        let on = ed.idx == 0;
        let mut finish = false;
        let mut job = None;
        let modal = Modal::new(Id::new("edit")).show(ctx, |ui| {
            ui.set_width(510.);
            ui.spacing_mut().item_spacing.y = 12.;
            ui.heading(if on {
                "交织的乐章  ·  图库目录"
            } else {
                "少女乐团派对  ·  图库目录"
            });
            ui.label("输入完整路径，或选择包含现有索引的图库文件夹。");
            ui.horizontal(|ui| {
                ui.add_sized([405., 34.], TextEdit::singleline(&mut ed.path));
                if ui.button("浏览…").clicked() {
                    if let Some(p) = windows::browse(self.hwnd) {
                        ed.path = p.to_string_lossy().into_owned()
                    }
                }
            });
            ui.checkbox(&mut ed.copy, "同时复制已归档图片和索引，保留原件");
            ui.label(if ed.copy {
                "复制后会校验内容。遇到同名不同内容的文件时停止，不覆盖。"
            } else {
                "只切换保存位置。切换到空目录后，更新时将从头下载。"
            });
            if !ed.error.is_empty() {
                ui.colored_label(RED, &ed.error);
            }
            ui.horizontal(|ui| {
                if ui.button("恢复默认").clicked() {
                    ed.path = default_dir(on).display().to_string()
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(Button::new(RichText::new("  保存  ").color(WHITE)).fill(BLUE))
                        .clicked()
                    {
                        let other = self.libs[1 - ed.idx].lock().unwrap().root.clone();
                        let src = lib.lock().unwrap().root.clone();
                        match normalize(&ed.path).and_then(|p| {
                            validate(&p, on, &other, ed.copy.then_some(src.as_path()))?;
                            Ok(p)
                        }) {
                            Ok(p) => {
                                job = Some(Task::Move(p, ed.copy, other));
                                finish = true
                            }
                            Err(e) => ed.error = e.to_string(),
                        }
                    }
                    if ui.button("取消").clicked() {
                        finish = true
                    }
                });
            });
        });
        if finish || modal.should_close() {
            lib.lock().unwrap().editing = false;
            self.editor = None;
            if let Some(j) = job {
                launch(lib, ctx, j)
            }
        }
    }

    fn edges(&self, ui: &mut Ui, w: f32, h: f32) {
        use ResizeDirection::*;
        if ui.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        for (i, (a, d, cur)) in [
            (r(7., 0., w - 14., 4.), North, CursorIcon::ResizeVertical),
            (
                r(7., h - 4., w - 14., 4.),
                South,
                CursorIcon::ResizeVertical,
            ),
            (r(0., 7., 4., h - 14.), West, CursorIcon::ResizeHorizontal),
            (
                r(w - 4., 7., 4., h - 14.),
                East,
                CursorIcon::ResizeHorizontal,
            ),
            (r(0., 0., 7., 7.), NorthWest, CursorIcon::ResizeNwSe),
            (r(w - 7., h - 7., 7., 7.), SouthEast, CursorIcon::ResizeNwSe),
            (r(w - 7., 0., 7., 7.), NorthEast, CursorIcon::ResizeNeSw),
            (r(0., h - 7., 7., 7.), SouthWest, CursorIcon::ResizeNeSw),
        ]
        .into_iter()
        .enumerate()
        {
            let resp = ui
                .interact(a, ui.id().with(("border", i)), Sense::drag())
                .on_hover_cursor(cur);
            if resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(d));
            }
        }
    }
    pub fn paint(&mut self, ctx: &Context) {
        let dark = match self.mode {
            1 => false,
            2 => true,
            _ => ctx.system_theme() == Some(Theme::Dark),
        };
        let t = Ink::new(if dark { 1. } else { 0. });
        if self.style != Some(dark) {
            ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
            let mut style = Style {
                visuals: if dark {
                    Visuals::dark()
                } else {
                    Visuals::light()
                },
                ..Default::default()
            };
            style.spacing.interact_size.y = 30.;
            style.spacing.button_padding = vec2(12., 6.);
            style.visuals.selection.bg_fill = t.active;
            style.visuals.selection.stroke.color = t.accent;
            style.visuals.panel_fill = t.panel;
            style.visuals.override_text_color = Some(t.text);
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            ctx.set_style(style);
            self.style = Some(dark)
        }
        let t = Ink::new(ctx.animate_bool_with_time(Id::new("dark-theme"), dark, 0.18));
        self.updater.tick(
            ctx,
            !self.first_launch && !self.closing && self.wizard.is_none(),
        );
        if self.updater.pending
            && !self.closing
            && !self.ask_close
            && self.editor.is_none()
            && self.wizard.is_none()
            && self.err.is_empty()
        {
            let mut a = self.libs[0].lock().unwrap();
            let mut b = self.libs[1].lock().unwrap();
            if !a.running && !b.running && !a.editing && !b.editing {
                self.updater.pending = false;
                if let (Some(folder), Some(release)) = (&self.updater.folder, &self.updater.release)
                {
                    match crate::install::prepare(
                        folder,
                        release,
                        self.updater.restart,
                        self.updater.rollback,
                    ) {
                        Ok(()) => {
                            a.editing = true;
                            b.editing = true;
                            self.closing = true;
                        }
                        Err(e) => {
                            self.updater.message = format!("无法自动安装 · {e}");
                            self.updater.popup = true;
                        }
                    }
                }
            }
        }
        let view = if self.cross { 2 } else { self.idx };
        let selected = if self.wizard.is_none() && self.page < 2 {
            self.filters[view].band.as_str()
        } else {
            ""
        };
        let person = if self.wizard.is_none() && self.page < 2 {
            self.filters[view].person.as_str()
        } else {
            ""
        };
        let t = palette::animate(ctx, t, selected, person, dark);
        self.cache.begin();
        let active = |libs: &[Library; 2]| libs.iter().any(|l| l.lock().unwrap().running);
        ctx.request_repaint_after(Duration::from_secs(1));
        let native_close = ctx.input(|i| i.viewport().close_requested());
        if native_close {
            self.request_close(windows::take_exit());
            if !self.closing || active(&self.libs) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose)
            }
        }
        if self.closing && !active(&self.libs) && !native_close {
            ctx.send_viewport_cmd(ViewportCommand::Close)
        }
        for (i, l) in self.libs.iter().enumerate() {
            self.meters[i].record(&l.lock().unwrap())
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(t.bg))
            .show(ctx, |ui| {
                let w = ui.max_rect().width();
                let h = ui.max_rect().height();
                let mut mesh = Mesh::default();
                for (pt, col) in [
                    (pos2(0., 0.), t.bg),
                    (pos2(w, 0.), t.bg),
                    (pos2(w, h), t.base),
                    (pos2(0., h), t.base),
                ] {
                    mesh.colored_vertex(pt, col)
                }
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                ui.painter().add(Shape::mesh(mesh));
                if self.editor.is_some() || self.ask_close || self.closing || !self.err.is_empty() {
                    ui.disable()
                }
                ui.visuals_mut().selection.bg_fill = t.active;
                ui.visuals_mut().selection.stroke.color = t.accent;
                self.header(ui, t, w);
                let entrance = arrival(
                    ctx,
                    Id::new("page-change"),
                    if self.wizard.is_some() {
                        10
                    } else {
                        self.page * 2 + self.idx
                    },
                );
                ui.set_opacity(0.52 + 0.48 * entrance);
                if self.wizard.is_some() {
                    self.wizard_page(ui, t, w, h);
                    self.edges(ui, w, h);
                    return;
                }
                if self.page == 2 {
                    self.settings_page(ui, t, w, h);
                    self.edges(ui, w, h);
                    return;
                }
                let lib = self.libs[self.idx].clone();
                let mut s = lib.lock().unwrap();
                {
                    let merged = if self.cross {
                        let count = self.libs[1 - self.idx].lock().unwrap().photos.len();
                        Some(if s.on {
                            (count, s.photos.len())
                        } else {
                            (s.photos.len(), count)
                        })
                    } else {
                        None
                    };
                    self.meters[self.idx].draw(ui, t, w, &s, merged);
                }
                let top = 163.;
                let a = r(12., top, w - 24., h - top - 33.);
                box_at(ui, a, t.panel, t.stroke);
                let task = if self.page == 0 {
                    self.gallery(ui, t, a, &mut s)
                } else if self.cross && self.page == 1 {
                    let mid = a.center().x;
                    rule(ui, mid, a.top() + 10., 1., a.height() - 20., t.stroke);
                    let other_lib = self.libs[1 - self.idx].clone();
                    let mut other = other_lib.lock().unwrap();
                    let (old, new) = if s.on {
                        (&mut *other, &mut *s)
                    } else {
                        (&mut *s, &mut *other)
                    };
                    for (idx, state) in [(1, old), (0, new)] {
                        let x = if idx == 1 { a.left() } else { mid };
                        let pane = r(x, a.top(), a.width() / 2., a.height());
                        let mut child = ui
                            .new_child(UiBuilder::new().id_salt(("task-pane", idx)).max_rect(pane));
                        if let Some(task) = self.other(&mut child, t, pane, state) {
                            self.queued.push((idx, task));
                        }
                    }
                    None
                } else {
                    self.other(ui, t, a, &mut s)
                };
                let summary = |state: &State| {
                    if state.running {
                        format!(
                            "{}   {:.0}%    ·    {}",
                            state.action,
                            state.pct * 100.,
                            state.note
                        )
                    } else {
                        state.note.clone()
                    }
                };
                let (status, warn, running, pct, schedule) = if self.cross {
                    let other = self.libs[1 - self.idx].lock().unwrap();
                    let (old, new) = if s.on { (&*other, &*s) } else { (&*s, &*other) };
                    let report = |state: &State| {
                        if state.running {
                            format!("{} {:.0}%", state.action, state.pct * 100.)
                        } else {
                            state.note.chars().take(16).collect::<String>()
                        }
                    };
                    let status = format!(
                        "少女乐团派对  {}    ·    交织的乐章  {}",
                        report(old),
                        report(new)
                    );
                    let count = old.running as usize + new.running as usize;
                    let pct = [old, new]
                        .iter()
                        .filter(|v| v.running)
                        .map(|v| v.pct)
                        .sum::<f32>()
                        / count.max(1) as f32;
                    (
                        status,
                        old.warn || new.warn,
                        count > 0,
                        pct,
                        "合并展示".to_owned(),
                    )
                } else {
                    (summary(&s), s.warn, s.running, s.pct, due(&s))
                };
                let y = h - 17.;
                ui.painter().circle_filled(
                    pos2(22., y),
                    3.3,
                    if warn {
                        RED
                    } else if running {
                        t.accent
                    } else {
                        rgb(0x17a67e)
                    },
                );
                let due_rect = ui.painter().text(
                    pos2(w - 94., y),
                    Align2::RIGHT_CENTER,
                    schedule,
                    FontId::proportional(12.5),
                    t.dim,
                );
                let split = due_rect.left() - 15.;
                rule(ui, split, y - 6., 1., 12., t.stroke);
                let rate = if self.cross {
                    self.meters[0].speed + self.meters[1].speed
                } else {
                    self.meters[self.idx].speed
                };
                let speed_rect = ui.painter().text(
                    pos2(split - 15., y),
                    Align2::RIGHT_CENTER,
                    format!("下载速度  {}/s", size(rate)),
                    FontId::proportional(12.5),
                    if rate > 0 { t.accent } else { t.dim },
                );
                line(
                    ui,
                    r(34., y - 11., speed_rect.left() - 52., 22.),
                    &status,
                    12.5,
                    if warn { RED } else { t.dim },
                    "bottom",
                );

                rule(ui, w - 79., y - 6., 1., 12., t.stroke);
                right_txt(
                    ui,
                    w - 16.,
                    y,
                    concat!("v", env!("CARGO_PKG_VERSION")),
                    12.5,
                    t.dim,
                );
                if running {
                    rule(ui, 16., h - 35., (w - 32.) * pct, 2., t.accent)
                }
                drop(s);
                for (idx, work) in std::mem::take(&mut self.queued) {
                    let lib = &self.libs[idx];
                    let state = lib.lock().unwrap();
                    if state.running || state.editing || state.blocked {
                        if !matches!(work, Task::Dates) {
                            self.err = "目标图库正忙或目录不可用，请稍后重试".into();
                        }
                        continue;
                    }
                    drop(state);
                    if !self.cross && !matches!(work, Task::Dates) {
                        self.idx = idx;
                    }
                    launch(lib, ctx, work);
                }
                if let Some(j) = task {
                    launch(&lib, ctx, j)
                }
                self.edges(ui, w, h);
            });
        if std::mem::take(&mut self.show_wizard) {
            self.wizard = Wizard::start(&self.libs, false, self.mode);
            let again = std::mem::take(&mut self.again);
            if let Some(w) = &mut self.wizard {
                w.full = again
            }
            if self.wizard.is_none() {
                self.err = "请暂停两个图库的任务后再修改下载范围。".into()
            }
        }
        self.edit(ctx);
        if !self.err.is_empty() {
            let mut done = false;
            let modal = Modal::new(Id::new("err")).show(ctx, |ui| {
                ui.set_width(380.);
                ui.heading("操作未完成");
                ui.label(&self.err);
                done = ui.button("关闭").clicked();
            });
            if done || modal.should_close() {
                self.err.clear()
            }
        }
        if self.updater.popup
            && self.editor.is_none()
            && self.wizard.is_none()
            && !self.ask_close
            && !self.closing
            && self.err.is_empty()
        {
            self.update_popup(ctx);
        }
        if self.ask_close {
            self.close_dialog(ctx)
        }
        if self.closing {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if self.closing {
            Modal::new(Id::new("exit")).show(ctx, |ui| {
                ui.spinner();
                ui.label("正在停止任务，完成后自动退出。");
            });
        }
    }
}
#[cfg(windows)]
impl eframe::App for Gallery {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.paint(ctx);
        crate::install::notify();
    }
}

#[cfg(test)]
mod filter_checks {
    use super::*;
    #[test]
    fn official_members() {
        let names = include_str!("people.txt")
            .lines()
            .map(|x| x.split_whitespace().next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 60);
        for band in names.chunks(5) {
            let mut order = band.to_vec();
            order.push("多人");
            order.reverse();
            order.sort_by_key(|x| member_order(x));
            assert_eq!(&order[..5], band);
            assert_eq!(order[5], "多人");
        }
        assert!(member_order("千早愛音") < member_order("要楽奈"));
    }
    #[test]
    fn rarity_and_training() {
        let make = |s: &str| Photo::new(PathBuf::from(format!("08. MyGO!!!!!/要楽奈/{s}.png")), 10);
        let photos = [
            make("カードイラスト/[0001][★3][要楽奈] A (特訓前)"),
            make("カードイラスト/[0002][★5][要楽奈] B (特訓後)"),
            make("ちびキャラ/[0002][要楽奈] B (01)"),
            make("ちびキャラ/[0003][要楽奈] C (01)"),
        ];
        let mut f = Filter::default();
        f.update(false, 1, &photos);
        assert_eq!(f.grade(&photos[2]), "★5");
        assert_eq!(f.grade(&photos[3]), "未知");
        f.grades.extend(["★3".into(), "★5".into()]);
        assert_eq!(photos.iter().filter(|p| f.accept(p, "")).count(), 3);
        f.stage = 2;
        assert_eq!(photos.iter().filter(|p| f.accept(p, "要楽奈")).count(), 1);
        f.order = 1;
        let mut refs = photos.iter().collect::<Vec<_>>();
        f.sort(&mut refs);
        assert_eq!(refs[0].code, "0002");
        assert_eq!(refs[3].code, "0003");
        let on = [
            make("カード/[0004][BD][要楽奈] C"),
            make("スナップ/[0005][SSR][要楽奈] Test"),
            make("スナップ/[0006][R][要楽奈] Rain"),
        ];
        let mut g = Filter::default();
        g.update(true, 1, &on);
        assert_eq!(g.levels, ["R", "SSR", "BD"]);
        g.grades.insert("SSR".into());
        assert!(g.accept(&on[1], "test"));
        assert!(!g.accept(&on[0], ""));
    }
}

#[test]
fn release_sort_keeps_unknown_last() {
    let mut old = Photo::new("a/要楽奈/カードイラスト/[0002] Old.png".into(), 1);
    let mut new = Photo::new("b/要楽奈/カード/[0001] New.png".into(), 1);
    let unknown = Photo::new("c/要楽奈/スナップ/[0003] Unknown.png".into(), 1);
    old.released = Some(time::Date::from_ordinal_date(2025, 1).unwrap());
    new.released = Some(time::Date::from_ordinal_date(2026, 1).unwrap());
    let mut rows = vec![&unknown, &old, &new];
    let mut f = Filter::default();
    f.order = 3;
    f.sort(&mut rows);
    assert_eq!(
        rows.iter().map(|p| p.code.as_str()).collect::<Vec<_>>(),
        ["0001", "0002", "0003"]
    );
    f.order = 4;
    f.sort(&mut rows);
    assert_eq!(
        rows.iter().map(|p| p.code.as_str()).collect::<Vec<_>>(),
        ["0002", "0001", "0003"]
    );
}

#[test]
fn scoped_material_filters() {
    let mut f = Filter {
        other_revision: Some(1),
        ..Default::default()
    };
    let photos = [
        "カード/[0014][SR] Z",
        "カード/[0015][R] B",
        "スナップ/[0016][SSR] C",
        "カードイラスト/[0017][★5] D",
        "カードイラスト/[0018][★1] E",
        "ちびキャラ/[0018] F",
    ]
    .map(|p| Photo::new(format!("08. MyGO!!!!!/要楽奈/{p}.png").into(), 1));
    f.lookup.insert("0018".into(), "★1".into());
    let rows = photos.iter().collect::<Vec<_>>();
    assert_eq!(f.available(&rows, ""), [6, 2, 1, 2, 1]);
    assert_eq!(f.levels, ["★1", "★5", "R", "SR", "SSR"]);
    f.grades.insert("★5".into());
    f.kind = 3;
    f.available(&rows, "");
    assert_eq!(f.levels, ["R", "SR"]);
    assert!(f.grades.is_empty());
    f.kind = 2;
    f.available(&rows, "");
    assert_eq!(f.levels, ["★1"]);
    f.kind = 0;
    f.available(&rows, "0016");
    assert_eq!(f.levels, ["SSR"]);
}
