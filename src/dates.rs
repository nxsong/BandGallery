use super::*;
use time::{Date, Month};

fn date(s: &str) -> Option<Date> {
    let mut parts = s.split('-');
    let y = parts.next()?.parse().ok()?;
    let m = Month::try_from(parts.next()?.parse::<u8>().ok()?).ok()?;
    Date::from_calendar_date(y, m, parts.next()?.parse().ok()?).ok()
}

pub(super) fn detail(html: &str, on: bool) -> Option<Date> {
    if on {
        let s = html.split_once("\"_startAt\":\"")?.1;
        return date(s.get(..10)?);
    }
    let raw = html
        .split_once("data-field=\"release_date\"")?
        .1
        .split_once("</tr>")?
        .0
        .rsplit_once("<td>")?
        .1
        .split_once("</td>")?
        .0
        .trim();
    if let Some(d) = date(raw) {
        return Some(d);
    }
    let mut parts = raw.split_whitespace();
    let n = parts.next()?.get(..3)?.to_lowercase();
    let m = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|&x| x == n)?;
    let day = parts.next()?.trim_end_matches(',').parse().ok()?;
    Date::from_calendar_date(
        parts.next()?.parse().ok()?,
        Month::try_from((m + 1) as u8).ok()?,
        day,
    )
    .ok()
}

fn cache(job: &Job<'_>) -> Result<BTreeMap<String, Date>> {
    Ok(read(&job.dir().join("dates.tsv"))?
        .lines()
        .filter_map(|r| {
            let (k, d) = r.split_once('\t')?;
            Some((k.to_owned(), date(d)?))
        })
        .collect())
}
fn key(on: bool, p: &crate::photos::Photo) -> Option<String> {
    let id = p.code.parse::<u32>().ok()?;
    Some(format!(
        "{}{id}",
        if !on {
            ""
        } else if p.extra {
            "S"
        } else {
            "M"
        }
    ))
}
pub(super) fn apply(job: &Job<'_>, pics: &mut [crate::photos::Photo]) -> Result<()> {
    let dates = cache(job)?;
    for p in pics {
        p.released = key(job.on, p).and_then(|k| dates.get(&k).copied())
    }
    Ok(())
}

fn parse_page(text: &str, prefix: &str) -> Result<(Vec<(String, Date)>, bool)> {
    let json: serde_json::Value = serde_json::from_str(text)?;
    let mut rows = vec![];
    if prefix.is_empty() {
        for row in json["results"].as_array().ok_or("日期列表格式变化")? {
            if let (Some(id), Some(d)) = (
                row["id"].as_u64(),
                row["release_date"].as_str().and_then(date),
            ) {
                rows.push((id.to_string(), d))
            }
        }
        Ok((rows, json["next"].is_string()))
    } else {
        for (k, row) in json.as_object().ok_or("日期列表格式变化")? {
            if let (Ok(id), Some(ms)) = (k.parse::<u32>(), row["releasedAt"][0].as_i64()) {
                if let Ok(t) = time::OffsetDateTime::from_unix_timestamp(ms / 1000) {
                    if ms > 0 {
                        rows.push((
                            format!("{prefix}{id}"),
                            t.to_offset(time::macros::offset!(+9)).date(),
                        ));
                    }
                }
            }
        }
        Ok((rows, false))
    }
}
impl Job<'_> {
    pub fn dates(&mut self) -> Result<String> {
        let mut dates = cache(self)?;
        let mut need = self
            .load()?
            .entries
            .iter()
            .filter_map(|p| key(self.on, p))
            .filter(|k| !dates.contains_key(k))
            .collect::<HashSet<_>>();
        let total = need.len();
        for &(prefix, section) in if self.on {
            &[("M", "cards"), ("S", "support-cards")][..]
        } else {
            &[("", "")][..]
        } {
            let mut seen = HashSet::new();
            for page in 1..=1000 {
                if !need.iter().any(|k| k.starts_with(prefix)) {
                    break;
                }
                (self.tell)(Progress::Step(
                    format!("补充发布日期 · 第 {page} 页"),
                    total - need.len(),
                    total,
                ));
                let url = if self.on {
                    format!("{H}/api/v1/{section}")
                } else {
                    format!("{G}/api/cards/?page={page}")
                };
                let (rows, more) = parse_page(&self.fetch(&url)?, prefix)?;
                if let Some((k, _)) = rows.first() {
                    if !seen.insert(k.clone()) {
                        return Err("日期接口返回重复页".into());
                    }
                }
                let mut delta = String::new();
                for (k, d) in rows {
                    need.remove(&k);
                    if dates.insert(k.clone(), d) != Some(d) {
                        delta.push_str(&format!("{k}\t{d}\r\n"))
                    }
                }
                if !delta.is_empty() {
                    append(&self.dir().join("dates.tsv"), delta.trim_end())?
                }
                if !more {
                    break;
                }
            }
        }
        Ok(format!(
            "已补充 {} 个发布日期 · {} 个未知",
            total - need.len(),
            need.len()
        ))
    }
}
#[test]
fn release_fields() {
    assert_eq!(
        detail(
            r#"<tr data-field="release_date"><td><i></i></td><th>Release date</th><td>Dec. 20, 2026</td></tr>"#,
            false
        ),
        date("2026-12-20")
    );
    assert_eq!(
        detail(r#"{"_startAt":"2026-12-19 15:00:00"}"#, true),
        date("2026-12-19")
    );
    let (v, _) = parse_page(r#"{"91":{"releasedAt":[1797660000000,null]}}"#, "M").unwrap();
    assert_eq!(v[0], ("M91".into(), date("2026-12-19").unwrap()));
}
