use super::{
    Offer,
    manifest::{self, CURRENT, MAX_MANIFEST},
};
use reqwest::blocking::{Client, Response};
use std::{
    error::Error,
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const LATEST: &str = "https://api.github.com/repos/zyckx/Baud/releases/latest";
const RELEASES: &str = "https://github.com/zyckx/Baud/releases/download";
pub(super) const PREFIX: &str = "baud-update-";
const CHECK: [u64; 3] = [800, 2000, 5000];
const DOWNLOAD: [u64; 3] = [1000, 2500, 5000];

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("Baud")
        .https_only(true)
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|_| "无法建立安全连接".into())
}

enum Failure {
    Temporary(&'static str),
    Stop(String),
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Stop(error)
    }
}

fn request_error(error: reqwest::Error) -> Failure {
    if let Some(status) = error.status() {
        return if matches!(status.as_u16(), 408 | 429 | 500..=599) {
            Failure::Temporary("更新服务暂不可用")
        } else {
            Failure::Stop(format!("更新请求失败 · HTTP {}", status.as_u16()))
        };
    }
    // TLS validation errors can also be classified as connection errors.
    let mut cause = error.source();
    while let Some(detail) = cause {
        if let Some(io) = detail.downcast_ref::<io::Error>() {
            match io.kind() {
                io::ErrorKind::InvalidData
                | io::ErrorKind::InvalidInput
                | io::ErrorKind::PermissionDenied => {
                    return Failure::Stop("无法建立安全连接".into());
                }
                io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::UnexpectedEof
                | io::ErrorKind::BrokenPipe => {
                    return Failure::Temporary("网络连接中断");
                }
                _ => {}
            }
            // A TLS handshake may wrap InvalidData in an outer io::Error.
            cause = io.get_ref().map(|inner| inner as &dyn Error);
            continue;
        }
        cause = detail.source();
    }
    if error.is_timeout() || error.is_connect() {
        Failure::Temporary("更新服务连接失败")
    } else {
        Failure::Stop("更新请求失败".into())
    }
}

fn interrupted(error: io::Error) -> Failure {
    // Blocking responses wrap reqwest's stream errors in io::Error.
    if error.get_ref().is_some_and(|e| e.is::<reqwest::Error>()) {
        Failure::Temporary("网络连接中断")
    } else {
        Failure::Stop("无法读取更新响应".into())
    }
}

fn cache_error(_: io::Error) -> String {
    "无法写入更新缓存，请检查磁盘空间".into()
}

// One retry budget per check or download, shared by all its requests.
struct Requests<F> {
    client: Client,
    delays: std::array::IntoIter<u64, 3>,
    progress: F,
}

impl<F: FnMut(Progress) -> Result<(), String>> Requests<F> {
    fn retry<T>(
        &mut self,
        mut send: impl FnMut(&Client, &mut F) -> Result<T, Failure>,
    ) -> Result<T, String> {
        loop {
            let message = match send(&self.client, &mut self.progress) {
                Ok(value) => return Ok(value),
                Err(Failure::Stop(message)) => return Err(message),
                Err(Failure::Temporary(message)) => message,
            };
            let Some(ms) = self.delays.next() else {
                return Err(message.into());
            };
            let attempt = 3 - self.delays.len() as u8;
            let mut delay = Duration::from_millis(ms);
            let until = Instant::now() + delay;
            loop {
                (self.progress)(Progress::Retrying { attempt, delay })?;
                if delay.is_zero() {
                    break;
                }
                thread::sleep(delay.min(Duration::from_millis(250)));
                delay = until.saturating_duration_since(Instant::now());
            }
        }
    }

    fn fetch(&mut self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        self.retry(|client, _| {
            let response = client
                .get(url)
                .timeout(Duration::from_secs(20))
                .send()
                .and_then(Response::error_for_status)
                .map_err(request_error)?;
            let mut bytes = Vec::new();
            response
                .take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(interrupted)?;
            if bytes.len() as u64 > limit {
                return Err(Failure::Stop("更新信息超出大小限制".into()));
            }
            Ok(bytes)
        })
    }

    fn metadata(&mut self, version: &semver::Version, portable: bool) -> Result<Offer, String> {
        let base = format!("{RELEASES}/v{version}");
        let json = self.fetch(&format!("{base}/update.json"), MAX_MANIFEST)?;
        let signature = self.fetch(&format!("{base}/update.sig"), 64)?;
        let offer = Offer::signed(json, signature, portable)?;
        if offer.version != *version {
            return Err("签名清单与发布版本不一致".into());
        }
        Ok(offer)
    }

    fn package(
        &mut self,
        url: &str,
        path: &Path,
        size: u64,
        offset: u64,
        total: u64,
    ) -> Result<(), String> {
        let mut file = File::create_new(path).map_err(cache_error)?;
        let mut buf = vec![0u8; 128 * 1024];
        self.retry(|client, progress| {
            progress(Progress::Bytes(offset, total))?;
            file.set_len(0)
                .and_then(|_| file.rewind())
                .map_err(cache_error)?;
            let mut response = client
                .get(url)
                .send()
                .and_then(Response::error_for_status)
                .map_err(request_error)?;
            if response.content_length().is_some_and(|n| n != size) {
                return Err(Failure::Stop("更新包大小不匹配".into()));
            }
            let mut done = 0;
            loop {
                let count = response.read(&mut buf).map_err(interrupted)?;
                if count == 0 {
                    break;
                }
                done += count as u64;
                if done > size {
                    return Err(Failure::Stop("更新包超出签名清单大小".into()));
                }
                file.write_all(&buf[..count]).map_err(cache_error)?;
                progress(Progress::Bytes(offset + done, total))?;
            }
            if done != size {
                return Err(Failure::Stop("更新包大小不匹配".into()));
            }
            Ok(())
        })?;
        file.sync_all().map_err(cache_error)
    }

    fn receive(
        &mut self,
        offer: &Offer,
        dir: &Path,
        offset: u64,
        total: u64,
    ) -> Result<(), String> {
        let asset = &offer.asset;
        let url = format!("{RELEASES}/v{}/{}", offer.version, asset.name);
        fs::create_dir(dir).map_err(cache_error)?;
        fs::write(dir.join("update.json"), &offer.json).map_err(cache_error)?;
        fs::write(dir.join("update.sig"), &offer.signature).map_err(cache_error)?;
        self.package(&url, &dir.join(&asset.name), asset.size, offset, total)?;
        (self.progress)(Progress::Verifying)?;
        offer.check_file(dir)?;
        Ok(())
    }
}

pub fn latest(
    mut progress: impl FnMut(Progress) -> Result<(), String>,
) -> Result<Option<Offer>, String> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let mut requests = Requests {
        client: client()?,
        delays: CHECK.into_iter(),
        progress: &mut progress,
    };
    let data = requests.fetch(LATEST, 1024 * 1024)?;
    let release: Release = serde_json::from_slice(&data).map_err(|_| "无法解析发布信息")?;
    let tag = release.tag_name.strip_prefix('v').ok_or("版本格式错误")?;
    let v = manifest::stable(tag)?;
    if v <= manifest::stable(CURRENT)? {
        return Ok(None);
    }
    requests
        .metadata(&v, crate::platform::portable_dir().is_some())
        .map(Some)
}

pub struct Ready {
    pub(super) dir: TempDir,
    pub version: semver::Version,
}

pub enum Progress {
    Bytes(u64, u64),
    Verifying,
    Retrying { attempt: u8, delay: Duration },
}

impl Offer {
    pub fn size(&self) -> u64 {
        self.asset.size
    }

    pub fn download(
        &self,
        mut progress: impl FnMut(Progress) -> Result<(), String>,
    ) -> Result<Ready, String> {
        let mut requests = Requests {
            client: client()?,
            delays: DOWNLOAD.into_iter(),
            progress: &mut progress,
        };
        let portable = crate::platform::portable_dir().is_some();
        let mut builder = tempfile::Builder::new();
        builder.prefix(PREFIX).rand_bytes(16);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir().map_err(|_| "无法创建更新目录")?;
        let old = if portable {
            None
        } else {
            Some(requests.metadata(&manifest::stable(CURRENT)?, false)?)
        };
        let total = self.size() + old.as_ref().map_or(0, Offer::size);
        requests.receive(self, &dir.path().join("new"), 0, total)?;
        if let Some(old) = old {
            requests.receive(&old, &dir.path().join("old"), self.size(), total)?;
        }
        Ok(Ready {
            dir,
            version: self.version.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };

    fn mock(responses: &'static [(u16, usize, &str)]) -> String {
        let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/package", socket.local_addr().unwrap());
        thread::spawn(move || {
            for (status, size, body) in responses {
                let (mut stream, _) = socket.accept().unwrap();
                for line in BufReader::new(&stream).lines() {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n{body}").unwrap();
            }
        });
        url
    }

    fn local<F: FnMut(Progress) -> Result<(), String>>(progress: F) -> Requests<F> {
        Requests {
            client: Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(3))
                .retry(reqwest::retry::never())
                .build()
                .unwrap(),
            delays: [0; 3].into_iter(),
            progress,
        }
    }

    #[test]
    fn transient_http_statuses_share_three_retries() {
        let url = mock(&[
            (408, 0, ""),
            (429, 0, ""),
            (503, 0, ""),
            (200, 2, "ok"),
            (500, 0, ""),
        ]);
        let mut attempts = vec![];
        let mut requests = local(|p| {
            if let Progress::Retrying { attempt, delay } = p {
                assert!(delay.is_zero());
                attempts.push(attempt);
            }
            Ok(())
        });
        assert_eq!(requests.fetch(&url, 2).unwrap(), b"ok");
        assert!(requests.fetch(&url, 2).is_err());
        assert_eq!(attempts, [1, 2, 3]);
    }

    #[test]
    fn interrupted_response_restarts_just_the_incomplete_package() {
        let url = mock(&[(200, 4, "done"), (200, 6, "bad"), (200, 6, "second")]);
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        let mut requests = local(|_| Ok(()));
        requests.package(&url, &first, 4, 0, 10).unwrap();
        requests.package(&url, &second, 6, 4, 10).unwrap();
        assert_eq!(requests.delays.len(), 2);
        assert_eq!(fs::read(first).unwrap(), b"done");
        assert_eq!(fs::read(second).unwrap(), b"second");
    }

    #[test]
    fn permanent_http_size_and_local_errors_stop_immediately() {
        let url = mock(&[(404, 0, ""), (200, 4, "long"), (200, 4, "long")]);
        let mut requests = local(|p| {
            assert!(!matches!(p, Progress::Retrying { .. }));
            Ok(())
        });
        assert!(requests.fetch(&url, 2).is_err());
        assert!(requests.fetch(&url, 2).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package");
        assert!(requests.package(&url, &path, 2, 0, 2).is_err());
        assert!(requests.package(&url, &path, 2, 0, 2).is_err());
    }

    #[test]
    fn waiting_can_be_cancelled_before_retrying() {
        let mut requests = local(|p| match p {
            Progress::Retrying { attempt: 1, delay } if delay == Duration::from_secs(1) => Ok(()),
            Progress::Retrying { attempt: 1, .. } => Err("取消".into()),
            _ => panic!("unexpected update event"),
        });
        requests.delays = DOWNLOAD.into_iter();
        let mut sends = 0;
        let result = requests.retry::<()>(|_, _| {
            sends += 1;
            Err(Failure::Temporary("超时"))
        });
        assert_eq!(result, Err("取消".into()));
        assert_eq!(sends, 1);
    }
}
