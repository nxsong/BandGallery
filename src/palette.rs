use super::{name, rgb, Context, Id, Ink, C, WHITE};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BandColor(u32, u32);

impl BandColor {
    pub(super) fn primary(self) -> C {
        rgb(self.0)
    }
}

// Use the name without its game-specific sorting prefix.
pub(super) fn color(band: &str) -> Option<BandColor> {
    let (primary, secondary) = match name(band) {
        "Poppin'Party" => (0xff3377, 0xffddee),
        "Afterglow" => (0xee3344, 0xee3344),
        "Pastel＊Palettes" => (0x33ddaa, 0xddffee),
        "Roselia" => (0x3344aa, 0x3344aa),
        "ハロー、ハッピーワールド！" => (0xffdd00, 0xffdd00),
        "Morfonica" => (0x33aaff, 0xd1ecff),
        "RAISE A SUILEN" => (0x33cccc, 0x8844dd),
        "MyGO!!!!!" => (0x3388bb, 0x3388bb),
        "Ave Mujica" => (0x881144, 0x881144),
        "夢限大みゅーたいぷ" => (0xff7788, 0x2288dd),
        "millsage" => (0xaa22ee, 0xaa22ee),
        "一家Dumb Rock!" => (0xffaa33, 0xffaa33),
        _ => return None,
    };
    Some(BandColor(primary, secondary))
}

pub(super) fn member(person: &str) -> Option<BandColor> {
    let c = match person.split('（').next()? {
        "戸山香澄" => 0xff5522,
        "花園たえ" => 0x0077dd,
        "牛込りみ" => 0xff55bb,
        "山吹沙綾" => 0xffcc11,
        "市ヶ谷有咲" => 0xaa66dd,
        "美竹蘭" => 0xee0022,
        "青葉モカ" => 0x00ccaa,
        "上原ひまり" => 0xff9999,
        "宇田川巴" => 0xbb0033,
        "羽沢つぐみ" => 0xffee88,
        "丸山彩" => 0xff88bb,
        "氷川日菜" => 0x55ddee,
        "白鷺千聖" => 0xffeeaa,
        "大和麻弥" => 0x99dd88,
        "若宮イヴ" => 0xddbbff,
        "湊友希那" => 0x881188,
        "氷川紗夜" => 0x00aabb,
        "今井リサ" => 0xdd2200,
        "宇田川あこ" => 0xdd0088,
        "白金燐子" => 0xbbbbbb,
        "弦巻こころ" => 0xffee22,
        "瀬田薫" => 0xaa33cc,
        "北沢はぐみ" => 0xff9922,
        "松原花音" => 0x44ddff,
        "奥沢美咲" => 0x006599,
        "倉田ましろ" => 0x6677cc,
        "桐ヶ谷透子" => 0xee6666,
        "広町七深" => 0xee7744,
        "二葉つくし" => 0xee7788,
        "八潮瑠唯" => 0x669988,
        "和奏レイ" => 0xcc0000,
        "朝日六花" => 0xaaee22,
        "佐藤ますき" => 0xeebb44,
        "鳰原令王那" => 0xff99bb,
        "珠手ちゆ" => 0x00bbff,
        "高松燈" => 0x77bbdd,
        "千早愛音" => 0xff8899,
        "要楽奈" => 0x77dd77,
        "長崎そよ" => 0xffdd88,
        "椎名立希" => 0x7777aa,
        "三角初華" => 0xbb9955,
        "若葉睦" => 0x779977,
        "八幡海鈴" => 0x335566,
        "祐天寺にゃむ" => 0xaa4477,
        "豊川祥子" => 0x7799cc,
        "仲町あられ" => 0xffee55,
        "宮永ののか" => 0xffbbcc,
        "峰月律" => 0x4477cc,
        "藤都子" => 0x9977cc,
        "千石ユノ" => 0xee5577,
        "汐見蛍" => 0x99ff99,
        "伊沢なつめ" => 0xff4444,
        "琴平凪" => 0x5555ff,
        "浜崎まほろ" => 0x77ffff,
        "和泉朋花" => 0xee99ee,
        "須賀蕾叶" => 0xff7700,
        "馬橋心玖" => 0x22ccff,
        "矢倉蓬咲" => 0x448888,
        "梅里ちえり" => 0xff55aa,
        "四宮寧月" => 0x9999ff,
        "ミッシェル" => 0xdd33cc,
        _ => return None,
    };
    Some(BandColor(c, c))
}
fn selection(band: &str, person: &str) -> Option<BandColor> {
    if band.is_empty() {
        return member(person);
    }
    let team = color(band)?;
    Some(member(person).unwrap_or(team))
}

fn luminance(c: C) -> f32 {
    let lin = |n: u8| {
        let v = n as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}
fn ratio(a: C, b: C) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
fn contrast(c: C, bg: C) -> C {
    if ratio(c, bg) >= 4.55 {
        return c;
    }
    let end = if luminance(bg) < 0.179 {
        WHITE
    } else {
        C::BLACK
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..9 {
        let mid = (lo + hi) * 0.5;
        if ratio(c.lerp_to_gamma(end, mid), bg) < 4.55 {
            lo = mid
        } else {
            hi = mid
        }
    }
    c.lerp_to_gamma(end, hi)
}

#[derive(Clone, Copy, PartialEq)]
struct Tint {
    main: C,
    fill: C,
    hover: C,
    button: C,
    base: C,
}
impl Tint {
    fn target(t: Ink, c: Option<BandColor>, dark: bool) -> Self {
        let Some(band) = c else {
            return Self {
                main: t.accent,
                fill: t.active,
                hover: t.hover,
                button: t.button,
                base: t.base,
            };
        };
        let main = band.primary();
        let wash = main.lerp_to_gamma(rgb(band.1), 0.38);
        Self {
            main,
            fill: t.panel.lerp_to_gamma(wash, if dark { 0.24 } else { 0.16 }),
            hover: t.panel.lerp_to_gamma(wash, if dark { 0.13 } else { 0.08 }),
            button: main,
            base: t.bg.lerp_to_gamma(wash, if dark { 0.08 } else { 0.06 }),
        }
    }
    fn blend(self, b: Self, amount: f32) -> Self {
        let mix = |a: C, b| a.lerp_to_gamma(b, amount);
        Self {
            main: mix(self.main, b.main),
            fill: mix(self.fill, b.fill),
            hover: mix(self.hover, b.hover),
            button: mix(self.button, b.button),
            base: mix(self.base, b.base),
        }
    }
    fn apply(self, mut t: Ink) -> Ink {
        t.active = self.fill;
        t.hover = self.hover;
        t.base = self.base;
        t.accent = contrast(self.main, self.fill);
        t.button = contrast(self.button, WHITE);
        t
    }
}
#[derive(Clone, Copy)]
struct Fade {
    from: Tint,
    to: Tint,
    start: f64,
}
impl Fade {
    fn sample(&mut self, next: Tint, now: f64) -> (Tint, bool) {
        let x = ((now - self.start) / 0.26).clamp(0., 1.) as f32;
        let current = self.from.blend(self.to, x * x * (3. - 2. * x));
        if self.to != next {
            self.from = current;
            self.to = next;
            self.start = now;
        }
        (current, current != next)
    }
}
pub(super) fn animate(ctx: &Context, t: Ink, band: &str, person: &str, dark: bool) -> Ink {
    let next = Tint::target(
        Ink::new(if dark { 1. } else { 0. }),
        selection(band, person),
        dark,
    );
    let now = ctx.input(|i| i.time);
    let (value, moving) = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(Id::new("band-fade"), || Fade {
            from: next,
            to: next,
            start: now,
        })
        .sample(next, now)
    });
    if moving {
        ctx.request_repaint()
    }
    value.apply(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::{BANDS, ON};
    #[test]
    fn both_catalogs_share_colors() {
        for band in BANDS {
            assert!(color(band).is_some(), "{band}")
        }
        for (a, b) in BANDS[7..].iter().zip(ON) {
            assert_eq!(color(a), color(b))
        }
        assert_eq!(color(ON[5]), None);
        assert_eq!(color(""), None);
        assert_eq!(color(ON[0]).unwrap().primary(), rgb(0x3388bb));
        assert_eq!(color(ON[1]).unwrap().primary(), rgb(0x881144));
    }
    #[test]
    fn rapid_selection_resumes_from_visible_tint() {
        let t = Ink::new(0.);
        let a = Tint::target(t, None, false);
        let b = Tint::target(t, color(ON[0]), false);
        let mut f = Fade {
            from: a,
            to: a,
            start: 0.,
        };
        assert!(f.sample(b, 1.).0 == a);
        let mid = f.sample(b, 1.13).0;
        assert!(mid != a && mid != b);
        assert!(f.sample(a, 1.13).0 == mid);
        assert!(f.sample(a, 1.4) == (a, false));
    }
    #[test]
    fn readable_band_text_and_buttons() {
        for dark in [false, true] {
            let t = Ink::new(if dark { 1. } else { 0. });
            for b in BANDS {
                let ink = Tint::target(t, color(b), dark).apply(t);
                assert!(ratio(ink.accent, ink.active) >= 4.5, "{b}");
                assert!(ratio(WHITE, ink.button) >= 4.5);
            }
        }
    }
}

#[test]
fn member_coverage() {
    use crate::sites::{member as full, BANDS, ON};
    for i in 0..60 {
        let c = member(full(i)).unwrap();
        assert_eq!(selection(BANDS[i / 5], full(i)), Some(c));
        if i >= 35 {
            assert_eq!(selection(ON[i / 5 - 7], full(i)), Some(c));
        }
        for dark in [true, false] {
            let t = Ink::new(if dark { 1. } else { 0. });
            let ink = Tint::target(t, Some(c), dark).apply(t);
            assert!(ratio(ink.accent, ink.active) >= 4.5 && ratio(WHITE, ink.button) >= 4.5);
        }
    }
    assert_eq!(selection(ON[0], "要楽奈").unwrap().primary(), rgb(0x77dd77));
    assert_eq!(selection(ON[1], "若葉睦").unwrap().primary(), rgb(0x779977));
    assert_eq!(selection("", "要楽奈"), member("要楽奈"));
    assert_eq!(selection(ON[0], "多人"), color(ON[0]));
    assert_eq!(selection(ON[5], "多人"), None);
    assert_eq!(selection(ON[0], ""), color(ON[0]));
}
