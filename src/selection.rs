use super::*;

pub(super) fn identity(person: &str) -> &str {
    person.split('（').next().unwrap_or(person)
}
pub(super) fn favorite_file() -> crate::Result<PathBuf> {
    Ok(config(true)?.with_file_name("favorites.txt"))
}
pub(super) fn load_favorites() -> BTreeSet<String> {
    favorite_file()
        .and_then(|p| read(&p))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}
pub(super) fn save_favorites(set: &mut BTreeSet<String>, person: &str) -> crate::Result<()> {
    let mut next = set.clone();
    let key = identity(person);
    if !next.remove(key) {
        next.insert(key.into());
    }
    write(
        &favorite_file()?,
        next.iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
            .as_bytes(),
        true,
    )?;
    *set = next;
    Ok(())
}
pub(super) fn game(p: &Photo) -> &'static str {
    if p.on {
        "交织的乐章"
    } else {
        "少女乐团派对"
    }
}
pub(super) fn band_key(band: &str, cross: bool) -> &str {
    if cross {
        bands(false)
            .iter()
            .copied()
            .find(|b| name(b) == name(band))
            .unwrap_or(band)
    } else {
        band
    }
}
#[derive(Default)]
pub(super) struct Batch {
    pub enabled: bool,
    pub paths: BTreeSet<PathBuf>,
    pub(super) anchor: Option<PathBuf>,
}
impl Batch {
    pub fn pick(&mut self, items: &[&Photo], k: usize, range: bool) {
        let path = &items[k].path;
        if range {
            if let Some(start) = items
                .iter()
                .position(|p| Some(&p.path) == self.anchor.as_ref())
            {
                self.paths.extend(
                    items[start.min(k)..=start.max(k)]
                        .iter()
                        .map(|p| p.path.clone()),
                );
                return;
            }
        }
        self.anchor = Some(path.clone());
        if !self.paths.remove(path) {
            self.paths.insert(path.clone());
        }
    }
    pub fn toolbar(
        &mut self,
        ui: &mut Ui,
        t: Ink,
        rect: Rect,
        items: &[&Photo],
        can_pack: bool,
    ) -> Option<Task> {
        let visible = items
            .iter()
            .map(|p| &p.path)
            .collect::<std::collections::HashSet<_>>();
        self.paths.retain(|p| visible.contains(p));
        let cmd = ui
            .ctx()
            .input(|i| i.modifiers.command && i.key_pressed(Key::A))
            && !ui.ctx().wants_keyboard_input();
        let y = rect.top();
        let b = |ui: &mut Ui, i: f32, label: &str, enabled: bool| {
            button(
                ui,
                t,
                r(rect.right() - i * 79., y, 74., 28.),
                label,
                i == 1.,
                enabled,
            )
        };
        if b(ui, 4., "全选", !items.is_empty()) || cmd {
            self.paths = items.iter().map(|p| p.path.clone()).collect();
        }
        if b(ui, 3., "清空", !self.paths.is_empty()) {
            self.paths.clear();
            self.anchor = None;
        }
        let n = self.paths.len();
        txt(
            ui,
            rect.left(),
            y + 14.,
            &format!("已选 {n} 张"),
            13.,
            t.accent,
        );
        if b(ui, 2., "复制路径", n > 0) {
            ui.ctx().copy_text(
                self.paths
                    .iter()
                    .map(|p| p.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\r\n"),
            );
        }
        if b(ui, 1., "打包 ZIP", n > 0 && can_pack) {
            return Some(Task::Selected(self.paths.iter().cloned().collect()));
        }
        None
    }
}

#[test]
fn paired_search_and_range() {
    let a = Photo::new(
        "08. MyGO!!!!!/要楽奈/カードイラスト/[0023][★5][要楽奈] A.png".into(),
        1,
    );
    let b = Photo::new(
        "01. MyGO!!!!!/要楽奈/スナップ/[0023][SR][要楽奈] B.png".into(),
        1,
    );
    let c = Photo::new("08. MyGO!!!!!/要楽奈/ちびキャラ/[0023] C.png".into(), 1);
    let mut old = State::new(false);
    old.photos = std::sync::Arc::new(vec![a.clone(), c.clone()]);
    let mut new = State::new(true);
    new.photos = std::sync::Arc::new(vec![b.clone()]);
    let mut f = Filter::default();
    f.combined(&old, &new);
    f.band = a.band.clone();
    assert!(f.accept(&a, &normalized("要乐奈")) && f.accept(&b, "rana"));
    assert_eq!(f.grade(&c), "★5");
    assert_eq!(band_key(&b.band, true), a.band);
    assert_eq!(identity("若葉睦（Mortis）"), identity("若葉睦"));
    f.kind = f.kind_index(&b);
    assert_eq!(f.kind, 3);
    assert!(!f.accept(&a, "") && f.accept(&b, ""));
    let items = [&a, &b, &c];
    let mut batch = Batch::default();
    batch.pick(&items, 2, false);
    batch.pick(&items, 0, true);
    assert_eq!(batch.paths.len(), 3);
    batch.pick(&items, 1, false);
    assert!(!batch.paths.contains(&b.path));
}

#[derive(Default)]
pub(super) struct SavedPictures {
    ids: BTreeSet<String>,
    load_error: Option<String>,
}
impl SavedPictures {
    fn file() -> crate::Result<PathBuf> {
        Ok(config(true)?.with_file_name("pictures-v1.json"))
    }
    pub fn load() -> Self {
        let load = || -> crate::Result<BTreeSet<String>> {
            let data = read(&Self::file()?)?;
            if data.trim().is_empty() {
                return Ok(Default::default());
            }
            Ok(serde_json::from_str(&data)?)
        };
        match load() {
            Ok(ids) => Self {
                ids,
                load_error: None,
            },
            Err(e) => Self {
                ids: Default::default(),
                load_error: Some(format!("无法读取图片收藏 · {e}")),
            },
        }
    }
    pub fn has(&self, p: &Photo) -> bool {
        self.ids.contains(&p.picture_id)
    }
    pub fn toggle(&mut self, p: &Photo) -> crate::Result<()> {
        if let Some(e) = &self.load_error {
            return Err(e.clone().into());
        }
        let mut ids = self.ids.clone();
        if !ids.remove(&p.picture_id) {
            ids.insert(p.picture_id.clone());
        }
        write(&Self::file()?, &serde_json::to_vec(&ids)?, true)?;
        self.ids = ids;
        Ok(())
    }
}

#[test]
fn separate_pictures() {
    let pic = |root: &str, kind: &str, stage: &str| {
        Photo::new(
            PathBuf::from(format!(
                "{root}/08. MyGO!!!!!/要楽奈/{kind}/[0001][★3][要楽奈] 猫{stage}.png"
            )),
            123,
        )
    };
    let first = pic("a", "カードイラスト", "(特訓前)");
    let set = SavedPictures {
        ids: [first.picture_id.clone()].into(),
        load_error: None,
    };
    assert!(set.has(&pic("b", "カードイラスト", "(特訓前)")));
    assert!(!set.has(&pic("a", "カードイラスト", "(特訓後)")));
    assert!(!set.has(&pic("a", "カード", "(特訓前)")));
    assert!(!set.has(&pic("a", "ちびキャラ", "(特訓前)")));
}
