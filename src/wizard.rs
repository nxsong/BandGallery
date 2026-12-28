use super::*;
struct Choice {
    path: String,
    hours: i64,
    mask: u64,
}
impl Choice {
    fn from(s: &State) -> Self {
        let root = s.root.clone();
        #[cfg(windows)]
        let root = if root == default_dir(s.on) && !std::path::Path::new(r"E:\").exists() {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
                .join("Pictures")
                .join("BanGDream")
                .join(if s.on { "ON" } else { "GARUPA" })
        } else {
            root
        };
        Self {
            path: root.to_string_lossy().into_owned(),
            hours: s.hours,
            mask: s.mask,
        }
    }
}
pub(super) struct Wizard {
    picks: [Choice; 2],
    pub(super) step: usize,
    initial: bool,
    pub(super) full: bool,
    old_theme: usize,
    error: String,
}
impl Wizard {
    pub(super) fn start(libs: &[Library; 2], initial: bool, mode: usize) -> Option<Self> {
        let mut on = libs[0].lock().unwrap();
        let mut old = libs[1].lock().unwrap();
        if on.running || old.running {
            return None;
        }
        on.editing = true;
        old.editing = true;
        Some(Self {
            picks: [Choice::from(&on), Choice::from(&old)],
            step: 0,
            full: initial,
            initial,
            old_theme: mode,
            error: String::new(),
        })
    }
    fn save(&self, libs: &[Library; 2]) -> crate::Result<()> {
        let dirs = [
            normalize(&self.picks[0].path)?,
            normalize(&self.picks[1].path)?,
        ];
        let mut last = [0; 2];
        for i in 0..2 {
            let d = &dirs[i];
            let on = i == 0;
            validate(d, on, &dirs[1 - i], None)?;
            prepare(d, on).map_err(|e| format!("无法写入 {} · {e}", d.display()))?;
            last[i] = schedule(d, on)?.1;
        }
        if same(&dirs[0].canonicalize()?, &dirs[1].canonicalize()?) {
            return Err("两个图库需要独立文件夹".into());
        }
        let start = now();
        let mut changes = Vec::new();
        for (i, d) in dirs.iter().enumerate() {
            let on = i == 0;
            let ticks = if last[i] == 0 {
                0
            } else {
                (last[i] + 62135596800) * 10_000_000
            };
            changes.push((
                d.join(meta(on)).join("interval.txt"),
                format!("{}\r\n{ticks}\r\n", self.picks[i].hours),
            ));
            changes.push((config(on)?, d.to_str().ok_or("无效路径")?.to_string()));
        }
        changes.push((
            setup_file()?,
            format!("{} {} {start}", self.picks[0].mask, self.picks[1].mask),
        ));
        let mut backup: Vec<(PathBuf, Option<Vec<u8>>)> = vec![];
        for (file, _) in &changes {
            let original = if file.try_exists()? {
                Some(std::fs::read(file)?)
            } else {
                None
            };
            backup.push((file.clone(), original));
        }
        for (i, (file, data)) in changes.iter().enumerate() {
            if let Err(e) = write(file, data.as_bytes(), true) {
                for (f, b) in backup[..i].iter().rev() {
                    if let Some(v) = b {
                        let _ = write(f, v, true);
                    } else {
                        let _ = std::fs::remove_file(f);
                    }
                }
                return Err(e);
            }
        }
        for i in 0..2 {
            let mut s = libs[i].lock().unwrap();
            if !same(&s.root, &dirs[i]) {
                s.photos = Default::default();
                s.stats = Stats::default();
                s.revision += 1;
                s.rows.clear();
            }
            s.root = dirs[i].clone();
            s.hours = self.picks[i].hours;
            s.mask = self.picks[i].mask;
            s.start = start;
            s.retry = 0;
            s.last = last[i];
            s.blocked = false;
            s.editing = false;
        }
        Ok(())
    }
}
fn theme_picker(ui: &mut Ui, t: Ink, x: f32, y: f32, mode: &mut usize) -> bool {
    let mut changed = false;
    for (i, k) in ["跟随系统", "浅色", "深色"].iter().enumerate() {
        if button(
            ui,
            t,
            r(x + i as f32 * 104., y, 97., 35.),
            k,
            *mode == i,
            true,
        ) {
            *mode = i;
            changed = true;
            ui.ctx().request_repaint();
        }
    }
    changed
}
fn interval(ui: &mut Ui, x: f32, y: f32, cur: i64, enabled: bool) -> Option<i64> {
    let mut ret = None;
    let mut a = ui.new_child(
        UiBuilder::new()
            .id_salt("frequency")
            .max_rect(r(x, y, 194., 40.)),
    );
    a.spacing_mut().interact_size.y = 32.;
    a.add_enabled_ui(enabled, |ui| {
        ComboBox::from_id_salt("interval")
            .width(188.)
            .selected_text(if cur < 0 {
                "保留原有间隔".into()
            } else {
                period(cur)
            })
            .show_ui(ui, |ui| {
                for h in HOURS {
                    if ui.selectable_label(h == cur, period(h)).clicked() {
                        ret = Some(h)
                    }
                }
            });
    });
    ret
}
impl Gallery {
    fn program_updates(&mut self, ui: &mut Ui, t: Ink, x: f32, y: f32, width: f32) {
        let end = x + width;
        let busy = self.updater.busy();
        box_at(ui, r(x, y, width, 102.), t.panel, t.stroke);
        txt(
            ui,
            x + 22.,
            y + 30.,
            concat!("当前版本   v", env!("CARGO_PKG_VERSION")),
            16.,
            t.text,
        );
        if button(
            ui,
            t,
            r(end - 280., y + 14., 118., 34.),
            "发布页面",
            false,
            true,
        ) {
            ui.ctx().open_url(OpenUrl::new_tab(crate::update::RELEASES))
        }
        if button(
            ui,
            t,
            r(end - 150., y + 14., 128., 34.),
            "检查更新",
            true,
            !busy,
        ) {
            self.updater.start(ui.ctx(), false, true)
        }
        let message = if self.updater.message.is_empty() {
            "从 GitHub 获取正式版"
        } else {
            &self.updater.message
        };
        line(
            ui,
            r(x + 22., y + 56., width - 190., 30.),
            message,
            13.,
            t.dim,
            "app-status",
        );
        if self.updater.release.is_some()
            && button(
                ui,
                t,
                r(end - 150., y + 55., 128., 32.),
                "查看新版",
                false,
                !busy,
            )
        {
            self.updater.popup = true;
        }
        let mut changed = false;
        let u = &mut self.updater;
        let (auto, restart) = (u.auto, u.restart);
        for (i, (title, desc, enabled, value)) in [
            (
                "每天自动检查 GitHub 正式版",
                "程序运行时每天检查一次新版本",
                true,
                &mut u.auto,
            ),
            (
                "自动下载并安装",
                "发现新版后，等图库任务结束再安装",
                auto,
                &mut u.install,
            ),
            (
                "更新后自动重启",
                "安装完成后重新打开邦邦图库",
                true,
                &mut u.restart,
            ),
            (
                "启动失败时自动回滚",
                "新版无法启动时尝试恢复旧版",
                restart,
                &mut u.rollback,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 112. + i as f32 * 75.;
            box_at(ui, r(x, top, width, 68.), t.panel, t.stroke);
            let mut row = ui.new_child(UiBuilder::new().id_salt(("update-pref", i)).max_rect(r(
                x + 22.,
                top + 18.,
                310.,
                32.,
            )));
            changed |= row
                .add_enabled(enabled, Checkbox::new(value, title))
                .changed();
            right_txt(ui, end - 22., top + 34., desc, 13., t.dim);
        }
        if changed {
            self.updater.cancel_automatic_install();
            self.result(self.updater.save());
        }
    }
    pub(super) fn settings_page(&mut self, ui: &mut Ui, t: Ink, w: f32, h: f32) {
        let width = (w - 64.).min(1020.);
        let x = (w - width) / 2.;
        let end = x + width;
        let top = 96.;
        txt(ui, x, top + 12., "设置", 22., t.text);
        let pos = x + 72.;
        ui.painter()
            .rect_filled(r(pos, top - 5., 398., 34.), 6, t.well);
        let slide = ui.ctx().animate_value_with_time(
            Id::new("settings-tab"),
            self.settings_tab as f32,
            0.17,
        );
        ui.painter()
            .rect_filled(r(pos + 3. + 98. * slide, top - 2., 98., 28.), 5, t.active);
        for (i, label) in ["下载设置", "常规设置", "程序更新", "关于"]
            .into_iter()
            .enumerate()
        {
            let rect = r(pos + 3. + 98. * i as f32, top - 2., 98., 28.);
            let resp = ui
                .interact(rect, ui.id().with(("settings-tab", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                self.settings_tab = i;
            }
            center(
                ui,
                rect,
                label,
                14.,
                if self.settings_tab == i {
                    t.accent
                } else {
                    t.text
                },
            );
        }
        if self.settings_tab == 2 {
            self.program_updates(ui, t, x, top + 43., width);
            return;
        }
        if self.settings_tab == 3 {
            self.about(ui, t, r(x, top + 43., width, 290.));
            return;
        }
        let rows: &[usize] = if self.settings_tab == 0 {
            &[0, 1, 2, 3, 7]
        } else {
            &[4, 5, 6]
        };
        let row = ((h - 150.) / rows.len() as f32).clamp(64., 90.);
        let libs = self.libs.clone();
        let mut new = libs[0].lock().unwrap();
        let mut old = libs[1].lock().unwrap();
        let free = !(new.running || old.running || new.editing || old.editing);
        if button(
            ui,
            t,
            r(end - 160., top - 5., 160., 33.),
            "重新运行设置向导",
            false,
            free,
        ) {
            self.again = true;
            self.show_wizard = true;
        }
        let titles = [
            "下载范围",
            "少女乐团派对目录",
            "交织的乐章目录",
            "自动检测与下载",
            "界面主题",
            "缩略图大小",
            "关闭窗口时",
            "占用空间",
        ];
        for (pos, &i) in rows.iter().enumerate() {
            let title = titles[i];
            let y = top + 43. + row * pos as f32;
            let cy = y + (row - 7.) / 2.;
            box_at(ui, r(x, y, width, row - 7.), t.panel, t.stroke);
            txt(
                ui,
                x + 22.,
                if i == 4 || i == 7 { cy } else { cy - 11. },
                title,
                15.,
                t.text,
            );
            let desc = match i {
                0 => format!(
                    "少女乐团派对已选 {} 人    ·    交织的乐章已选 {} 人",
                    old.mask.count_ones(),
                    new.mask.count_ones()
                ),
                1 | 2 => String::from("切换位置或复制现有图库"),
                3 => "两个图库共用，收至托盘后仍会检测".into(),
                4 | 7 => String::new(),
                6 => "点击窗口右上角的关闭按钮时执行的操作".into(),
                _ => "在图库中也可按住 Ctrl 滚动鼠标滚轮".into(),
            };
            txt(ui, x + 22., cy + 13., &desc, 13., t.dim);
            match i {
                0 => {
                    if button(
                        ui,
                        t,
                        r(end - 182., cy - 17., 160., 34.),
                        "选择乐队与角色",
                        false,
                        free,
                    ) {
                        self.show_wizard = true
                    }
                }
                1 | 2 => {
                    let s = if i == 1 { &mut *old } else { &mut *new };
                    line(
                        ui,
                        r(x + 253., cy - 15., width - 410., 30.),
                        &s.root.display().to_string(),
                        14.,
                        t.text,
                        title,
                    );
                    if button(
                        ui,
                        t,
                        r(end - 135., cy - 17., 113., 34.),
                        "更改目录",
                        false,
                        free,
                    ) {
                        self.change_dir(s)
                    }
                }
                3 => {
                    let cur = if old.hours == new.hours {
                        old.hours
                    } else {
                        -1
                    };
                    if let Some(n) = interval(ui, end - 211., cy - 16., cur, free) {
                        drop(old);
                        drop(new);
                        if let Some(mut wiz) = Wizard::start(&libs, false, self.mode) {
                            for p in &mut wiz.picks {
                                p.hours = n
                            }
                            if let Err(e) = wiz.save(&libs) {
                                for l in &libs {
                                    l.lock().unwrap().editing = false
                                }
                                self.err = e.to_string()
                            }
                        } else {
                            self.err = "请等当前任务结束后再修改间隔".into()
                        }
                        return;
                    }
                }
                4 => {
                    if theme_picker(ui, t, end - 327., cy - 17., &mut self.mode) {
                        self.preferences()
                    }
                }
                7 => {
                    let (a, b) = (old.stats.bytes, new.stats.bytes);
                    right_txt(
                        ui,
                        end - 22.,
                        cy,
                        &format!(
                            "少女乐团派对  {}     ·     交织的乐章  {}     ·     合计  {}",
                            size(a),
                            size(b),
                            size(a.saturating_add(b))
                        ),
                        14.,
                        t.dim,
                    );
                }
                6 => {
                    let mut action = self.close_action;
                    let mut a = ui.new_child(UiBuilder::new().id_salt("close-pref").max_rect(r(
                        end - 211.,
                        cy - 16.,
                        194.,
                        40.,
                    )));
                    a.spacing_mut().interact_size.y = 32.;
                    ComboBox::from_id_salt("close-select")
                        .width(188.)
                        .selected_text(action.label())
                        .show_ui(&mut a, |ui| {
                            for c in [CloseAction::Ask, CloseAction::Tray, CloseAction::Exit] {
                                ui.add_enabled_ui(self.tray || c != CloseAction::Tray, |ui| {
                                    ui.selectable_value(&mut action, c, c.label());
                                });
                            }
                        });
                    if action != self.close_action {
                        self.set_close(action);
                    }
                }
                _ => {
                    let resp = ui.put(
                        r(end - 316., cy - 15., 294., 30.),
                        Slider::new(&mut self.zoom, 124.0..=248.0)
                            .integer()
                            .suffix(" px"),
                    );
                    if resp.drag_stopped() || resp.changed() && !resp.dragged() {
                        self.reset_scroll = true;
                        self.preferences()
                    }
                }
            }
        }
    }
    pub(super) fn wizard_page(&mut self, ui: &mut Ui, t: Ink, w: f32, h: f32) {
        let Some(wiz) = self.wizard.as_mut() else {
            return;
        };
        let steps = ["少女乐团派对", "交织的乐章", "下载目录", "自动下载", "外观"];
        let last = if wiz.full { 4 } else { 1 };
        let n = wiz.step;
        if wiz.full && wiz.picks[0].hours != wiz.picks[1].hours {
            for p in &mut wiz.picks {
                p.hours = 0
            }
        }
        let left = (w * 0.215).clamp(195., 270.);
        let x = left + 34.;
        let end = w - 37.;
        let b = end - x;
        box_at(ui, r(16., 55., left - 16., h - 142.), t.side, t.stroke);
        txt(
            ui,
            38.,
            91.,
            if wiz.full {
                if wiz.initial {
                    "首次设置"
                } else {
                    "设置向导"
                }
            } else {
                "下载范围"
            },
            21.,
            t.text,
        );
        let pos = ui
            .ctx()
            .animate_value_with_time(Id::new("setup-step"), n as f32, 0.20);
        let sy = 157.;
        ui.painter()
            .rect_filled(r(27., sy + pos * 58. - 23., left - 38., 46.), 7, t.active);
        for (i, k) in steps.iter().enumerate().take(last + 1) {
            let cy = sy + i as f32 * 58.;
            let done = i <= n;
            let color = if done { t.accent } else { t.dim };
            if i < last {
                rule(
                    ui,
                    51.,
                    cy + 15.,
                    1.,
                    28.,
                    if i < n { t.accent } else { t.stroke },
                )
            }
            ui.painter()
                .circle_filled(pos2(51., cy), 13., if done { t.accent } else { t.stroke });
            center(
                ui,
                r(38., cy - 13., 26., 26.),
                &(i + 1).to_string(),
                13.,
                if done { t.bg } else { t.text },
            );
            txt(ui, 78., cy, k, 15., if i == n { color } else { t.text });
        }
        let before = ui.opacity();
        let fade = arrival(ui.ctx(), Id::new("wizard-body"), n);
        ui.set_opacity(before * (0.32 + 0.68 * fade));
        let off = 11. * (n as f32 - pos).clamp(-1., 1.);
        let title = [
            "少女乐团派对  ·  选择角色",
            "交织的乐章  ·  选择角色",
            "选择下载目录",
            "多久检查一次更新？",
            "选择界面外观",
        ][n];
        txt(ui, x, 86. + off, title, 24., t.text);
        let sub = [
            "勾选乐队可选择全团，也可以单独勾选角色。包含卡面和 Q 版小人。",
            "团员卡与快照使用日文资料。多人快照中有任一已选角色就会下载。",
            "两个图库分别保存，切换目录不会移动或删除原来的图片。",
            "两个图库共用一个间隔，检测到新图片后会自动下载。",
            "",
        ][n];
        txt(ui, x, 123. + off, sub, 14., t.dim);
        if n < 2 {
            let on = n == 1;
            let pick = &mut wiz.picks[1 - n];
            let all = everyone(on);
            txt(
                ui,
                x,
                169.,
                &format!("已选 {} / {} 人", pick.mask.count_ones(), all.count_ones()),
                15.,
                t.accent,
            );
            if button(ui, t, r(end - 166., 152., 79., 33.), "全选", false, true) {
                pick.mask = all
            }
            if button(ui, t, r(end - 79., 152., 79., 33.), "清空", false, true) {
                pick.mask = 0
            }
            let mut body = ui.new_child(UiBuilder::new().id_salt(("body", n)).max_rect(r(
                x,
                199.,
                b,
                h - 293.,
            )));
            ScrollArea::vertical()
                .id_salt(("list", n))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    let rh = ((h - 300.) / if on { 5. } else { 8. }).clamp(61., 86.);
                    for (i, &g) in bands(on).iter().take(if on { 5 } else { 8 }).enumerate() {
                        let (a, _) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 3., rh - 4.),
                            Sense::hover(),
                        );
                        box_at(ui, a, t.panel, t.stroke);
                        let bits = 31u64 << (i * 5);
                        let cnt = (bits & pick.mask).count_ones();
                        let mut full = cnt == 5;
                        let mut cell = ui.new_child(
                            UiBuilder::new()
                                .id_salt(("group", i))
                                .max_rect(a.shrink(3.)),
                        );
                        let y = a.center().y;
                        let gw = (a.width() * 0.26).min(218.);
                        let cb =
                            Checkbox::new(&mut full, RichText::new(name(g)).size(14.).strong())
                                .indeterminate(cnt > 0 && cnt < 5);
                        if cell
                            .put(r(a.left() + 8., y - 21., gw - 12., 42.), cb)
                            .changed()
                        {
                            if full {
                                pick.mask |= bits
                            } else {
                                pick.mask &= !bits
                            }
                        }
                        rule(ui, a.left() + gw, y - 15., 1., 30., t.stroke);
                        let cw = (a.width() - gw - 8.) / 5.;
                        for j in 0..5 {
                            let k = i * 5 + j;
                            let bit = 1u64 << k;
                            let mut v = pick.mask & bit != 0;
                            let who = crate::sites::member(k + if on { 35 } else { 0 });
                            if cell
                                .put(
                                    r(a.left() + gw + 4. + cw * j as f32, y - 21., cw - 1., 42.),
                                    Checkbox::new(
                                        &mut v,
                                        RichText::new(who.split('（').next().unwrap()).size(13.),
                                    ),
                                )
                                .on_hover_text(who)
                                .changed()
                            {
                                pick.mask ^= bit
                            }
                        }
                    }
                });
        } else if n == 2 {
            for i in 0..2 {
                let y = 165. + i as f32 * 127.;
                let c = &mut wiz.picks[1 - i];
                box_at(ui, r(x, y, b, 112.), t.panel, t.stroke);
                txt(
                    ui,
                    x + 21.,
                    y + 26.,
                    if i == 0 {
                        "少女乐团派对"
                    } else {
                        "交织的乐章"
                    },
                    16.,
                    t.text,
                );
                ui.put(
                    r(x + 21., y + 52., b - 147., 36.),
                    TextEdit::singleline(&mut c.path).desired_width(b - 148.),
                );
                if button(
                    ui,
                    t,
                    r(end - 110., y + 52., 90., 36.),
                    "浏览…",
                    false,
                    true,
                ) {
                    if let Some(p) = windows::browse(self.hwnd) {
                        c.path = p.display().to_string()
                    }
                }
            }
        } else if n == 3 {
            box_at(ui, r(x, 167., b, 104.), t.panel, t.stroke);
            txt(ui, x + 22., 197., "自动检测与下载", 16., t.text);
            txt(
                ui,
                x + 22.,
                235.,
                "关闭时只在点击「立即更新」后下载。",
                14.,
                t.dim,
            );
            if let Some(v) = interval(ui, end - 216., 201., wiz.picks[0].hours, true) {
                for p in &mut wiz.picks {
                    p.hours = v
                }
            }
            txt(
                ui,
                x,
                311.,
                "程序运行或收至托盘时才会检查，退出后暂停。",
                14.,
                t.dim,
            );
        } else {
            theme_picker(ui, t, x, 128., &mut self.mode);
            box_at(ui, r(x, 203., b, 214.), t.panel, t.stroke);
            txt(ui, x + 21., 233., "确认设置", 17., t.text);
            for i in 0..2 {
                let c = &wiz.picks[1 - i];
                let y = 279. + i as f32 * 42.;
                txt(
                    ui,
                    x + 21.,
                    y,
                    &format!(
                        "{}    ·    {} 人",
                        if i == 0 {
                            "少女乐团派对"
                        } else {
                            "交织的乐章"
                        },
                        c.mask.count_ones()
                    ),
                    14.,
                    t.text,
                );
                line(
                    ui,
                    r(x + 207., y - 14., b - 232., 28.),
                    &c.path,
                    14.,
                    t.dim,
                    if i == 0 { "old-path" } else { "new-path" },
                );
            }
            txt(
                ui,
                x + 21.,
                375.,
                &format!("自动下载    ·    {}", period(wiz.picks[0].hours)),
                14.,
                t.text,
            );
        }
        ui.set_opacity(before);
        rule(ui, 20., h - 77., w - 40., 1., t.stroke);
        let y = h - 57.;
        if !wiz.initial && button(ui, t, r(23., y, 82., 36.), "取消", false, true) {
            self.mode = wiz.old_theme;
            for lib in &self.libs {
                lib.lock().unwrap().editing = false
            }
            self.wizard = None;
            return;
        }
        let msg = if wiz.error.is_empty() {
            "保存后不会立即下载。"
        } else {
            &wiz.error
        };
        line(
            ui,
            r(if wiz.initial { 25. } else { 121. }, y, w - 460., 36.),
            msg,
            14.,
            if wiz.error.is_empty() { t.dim } else { RED },
            "setup-message",
        );
        if n > 0 && button(ui, t, r(w - 282., y, 112., 36.), "上一步", false, true) {
            wiz.step -= 1;
            wiz.error.clear()
        }
        if button(
            ui,
            t,
            r(w - 157., y, 133., 36.),
            if n < last {
                "下一步"
            } else if wiz.initial {
                "保存并进入图库"
            } else {
                "保存设置"
            },
            true,
            true,
        ) {
            if n == 2 {
                let check = (|| -> crate::Result<()> {
                    let a = normalize(&wiz.picks[0].path)?;
                    let b = normalize(&wiz.picks[1].path)?;
                    validate(&a, true, &b, None)?;
                    validate(&b, false, &a, None)
                })();
                if let Err(e) = check {
                    wiz.error = e.to_string();
                    return;
                }
            }
            if n < last {
                wiz.step += 1;
                wiz.error.clear();
                return;
            }
            if let Err(e) = wiz.save(&self.libs) {
                wiz.error = e.to_string();
                if wiz.full {
                    wiz.step = 2
                }
                return;
            }
            self.page = if wiz.initial { 0 } else { 2 };
            self.wizard = None;
            self.preferences();
            self.filters = Default::default();
            self.cache = Cache::new(ui.ctx());
            for l in &self.libs {
                launch(l, ui.ctx(), Task::Load)
            }
        }
    }
}
