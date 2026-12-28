use super::*;

pub(super) fn search_menu(resp: &Response, q: &mut String) -> bool {
    let mut changed = false;
    resp.context_menu(|ui| {
        let mut state = TextEdit::load_state(ui.ctx(), resp.id).unwrap_or_default();
        let n = q.chars().count();
        let [a, b] = state.cursor.char_range().unwrap_or_default().sorted();
        let range = a.index.min(n)..b.index.min(n);
        let selected = !range.is_empty();
        let mut finish = false;
        for title in ["剪切", "复制", "粘贴", "全选", "清空"] {
            let enabled = match title {
                "剪切" | "复制" => selected,
                "粘贴" => true,
                _ => n > 0,
            };
            if ui.add_enabled(enabled, Button::new(title)).clicked() {
                use egui::text::{CCursor, CCursorRange};
                match title {
                    "复制" | "剪切" => {
                        ui.ctx()
                            .copy_text(q.chars().skip(range.start).take(range.len()).collect());
                        if title == "剪切" {
                            *q = q
                                .chars()
                                .take(range.start)
                                .chain(q.chars().skip(range.end))
                                .collect();
                            state
                                .cursor
                                .set_char_range(Some(CCursorRange::one(CCursor::new(range.start))));
                            changed = true;
                        }
                    }
                    "粘贴" => ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste),
                    "全选" => state
                        .cursor
                        .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(n)))),
                    _ => {
                        q.clear();
                        state.cursor.set_char_range(Some(CCursorRange::default()));
                        changed = true
                    }
                }
                finish = true;
            }
        }
        if finish {
            TextEdit::store_state(ui.ctx(), resp.id, state);
            ui.close_menu();
            resp.request_focus();
            ui.ctx().request_repaint()
        }
    });
    changed
}

fn scope(on: bool, label: &str, band: bool) -> Option<u64> {
    if band {
        return bands(on)
            .iter()
            .take(if on { 5 } else { 8 })
            .position(|b| name(b) == label)
            .map(|n| 31u64 << (5 * n));
    }
    let i = member_order(label);
    let n = if on { i.checked_sub(35)? } else { i };
    if n < if on { 25 } else { 40 } {
        Some(1u64 << n)
    } else {
        None
    }
}
pub(super) enum Action {
    Favorite(String),
    Download(usize, u64),
}
pub(super) fn sidebar(
    resp: &Response,
    label: &str,
    band: bool,
    view: usize,
    favorites: &BTreeSet<String>,
    action: &mut Option<Action>,
) {
    resp.context_menu(|ui| {
        let key = if band {
            format!("band:{label}")
        } else {
            identity(label).to_owned()
        };
        let what = if band { "乐队" } else { "角色" };
        let verb = if favorites.contains(&key) {
            "取消收藏"
        } else {
            "收藏"
        };
        if ui.button(format!("{verb}{what}")).clicked() {
            *action = Some(Action::Favorite(key));
            ui.close_menu()
        }
        for idx in [1, 0] {
            if view != 2 && view != idx {
                continue;
            }
            let Some(mask) = scope(idx == 0, label, band) else {
                continue;
            };
            let game = if idx == 0 {
                "交织的乐章"
            } else {
                "少女乐团派对"
            };
            let text = if view == 2 {
                format!("下载此{what} · {game}")
            } else {
                format!("下载此{what}")
            };
            if ui.button(text).clicked() {
                *action = Some(Action::Download(idx, mask));
                ui.close_menu()
            }
        }
        if ui.button("复制名称").clicked() {
            ui.ctx().copy_text(label.into());
            ui.close_menu()
        }
    });
}

impl Gallery {
    pub(super) fn image_menu(&mut self, resp: &Response, p: &Photo) {
        resp.context_menu(|ui| {
            if ui
                .button(if self.pictures.has(p) {
                    "取消收藏图片"
                } else {
                    "收藏图片"
                })
                .clicked()
            {
                let result = self.pictures.toggle(p);
                self.result(result);
                ui.close_menu();
            }
            if ui.button("单独下载原图…").clicked() {
                ui.close_menu();
                if let Some(dest) = windows::browse(self.hwnd) {
                    self.queued.push((
                        if game(p) == "交织的乐章" { 0 } else { 1 },
                        Task::Single(p.path.clone(), dest),
                    ));
                }
            }
            ui.separator();
            if ui.button("打开原图").clicked() {
                self.result(windows::open(&p.path));
                ui.close_menu()
            }
            if ui.button("打开所在文件夹").clicked() {
                if let Some(dir) = p.path.parent() {
                    self.result(windows::open(dir))
                }
                ui.close_menu()
            }
            if ui.button("复制文件路径").clicked() {
                ui.ctx().copy_text(p.path.display().to_string());
                ui.close_menu()
            }
        });
    }
}
#[test]
fn scoped_downloads() {
    assert_eq!(scope(false, "MyGO!!!!!", true), Some(31 << 35));
    assert_eq!(scope(true, "MyGO!!!!!", true), Some(31));
    assert_eq!(scope(true, "要楽奈", false), Some(4));
    assert_eq!(scope(false, "要楽奈", false), Some(1 << 37));
    assert_eq!(scope(true, "丸山彩", false), None);
    assert_eq!(scope(false, "Ave Mujica", true), None);
}
