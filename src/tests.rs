use crate::sites::*;
use crate::{archive::*, Result};
use std::{fs, path::PathBuf, sync::atomic::Ordering};
struct Sandbox(PathBuf);
impl Sandbox {
    fn new(title: &str) -> Self {
        let d = std::env::temp_dir().join(format!(
            "BandGallery-{title}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn make<'a>(p: &Sandbox, on: bool, get: &'a mut dyn FnMut(&str) -> Result<Vec<u8>>) -> Job<'a> {
    Job {
        mask: everyone(on),
        root: p.0.clone(),
        on,
        stop: Stop::default(),
        tell: &|_| {},
        get,
    }
}
fn png(seed: u8) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(400, 350, image::Rgba([seed, 99, 88, 255]));
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
fn mock(u: &str) -> Result<Vec<u8>> {
    let snap = u.contains("support") || u.contains("Support");
    let (cat, id, section, file, num) = if snap {
        ("support", 91, "SupportCard", "snap_full", 3)
    } else {
        ("member", 86, "MemberCard", "member_full", 2)
    };
    if u.ends_with("cards/") {
        Ok(format!(r#"<a href="/intl/ja/{cat}-cards/{id}/" aria-label="A、SSR、1"><strong>测试&amp;名称</strong><img src="/Character/Image/{num}/"/></a>"#).into_bytes())
    } else if u.ends_with(&format!("/{id}/")) {
        Ok(format!(r#"<a href="/assets/intl/Assets/AddressableResources/{section}/{id}/{file}(zh-Hant).png?asset=1">Open</a>"#).into_bytes())
    } else if u.ends_with(".png?asset=1") {
        Ok(png(num))
    } else {
        Err(u.to_owned().into())
    }
}
#[test]
fn incremental_and_repair() -> Result<()> {
    let p = Sandbox::new("增量");
    let calls = std::cell::Cell::new(0);
    let mut get = |u: &str| {
        calls.set(calls.get() + 1);
        mock(u)
    };
    let mut job = make(&p, true, &mut get);
    for (review, expected) in [(false, 6), (false, 2), (true, 4)] {
        calls.set(0);
        job.sync(review)?;
        assert_eq!(calls.get(), expected)
    }
    let s = job.load()?.stats;
    assert_eq!((s.art, s.other), (1, 1));
    let previous = fs::read(&s.recent[0])?;
    fs::remove_file(&s.recent[0])?;
    calls.set(0);
    job.sync(false)?;
    assert_eq!(calls.get(), 4);
    assert_eq!(previous, fs::read(&s.recent[0])?);
    assert!(read(&job.dir().join("images.tsv"))?.contains("MyGO!!!!!\\千早愛音\\カード\\"));
    assert_eq!(read(&job.dir().join("catalog.tsv"))?.lines().count(), 2);
    job.pack()?;
    let first = |d: PathBuf| fs::read_dir(d).unwrap().next().unwrap().unwrap().path();
    let mut z = zip::ZipArchive::new(fs::File::open(first(first(p.0.join("ZIP"))))?)?;
    assert_eq!(z.len(), 2);
    for n in 0..2 {
        let mut file = z.by_index(n)?;
        assert!(file.name().contains("01. MyGO!!!!!/"));
        let mut b = vec![];
        std::io::Read::read_to_end(&mut file, &mut b)?;
        assert!(b == png(2) || b == png(3))
    }
    Ok(())
}
#[test]
fn migration_and_conflicts() -> Result<()> {
    let p = Sandbox::new("原图");
    let dest = Sandbox::new("新目录");
    let mut g = mock;
    let mut job = make(&p, true, &mut g);
    job.sync(false)?;
    set_schedule(&p.0, true, 12, 1798000000)?;
    job.copy(&dest.0)?;
    job.copy(&dest.0)?;
    assert_eq!(schedule(&dest.0, true)?, (24, 1798000000));
    let mut f = mock;
    let q = make(&dest, true, &mut f);
    let pics = q.load()?.stats.recent;
    assert_eq!(pics.len(), 2);
    fs::write(&pics[1], b"conflicting data")?;
    assert!(job.copy(&dest.0).is_err());
    assert_eq!(fs::read(&pics[1])?, b"conflicting data");
    assert_eq!(job.load()?.stats.recent.len(), 2);
    assert!(validate(&p.0.join("sub"), true, &dest.0, Some(&p.0)).is_err());
    assert!(validate(&p.0, true, &p.0, None).is_err());
    job.stop.store(true, Ordering::Relaxed);
    assert!(job.sync(false).is_err());
    Ok(())
}
#[test]
fn legacy_and_pagination() -> Result<()> {
    let p = Sandbox::new("legacy");
    let u = "https://i.bandori.party/u/c/art/sample.png";
    let rel = r"08. MyGO!!!!!\要楽奈\カードイラスト\test.png";
    prepare(&p.0, false)?;
    let file = p.0.join(rel.replace('\\', "/"));
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(&file, b"sample")?;
    fs::write(
        p.0.join("_GARUPA/images.tsv"),
        format!("\u{feff}{u}\tH\t6\t{rel}\r\n"),
    )?;
    let rows = (1..=197)
        .map(|k| format!("{k}\tpage\t{u}\r\n"))
        .collect::<String>();
    fs::write(p.0.join("_GARUPA/cards.tsv"), rows.repeat(2))?;
    let count = std::cell::Cell::new(0);
    let mut get = |url: &str| {
        let n = count.get() + 1;
        count.set(n);
        assert!(url.contains("/cards/") && n <= 197);
        Ok(format!("<a href='/card/{n}/'>card</a><a href='?page=197'>197</a><li class='disabled'><a href='?page={}'>next</a></li>",n+1).into_bytes())
    };
    let mut j = make(&p, false, &mut get);
    j.sync(false)?;
    assert_eq!(count.get(), 197);
    count.set(0);
    j.sync(false)?;
    assert_eq!(count.get(), 2);
    assert_eq!(j.load()?.stats.art, 1);
    Ok(())
}
#[test]
fn unsafe_path_and_corrupt_data() -> Result<()> {
    let p = Sandbox::new("bad");
    prepare(&p.0, true)?;
    let mut get = |u: &str| {
        if u.contains("asset=1") {
            Ok(b"invalid".to_vec())
        } else {
            mock(u)
        }
    };
    let mut j = make(&p, true, &mut get);
    assert!(j.sync(false).is_err());
    assert_eq!(j.load()?.stats.bytes, 0);
    fs::write(
        j.dir().join("images.tsv"),
        "u\tH\t9\t01. MyGO!!!!!\\..\\escape.png\r\n",
    )?;
    assert!(j.load().is_err());
    Ok(())
}
#[test]
fn garupa_names_and_dedup() -> Result<()> {
    let a=garupa(5020,"https://bandori.party/card/5020/Raana-Kaname-Example/","<title>★★★★★</title><tr><td>Title</td><td>縁側?</td></tr><a href='//i.bandori.party/u/c/art/a/1.png'></a><a href='//i.bandori.party/u/c/art/2.png'></a><a href='//i.bandori.party/u/cos/chibi/3.png'></a><a href='//i.bandori.party/u/cos/chibi/3.png'></a>")?;
    assert_eq!(a.len(), 3);
    assert!(a[0].1.ends_with("[5020][★5][要楽奈] 縁側？ (特訓後)"));
    assert!(a[2].1.contains("ちびキャラ"));
    Ok(())
}
#[test]
fn search_names() {
    use crate::photos::{normalized, Photo};
    let snap = Photo::new(
        PathBuf::from(
            "01. MyGO!!!!!/集合/スナップ/[0091][SR][要楽奈＆椎名立希] 神出鬼沒的野貓.png",
        ),
        120,
    );
    assert_eq!(snap.subject(), "要楽奈＆椎名立希");
    assert!(snap.key.contains(&normalized("要乐奈")));
    assert!(snap.key.contains(&normalized("快照")));
    let art = Photo::new(
        PathBuf::from(
            "08. MyGO!!!!!/千早愛音/カードイラスト/[5020][★5][千早愛音] Example (特訓後).png",
        ),
        20,
    );
    for q in ["5020", "千早爱音", "ANON", "特训后", "MyGO"] {
        assert!(art.key.contains(&normalized(q)))
    }
    assert_eq!(art.code, "5020");
    assert!(!art.extra);
    assert_eq!(art.kind, "卡面");
}

#[test]
fn selected_members_and_japanese_display() -> Result<()> {
    let p = Sandbox::new("scope");
    let jp = std::cell::Cell::new(false);
    let mut get = |u: &str| -> Result<Vec<u8>> {
        assert!(!u.contains("zh-TW"));
        if jp.get() {
            assert!(u.ends_with("cards/"));
            return Ok(String::from_utf8(mock(u)?)?
                .replace("测试&amp;名称", "野良猫は神出鬼没")
                .into_bytes());
        }
        mock(u)
    };
    let mut job = make(&p, true, &mut get);
    job.mask = 2;
    job.sync(false)?;
    let s = job.load()?.stats;
    assert_eq!((s.art, s.other), (1, 0));
    job.mask = 4;
    job.sync(false)?;
    let s = job.load()?.stats;
    assert_eq!((s.art, s.other), (1, 1));
    jp.set(true);
    job.sync(false)?;
    let photos = job.load()?.entries;
    assert_eq!(photos.len(), 2);
    assert!(photos.iter().all(|e| e.title == "野良猫は神出鬼没"
        && e.path.is_file()
        && e.path.to_string_lossy().contains("测试")));
    Ok(())
}
#[test]
fn cross_band_and_legacy_paths() -> Result<()> {
    let html = r#"<a href="/intl/ja/support-cards/91/" aria-label="A、SR、1"><strong>野良猫</strong><img src="/Character/Image/3/"><img src="/Character/Image/7/"></a>"#;
    let cards = catalog(html, true)?;
    assert!(cards[0].stem.starts_with("06. 跨团/多人/"));
    assert_eq!(cards[0].mask, 4 | 64);
    let p = Sandbox::new("cross");
    let mut get = mock;
    let j = make(&p, true, &mut get);
    prepare(&p.0, true)?;
    let rel = "06. 合同/集合/スナップ/[0091][SR][要楽奈＆若葉睦] 野良猫.png";
    let path = p.0.join(rel);
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, b"123")?;
    fs::write(j.dir().join("images.tsv"), format!("url\tH\t3\t{rel}\r\n"))?;
    let entries = j.load()?.entries;
    assert_eq!(entries[0].band, "06. 跨团");
    assert_eq!(entries[0].person, "多人");
    assert_eq!(entries[0].path, path);
    j.pack()?;
    let dest = fs::read_dir(p.0.join("ZIP"))?.next().unwrap()?.path();
    let mut zip = zip::ZipArchive::new(fs::File::open(dest.join("06. 跨团.zip"))?)?;
    assert!(zip.by_index(0)?.name().starts_with("06. 跨团/多人/"));
    Ok(())
}
#[test]
fn old_band_scope_change() -> Result<()> {
    let p = Sandbox::new("old_scope");
    let mut get = |u: &str| -> Result<Vec<u8>> {
        if u.contains("/cards/") {
            let (id, who) = if u.ends_with("cards/") {
                (1, "Anon-Chihaya")
            } else {
                (2, "Raana-Kaname")
            };
            return Ok(
                format!("<a href='/card/{id}/{who}-Test/'>card</a><a href='?page=2'>2</a>")
                    .into_bytes(),
            );
        }
        if u.contains("/card/") {
            let id = if u.contains("Raana") { 2 } else { 1 };
            return Ok(format!("<title>★★★★★</title><tr><td>Title</td><td>縁側</td></tr><a href='//i.bandori.party/u/c/art/{id}.png'></a>").into_bytes());
        }
        Ok(png(if u.contains("2.png") { 2 } else { 1 }))
    };
    let mut j = make(&p, false, &mut get);
    j.mask = 1 << 37;
    j.sync(false)?;
    let a = j.load()?.entries;
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].person, "要楽奈");
    j.mask |= 1 << 36;
    j.sync(false)?;
    assert_eq!(j.load()?.entries.len(), 2);
    Ok(())
}

#[test]
fn check_intervals_and_migration() -> Result<()> {
    let p = Sandbox::new("timing");
    prepare(&p.0, true)?;
    for (prev, target) in [
        (0, 0),
        (1, 24),
        (3, 24),
        (6, 24),
        (12, 24),
        (24, 24),
        (72, 168),
        (168, 168),
        (336, 360),
        (360, 360),
        (720, 720),
    ] {
        set_schedule(&p.0, true, prev, 1798000000)?;
        assert_eq!(schedule(&p.0, true)?, (target, 1798000000));
    }
    assert_eq!(
        HOURS.map(crate::state::period),
        ["关闭", "1 天", "7 天", "半个月", "一个月"]
    );
    Ok(())
}

#[test]
fn selected_zip_preserves_games_and_cancels_cleanly() -> Result<()> {
    let root = Sandbox::new("selected");
    let a = root.0.join("08. MyGO!!!!!/要楽奈/カードイラスト/猫.png");
    let b = root.0.join("01. MyGO!!!!!/要楽奈/スナップ/猫.png");
    for p in [&a, &b] {
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, png(1))?;
    }
    let files = [a, b];
    let mut get = mock;
    let job = make(&root, false, &mut get);
    job.pack_selected(&files)?;
    let dir = root.0.join("ZIP");
    let path = fs::read_dir(&dir)?.next().unwrap()?.path();
    let mut z = zip::ZipArchive::new(fs::File::open(path)?)?;
    assert_eq!(z.len(), 2);
    for (i, g) in ["少女乐团派对/", "交织的乐章/"].iter().enumerate() {
        let mut entry = z.by_index(i)?;
        assert!(entry.name().starts_with(g));
        let mut data = vec![];
        std::io::Read::read_to_end(&mut entry, &mut data)?;
        assert_eq!(data, png(1));
    }
    job.stop.store(true, Ordering::Relaxed);
    assert!(job.pack_selected(&files).is_err());
    assert_eq!(fs::read_dir(dir)?.count(), 1);
    Ok(())
}

#[test]
fn dates_and_single_download() -> Result<()> {
    let root = Sandbox::new("dates");
    let export = Sandbox::new("download");
    let mut get = |url: &str| -> Result<Vec<u8>> {
        match url {
            "https://haneoka.org/api/v1/cards" => {
                Ok(br#"{"86":{"releasedAt":[1797660000000]}}"#.to_vec())
            }
            "https://haneoka.org/api/v1/support-cards" => {
                Ok(br#"{"91":{"releasedAt":[1798167600000]}}"#.to_vec())
            }
            _ => mock(url),
        }
    };
    let mut job = make(&root, true, &mut get);
    job.sync(false)?;
    job.dates()?;
    let index = job.load()?;
    assert_eq!(index.entries.len(), 2);
    assert!(index.entries.iter().all(|p| p.released.is_some()));
    let pic = &index.entries[0];
    let target = export.0.join(pic.path.file_name().unwrap());
    job.download_one(&pic.path, &export.0)?;
    assert_eq!(fs::read(&target)?, fs::read(&pic.path)?);
    assert!(job.download_one(&pic.path, &export.0).is_err());
    let mut fail = |_: &str| -> Result<Vec<u8>> { panic!("cached dates must not need network") };
    make(&root, true, &mut fail).dates()?;
    Ok(())
}

#[test]
fn cached_scope_and_repair() -> Result<()> {
    let p = Sandbox::new("cached-scope");
    let hits = std::cell::Cell::new(0);
    let new = std::cell::Cell::new(false);
    let mut get = |u: &str| -> Result<Vec<u8>> {
        if u.contains("/cards/") {
            hits.set(hits.get() + 1);
            let page = u
                .split_once("?page=")
                .map_or(1, |(_, n)| n.parse::<usize>().unwrap());
            let id = if new.get() && page == 1 { 7 } else { page };
            let who = if id == 5 || id == 7 {
                "Raana-Kaname"
            } else {
                "Anon-Chihaya"
            };
            return Ok(
                format!("<a href='/card/{id}/{who}-Test/'>card</a><a href='?page=6'>6</a>")
                    .into_bytes(),
            );
        }
        if u.contains("/card/") {
            let id = u.split("/card/").nth(1).unwrap().split('/').next().unwrap();
            return Ok(format!("<title>★★★</title><tr><td>Title</td><td>縁側</td></tr><a href='//i.bandori.party/u/c/art/{id}.png'></a>").into_bytes());
        }
        Ok(png(u
            .split('/')
            .last()
            .unwrap()
            .split('.')
            .next()
            .unwrap()
            .parse()?))
    };
    let mut job = make(&p, false, &mut get);
    job.mask = 1 << 36;
    job.sync(false)?;
    assert_eq!(hits.replace(0), 6);
    job.mask = 1 << 37;
    job.sync(false)?;
    assert_eq!(hits.replace(0), 2);
    let path = job
        .load()?
        .entries
        .into_iter()
        .find(|v| v.code == "0005")
        .unwrap()
        .path;
    fs::remove_file(&path)?;
    job.sync(false)?;
    assert_eq!(hits.replace(0), 2);
    assert!(path.exists());
    new.set(true);
    job.sync(false)?;
    assert_eq!(hits.replace(0), 3);
    assert!(job.load()?.entries.iter().any(|v| v.code == "0007"));
    job.sync(true)?;
    assert_eq!(hits.replace(0), 6);
    Ok(())
}
