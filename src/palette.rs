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
pub(super) fn animate(ctx: &Context, t: Ink, band: &str, dark: bool) -> Ink {
    let next = Tint::target(Ink::new(if dark { 1. } else { 0. }), color(band), dark);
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
