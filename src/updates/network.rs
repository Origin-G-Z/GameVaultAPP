//! The updater owns its WinRT requests on a worker thread. Each wait is
//! cancellable, including proxy/DNS, headers and a stalled response body.
use super::*;
use windows::{
    Foundation::Uri,
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    Web::Http::{
        Filters::*, HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage,
        HttpResponseMessage,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, RuntimeType},
};
use windows_future::{AsyncOperationWithProgressCompletedHandler, IAsyncOperationWithProgress};

pub(super) const CHECK: Duration = Duration::from_secs(16);
pub(super) const DOWNLOAD: Duration = Duration::from_secs(20 * 60);
pub(super) const STALL: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(100);
const META_LIMIT: usize = 2 * 1024 * 1024;
#[cfg(test)]
mod tests;

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
pub(super) struct Client<'a> {
    http: HttpClient,
    _apartment: Apartment,
    cancel: &'a AtomicBool,
    until: Instant,
}
impl<'a> Client<'a> {
    pub(super) fn new(cancel: &'a AtomicBool, until: Instant) -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? }
        let apartment = Apartment;
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowAutoRedirect(false)?;
        filter.SetAllowUI(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        filter
            .CacheControl()?
            .SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        filter
            .CacheControl()?
            .SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        Ok(Self {
            http: HttpClient::Create(&filter)?,
            _apartment: apartment,
            cancel,
            until,
        })
    }
    fn remaining(&self, deadline: Instant) -> Result<Duration> {
        ensure!(!self.cancel.load(Ordering::Acquire), "更新已取消");
        let now = Instant::now();
        ensure!(now < self.until, "更新请求超过总时限，请检查网络后重试");
        ensure!(now < deadline, "连接长时间没有响应");
        Ok(deadline.min(self.until) - now)
    }
    fn wait<T: RuntimeType + 'static, P: RuntimeType + 'static>(
        &self,
        op: IAsyncOperationWithProgress<T, P>,
        deadline: Instant,
    ) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        op.SetCompleted(&AsyncOperationWithProgressCompletedHandler::<T, P>::new(
            move |_, _| {
                let _ = tx.send(());
                Ok(())
            },
        ))?;
        loop {
            let left = self.remaining(deadline).inspect_err(|_| {
                let _ = op.Cancel();
            })?;
            match rx.recv_timeout(left.min(POLL)) {
                Ok(()) => {
                    self.remaining(deadline)?;
                    return op.GetResults().context("网络连接中断，请检查网络后重试");
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => bail!("网络请求已中断"),
            }
        }
    }
    fn get(
        &self,
        url: &str,
        accept: &str,
        offset: usize,
        deadline: Instant,
    ) -> Result<HttpResponseMessage> {
        self.remaining(deadline)?;
        let req =
            HttpRequestMessage::Create(&HttpMethod::Get()?, &Uri::CreateUri(&HSTRING::from(url))?)?;
        let headers = req.Headers()?;
        headers.Append(
            &"User-Agent".into(),
            &concat!("GameVault/", env!("CARGO_PKG_VERSION")).into(),
        )?;
        headers.Append(&"Accept".into(), &accept.into())?;
        if offset != 0 {
            headers.Append(&"Range".into(), &format!("bytes={offset}-").into())?;
        }
        let op = self
            .http
            .SendRequestWithOptionAsync(&req, HttpCompletionOption::ResponseHeadersRead)?;
        self.wait(op, deadline)
    }
    fn read(
        &self,
        res: &HttpResponseMessage,
        out: &mut Vec<u8>,
        limit: usize,
        idle: Duration,
        first_byte: Instant,
        mut progress: impl FnMut(usize),
    ) -> Result<()> {
        let stream = self.wait(res.Content()?.ReadAsInputStreamAsync()?, first_byte)?;
        const BLOCK: u32 = 64 * 1024;
        let buf = Buffer::Create(BLOCK)?;
        let mut deadline = first_byte;
        loop {
            self.remaining(deadline)?;
            let data = self.wait(
                stream.ReadAsync(&buf, BLOCK, InputStreamOptions::Partial)?,
                deadline,
            )?;
            let size = data.Length()? as usize;
            if size == 0 {
                break;
            }
            let pos = out.len();
            ensure!(pos + size <= limit, "服务器返回的文件过大");
            out.resize(pos + size, 0);
            // Keep only bytes actually read if a transport fails mid-chunk.
            DataReader::FromBuffer(&data)
                .and_then(|r| r.ReadBytes(&mut out[pos..]))
                .inspect_err(|_| out.truncate(pos))?;
            progress(out.len());
            deadline = Instant::now() + idle;
        }
        Ok(())
    }
    pub(super) fn latest(&self) -> Result<String> {
        let res = self.get(
            &format!("{RELEASES}/latest"),
            "text/html",
            0,
            Instant::now() + Duration::from_secs(6),
        )?;
        location(&res)?.context("未返回发布地址")
    }
    pub(super) fn metadata(&self, relative: &str) -> Result<(u32, Vec<u8>)> {
        let res = self.get(
            &format!("https://api.github.com{API}{relative}"),
            "application/vnd.github+json",
            0,
            self.until,
        )?;
        let code = res.StatusCode()?.0 as u32;
        let mut body = Vec::new();
        if code == 200 {
            let idle = Duration::from_secs(6);
            self.read(
                &res,
                &mut body,
                META_LIMIT,
                idle,
                Instant::now() + idle,
                |_| {},
            )?;
        }
        Ok((code, body))
    }
}

fn location(res: &HttpResponseMessage) -> Result<Option<String>> {
    if matches!(res.StatusCode()?.0, 301 | 302 | 303 | 307 | 308) {
        return Ok(Some(res.Headers()?.Lookup(&"Location".into())?.to_string()));
    }
    Ok(None)
}

// An ignored Range request is a new file. A 206 must describe exactly the
// remaining suffix of this release, and the final SHA-256 is always checked.
fn offset_for(code: i32, range: &str, offset: usize, total: usize) -> Result<usize> {
    match code {
        200 => Ok(0),
        206 if offset > 0
            && offset < total
            && range == format!("bytes {offset}-{}/{total}", total - 1) =>
        {
            Ok(offset)
        }
        206 | 416 => bail!("服务器返回的续传位置不匹配，请重新下载"),
        _ => bail!("下载更新失败（HTTP {code}）"),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub received: usize,
    pub speed: usize,
    pub attempt: u8,
}
pub(super) fn download(
    release: &Release,
    cancel: &AtomicBool,
    until: Instant,
    bytes: &mut Vec<u8>,
    report: impl FnMut(Progress),
) -> Result<()> {
    let api = format!("https://api.github.com{API}/assets/{}", release.asset);
    transfer(
        release,
        cancel,
        until,
        bytes,
        report,
        [&release.download_url, &api],
    )
}
fn transfer(
    release: &Release,
    cancel: &AtomicBool,
    until: Instant,
    bytes: &mut Vec<u8>,
    mut report: impl FnMut(Progress),
    sources: [&str; 2],
) -> Result<()> {
    ensure!(
        release.compatible
            && release.size > 0
            && release.size <= LIMIT
            && bytes.len() < release.size,
        "更新文件信息无效"
    );
    let client = Client::new(cancel, until)?;
    for attempt in 1..=2 {
        let mut last = (Instant::now(), bytes.len());
        report(Progress {
            received: last.1,
            speed: 0,
            attempt,
        });
        let mut retry = true;
        let result = (|| -> Result<()> {
            // Always obtain a fresh signed URL on retry. Never reuse one
            // supplied by the WebView or forward the API request's headers.
            let mut url = sources[usize::from(attempt - 1)].to_owned();
            let first_byte = Instant::now() + STALL;
            for _ in 0..4 {
                let res = client.get(&url, "application/octet-stream", bytes.len(), first_byte)?;
                if let Some(target) = location(&res)? {
                    retry = false;
                    let (host, path) = redirect_target(&target)?;
                    url = format!("https://{host}{path}");
                    retry = true;
                    continue;
                }
                let code = res.StatusCode()?.0;
                retry = matches!(code, 408 | 500 | 502 | 503 | 504);
                let range = if code == 206 {
                    res.Content()?
                        .Headers()?
                        .Lookup(&"Content-Range".into())?
                        .to_string()
                } else {
                    String::new()
                };
                let offset =
                    offset_for(code, &range, bytes.len(), release.size).inspect_err(|_| {
                        if matches!(code, 206 | 416) {
                            bytes.clear()
                        }
                    })?;
                if offset != bytes.len() {
                    bytes.clear();
                    last = (Instant::now(), 0);
                    report(Progress {
                        received: 0,
                        speed: 0,
                        attempt,
                    });
                }
                retry = true;
                client.read(&res, bytes, release.size, STALL, first_byte, |received| {
                    let secs = last.0.elapsed().as_secs_f64();
                    if last.1 == offset || secs >= 0.5 || received == release.size {
                        let speed = if secs >= 0.1 {
                            ((received - last.1) as f64 / secs) as usize
                        } else {
                            0
                        };
                        report(Progress {
                            received,
                            speed,
                            attempt,
                        });
                        last = (Instant::now(), received);
                    }
                })?;
                ensure!(
                    bytes.len() == release.size,
                    "连接中断，更新文件尚未下载完整"
                );
                return Ok(());
            }
            retry = false;
            bail!("下载重定向过多")
        })();
        if result.is_ok() {
            client.remaining(until)?;
            return verify_bytes(release, bytes).inspect_err(|_| bytes.clear());
        }
        if bytes.len() >= release.size {
            bytes.clear();
            return result;
        }
        if !retry || attempt == 2 || Instant::now() >= until {
            return result;
        }
        for _ in 0..10 {
            client.remaining(until)?;
            thread::sleep(POLL);
        }
    }
    unreachable!()
}
