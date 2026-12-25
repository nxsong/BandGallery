use crate::{archive::*, Result};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        if raw.is_null() {
            Err(std::io::Error::last_os_error().into())
        } else {
            Ok(Self(raw))
        }
    }
    fn number(&self, header: u32) -> Option<u32> {
        let mut value = 0u32;
        let mut size = 4;
        unsafe {
            (WinHttpQueryHeaders(
                self.0,
                header | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut value as *mut u32).cast(),
                &mut size,
                null_mut(),
            ) != 0)
                .then_some(value)
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn ok(code: i32) -> Result<()> {
    if code == 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub struct Client {
    session: Option<Handle>,
    on: bool,
    next: Instant,
    stop: Stop,
}
impl Client {
    pub fn new(on: bool, stop: Stop) -> Self {
        Self {
            session: None,
            on,
            next: Instant::now(),
            stop,
        }
    }
    fn once(
        &mut self,
        tell: &dyn Fn(Progress),
        domain: &str,
        path: &str,
    ) -> Result<(u32, u32, Vec<u8>)> {
        // Synchronous handles stay on one worker and close in reverse creation order.
        unsafe {
            if self.session.is_none() {
                let s = Handle::new(WinHttpOpen(
                    wide(concat!("BandGallery/", env!("CARGO_PKG_VERSION"))).as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    null(),
                    null(),
                    0,
                ))?;
                ok(WinHttpSetTimeouts(s.0, 10000, 20000, 25000, 30000))?;
                self.session = Some(s)
            }
            let conn = Handle::new(WinHttpConnect(
                self.session.as_ref().unwrap().0,
                wide(domain).as_ptr(),
                443,
                0,
            ))?;
            let (origin, lang) = if self.on {
                ("https://haneoka.org/intl/ja/", "ja-JP,ja;q=0.9")
            } else {
                ("https://bandori.party/cards/", "en-US,en;q=0.9")
            };
            let github = matches!(domain, "api.github.com" | "github.com");
            let referer = wide(origin);
            let req = Handle::new(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                wide(path).as_ptr(),
                null(),
                if github { null() } else { referer.as_ptr() },
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let policy = if domain == "github.com" {
                WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
            } else {
                WINHTTP_OPTION_REDIRECT_POLICY_NEVER
            };
            ok(WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32).cast(),
                4,
            ))?;
            let headers = wide(&format!(
                "Accept-Language: {lang}\r\nAccept-Encoding: identity\r\n"
            ));
            ok(WinHttpSendRequest(
                req.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                null(),
                0,
                0,
                0,
            ))?;
            ok(WinHttpReceiveResponse(req.0, null_mut()))?;
            let code = req
                .number(WINHTTP_QUERY_STATUS_CODE)
                .ok_or("未收到状态码")?;
            if code != 200 {
                return Ok((
                    code,
                    req.number(WINHTTP_QUERY_RETRY_AFTER).unwrap_or(0),
                    vec![],
                ));
            }
            let mut buf = vec![0u8; 65536];
            let mut data = Vec::new();
            loop {
                check(&self.stop)?;
                let mut n = 0;
                ok(WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut n,
                ))?;
                if n == 0 {
                    break;
                }
                if data.len() + n as usize > 67108864 {
                    return Err("文件过大".into());
                }
                data.extend_from_slice(&buf[..n as usize]);
                tell(Progress::Traffic(n as u64));
            }
            if req
                .number(WINHTTP_QUERY_CONTENT_LENGTH)
                .is_some_and(|len| len as usize != data.len())
            {
                return Err("传输不完整".into());
            }
            Ok((200, 0, data))
        }
    }
    pub fn github(&mut self, path: &str, asset: bool) -> Result<Vec<u8>> {
        let host = if asset {
            "github.com"
        } else {
            "api.github.com"
        };
        let (status, _, bytes) = self.once(&|_| {}, host, path)?;
        match status {
            200 => Ok(bytes),
            404 => Err("暂未找到正式发布包".into()),
            403 | 429 => Err("GitHub 限流，请稍后再试".into()),
            _ => Err(format!("GitHub 返回 HTTP {status}").into()),
        }
    }
    pub fn get(&mut self, url: &str, tell: &dyn Fn(Progress)) -> Result<Vec<u8>> {
        let (host, tail) = url
            .strip_prefix("https://")
            .and_then(|s| s.split_once('/'))
            .ok_or("无效链接")?;
        if !(if self.on {
            host == "haneoka.org"
        } else {
            matches!(
                host,
                "bandori.party" | "i.bandori.party" | "www.bandori.party"
            )
        }) || tail.chars().any(char::is_control)
        {
            return Err("已跳过站外链接".into());
        }
        for attempt in 1..=3 {
            while self.next > Instant::now() {
                check(&self.stop)?;
                std::thread::sleep(Duration::from_millis(80))
            }
            check(&self.stop)?;
            self.next = Instant::now() + Duration::from_millis(if self.on { 1600 } else { 800 });
            let mut delay = 3 * attempt;
            let error = match self.once(tell, host, &format!("/{tail}")) {
                Ok((200, _, bytes)) => return Ok(bytes),
                Ok((401 | 403, _, _)) => return Err("停止访问 · 网站拒绝访问".into()),
                Ok((429, wait, _)) => {
                    if wait > 900 || attempt == 3 {
                        return Err("停止访问 · 网站限流，请稍后再试".into());
                    }
                    delay = 90.max(wait as u64);
                    "HTTP 429".into()
                }
                Ok((code, _, _)) if code < 500 => return Err(format!("HTTP {code} · {url}").into()),
                Ok((code, wait, _)) => {
                    if wait > 900 {
                        return Err("停止访问 · 站点暂不可用".into());
                    }
                    delay = delay.max(wait as u64);
                    format!("HTTP {code}")
                }
                Err(e) => e.to_string(),
            };
            if attempt == 3 {
                return Err(error.into());
            }
            tell(Progress::Info(format!("{error} · {delay} 秒后重试")));
            self.next = Instant::now() + Duration::from_secs(delay);
        }
        unreachable!()
    }
}
