pub const BANDS: &[&str] = &[
    "01. Poppin'Party",
    "02. Afterglow",
    "03. Pastel＊Palettes",
    "04. Roselia",
    "05. ハロー、ハッピーワールド！",
    "06. Morfonica",
    "07. RAISE A SUILEN",
    "08. MyGO!!!!!",
    "09. Ave Mujica",
    "10. 夢限大みゅーたいぷ",
    "11. millsage",
    "12. 一家Dumb Rock!",
];
pub const ON: &[&str] = &[
    "01. MyGO!!!!!",
    "02. Ave Mujica",
    "03. 夢限大みゅーたいぷ",
    "04. millsage",
    "05. 一家Dumb Rock!",
    "06. 跨团",
];

use super::*;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;
pub const H: &str = "https://haneoka.org";
pub const G: &str = "https://bandori.party";
const MEMBERS: &str = include_str!("people.txt");
macro_rules! rx {
    ($s:literal) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!("(?is)", $s)).unwrap());
        &*R
    }};
}
fn plain(s: &str) -> String {
    html_escape::decode_html_entities(&rx!(r"<[^>]*>").replace_all(s, " "))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn decoded(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}
fn clean(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{feff}')
        })
        .map(|c| match c {
            '\\' => '＼',
            '/' => '／',
            ':' => '：',
            '*' => '＊',
            '?' => '？',
            '"' => '＂',
            '<' => '＜',
            '>' => '＞',
            '|' => '｜',
            _ => c,
        })
        .take(85)
        .collect();
    let s = s.trim().trim_end_matches(['.', ' ']);
    if s.is_empty() {
        "無題".into()
    } else {
        s.to_owned()
    }
}
pub fn member(i: usize) -> &'static str {
    MEMBERS
        .lines()
        .nth(i)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
}
fn short(s: &str) -> &str {
    s.split('（').next().unwrap()
}
pub fn person(url: &str, who: &str) -> Result<usize> {
    let slug = decoded(url.trim_end_matches('/').rsplit('/').next().unwrap()).to_lowercase() + "-";
    let name = who.replace(' ', "-").to_lowercase() + "-";
    MEMBERS
        .lines()
        .position(|line| {
            line.split_whitespace().any(|alias| {
                let key = short(alias).to_lowercase() + "-";
                slug.starts_with(&key) || name.starts_with(&key)
            })
        })
        .ok_or_else(|| format!("无法识别主角色 {who} · {url}").into())
}
fn attr(s: &str) -> Option<String> {
    rx!(r#"(?i)\shref\s*=\s*["']([^"']+)["']"#)
        .captures(s)
        .map(|m| html_escape::decode_html_entities(m[1].trim()).into_owned())
}
fn links(html: &str) -> impl Iterator<Item = String> + '_ {
    rx!(r"<a\b[^>]*>")
        .find_iter(html)
        .filter_map(|m| attr(m.as_str()))
        .map(|s| {
            if s.starts_with("//") {
                format!("https:{s}")
            } else if s.starts_with('/') {
                format!("{G}{s}")
            } else {
                s.replacen("http://", "https://", 1)
            }
        })
}
pub fn pages(html: &str) -> Result<(usize, Vec<(usize, String)>)> {
    let data = rx!(r#"<li\b[^>]*class\s*=\s*["'][^"']*\bdisabled\b[^"']*["'][^>]*>.*?</li\s*>"#)
        .replace_all(html, "");
    let mut last = 1;
    let mut rows: Vec<(usize, String)> = Vec::new();
    for s in links(&data) {
        if let Some(m) =
            rx!(r"^https://(?:www\.)?bandori\.party/card/(\d+)/(?:[^/?#]+/?)?(?:[?#].*)?$")
                .captures(&s)
        {
            let id = m[1].parse()?;
            let url = s.split(['?', '#']).next().unwrap().to_owned();
            if let Some((_, prev)) = rows.iter_mut().find(|(n, _)| *n == id) {
                if prev.ends_with(&format!("/{id}/")) {
                    *prev = url
                }
            } else {
                rows.push((id, url))
            }
        } else if s.starts_with('?') || s.starts_with("https://bandori.party/cards/") {
            if let Some(m) = rx!(r"[?&]page=(\d{1,4})\b").captures(&s) {
                last = last.max(m[1].parse()?)
            }
        }
    }
    if rows.is_empty() {
        return Err("卡片列表为空，请检查网络或网站格式".into());
    }
    Ok((last, rows))
}
pub type Asset = (String, String);
pub fn garupa(id: usize, url: &str, html: &str) -> Result<Vec<Asset>> {
    let (mut title, mut who) = (String::new(), String::new());
    for r in rx!(r"<tr\b[^>]*>(.*?)</tr\s*>").captures_iter(html) {
        let cells: Vec<_> = rx!(r"<t[dh]\b[^>]*>(.*?)</t[dh]\s*>")
            .captures_iter(&r[1])
            .collect();
        if cells.len() < 2 {
            continue;
        }
        let value = &cells.last().unwrap()[1];
        match plain(&cells[cells.len() - 2][1])
            .trim_end_matches([':', '：'])
            .trim()
            .to_lowercase()
            .as_str()
        {
            "member" | "成员" | "成員" | "メンバー" => who = plain(value),
            "title" | "标题" | "標題" | "タイトル" | "カード名" => {
                let bits: Vec<_> = rx!(r"<[^>]+>")
                    .split(value)
                    .map(plain)
                    .filter(|x| !x.is_empty())
                    .collect();
                title = bits
                    .iter()
                    .rev()
                    .find(|s| rx!("[ぁ-ヿ一-龥々]").is_match(s))
                    .or(bits.last())
                    .cloned()
                    .unwrap_or_default()
            }
            _ => {}
        }
    }
    let i = person(url, &who)?;
    let folder = format!("{}/{}", BANDS[i / 5], member(i));
    let nick = short(member(i));
    let name = clean(&title);
    let mut n = rx!(r"<title\b[^>]*>(.*?)</title>")
        .captures(html)
        .map(|m| plain(&m[1]).matches('★').count())
        .unwrap_or(0);
    if n == 0 {
        n = rx!(r#"<img\b[^>]*\balt\s*=\s*['"]star['"]"#)
            .find_iter(html)
            .count()
    }
    if !(1..=5).contains(&n) {
        return Err("星级异常".into());
    }
    let mut seen = HashSet::new();
    let urls:Vec<_>=links(html).filter(|u|rx!(r"^https://(?:i\.)?bandori\.party/u/(?:c/art/(?:a/)?|cos/chibi/)[^/?#]+\.(?:png|jpe?g|webp|gif)(?:\?.*)?$").is_match(u)&&seen.insert(u.clone())).collect();
    let arts = urls.iter().filter(|s| s.contains("/c/art/")).count();
    if !(1..=2).contains(&arts) {
        return Err("未找到卡面或数量异常".into());
    }
    let mut result = vec![];
    let mut j = 0;
    for u in urls {
        let stem = if u.contains("/c/art/") {
            let suffix = if arts == 1 {
                ""
            } else if u.contains("/art/a/") {
                " (特訓後)"
            } else {
                " (特訓前)"
            };
            format!("{folder}/カードイラスト/[{id:04}][★{n}][{nick}] {name}{suffix}")
        } else {
            j += 1;
            format!("{folder}/ちびキャラ/[{id:04}][{nick}] {name} ({j:02})")
        };
        result.push((u, stem));
    }
    Ok(result)
}
#[derive(Debug)]
pub struct Card {
    pub mask: u64,
    pub key: String,
    pub page: String,
    pub stem: String,
}
pub fn catalog(html: &str, snap: bool) -> Result<Vec<Card>> {
    let kind = if snap { "support" } else { "member" };
    let prefix = format!("/intl/ja/{kind}-cards/");
    let id_of = |s: &str| {
        attr(s)?
            .strip_prefix(&prefix)?
            .trim_end_matches('/')
            .parse::<usize>()
            .ok()
    };
    let expected: HashSet<_> = rx!("<a\\b[^>]*>")
        .find_iter(html)
        .filter_map(|m| id_of(m.as_str()))
        .collect();
    let mut seen = HashSet::new();
    let mut items = vec![];
    for m in rx!("<a\\b([^>]+)>(.*?)</a\\s*>").captures_iter(html) {
        let Some(id) = id_of(&m[1]) else { continue };
        if !seen.insert(id) {
            continue;
        }
        let name = rx!("<strong\\b[^>]*>(.*?)</strong>")
            .captures(&m[2])
            .map(|v| plain(&v[1]))
            .unwrap_or_default();
        let rarity = rx!(r#"\saria-label\s*=\s*["']([^"']*)["']"#)
            .captures(&m[1])
            .and_then(|v| {
                plain(&v[1])
                    .rsplit('、')
                    .nth(1)
                    .map(|v| v.trim().to_owned())
            })
            .unwrap_or_default();
        let mut people = vec![];
        let mut mask = 0u64;
        let mut bands = HashSet::new();
        for c in rx!("/Character/Image/(\\d+)/").captures_iter(&m[2]) {
            let p = c[1].parse::<usize>()?;
            if !(1..=25).contains(&p) {
                return Err(format!("新角色编号 {p}").into());
            }
            mask |= 1u64 << (p - 1);
            bands.insert((p - 1) / 5);
            let n = member(34 + p);
            if !people.contains(&n) {
                people.push(n)
            }
        }
        if people.is_empty() {
            for c in rx!("/Band/(\\d+)/").captures_iter(&m[2]) {
                let n = c[1].parse::<usize>()?;
                if !(1..=5).contains(&n) {
                    return Err("未知乐队".into());
                }
                mask |= 31u64 << ((n - 1) * 5);
                bands.insert(n - 1);
            }
        }
        if bands.is_empty() || name.is_empty() || !rx!("^[A-Z0-9+]+$").is_match(&rarity) {
            return Err(format!("无法核对图鉴条目 {prefix}{id}").into());
        }
        let b = if bands.len() > 1 {
            5
        } else {
            *bands.iter().next().unwrap()
        };
        let who = if people.len() == 1 {
            people[0]
        } else {
            "多人"
        };
        let display = if people.is_empty() {
            ON[b][4..].to_owned()
        } else {
            people
                .iter()
                .map(|n| short(n))
                .collect::<Vec<_>>()
                .join("＆")
        };
        let dir = if snap { "スナップ" } else { "カード" };
        let stem = format!(
            "{}/{who}/{dir}/[{id:04}][{rarity}][{}] {}",
            ON[b],
            clean(&display),
            clean(&name)
        );
        items.push(Card {
            mask,
            key: format!("{}{id}", if snap { "S" } else { "M" }),
            page: format!("{H}{}", attr(&m[1]).unwrap()),
            stem,
        });
    }
    if seen.is_empty() || seen != expected {
        return Err("图鉴不完整，请稍后重试".into());
    }
    Ok(items)
}
pub fn original(card: &Card, html: &str) -> Result<String> {
    let (kind, name) = if card.key.starts_with('S') {
        ("SupportCard", "snap_full")
    } else {
        ("MemberCard", "member_full")
    };
    let prefix = format!(
        "/assets/intl/Assets/AddressableResources/{kind}/{}/{name}",
        &card.key[1..]
    );
    for tag in rx!("<a\\b[^>]+>").find_iter(html) {
        if let Some(u) = attr(tag.as_str()) {
            let p = u.strip_prefix(H).unwrap_or(&u);
            if decoded(p).strip_prefix(&prefix).is_some_and(|tail| {
                rx!(r"^(?:\([a-zA-Z-]+\))?\.png(?:\?[-\w=&.]+)?$").is_match(tail)
            }) {
                return Ok(format!("{H}{p}"));
            }
        }
    }
    Err(format!("未找到原图 {}", card.key).into())
}
