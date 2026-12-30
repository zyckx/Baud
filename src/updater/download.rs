use super::{
    Offer,
    manifest::{self, CURRENT, MAX_MANIFEST},
};
use reqwest::blocking::{Client, Response};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    time::Duration,
};
use tempfile::TempDir;

const LATEST: &str = "https://api.github.com/repos/zyckx/Baud/releases/latest";
const RELEASES: &str = "https://github.com/zyckx/Baud/releases/download";
pub(super) const PREFIX: &str = "baud-update-";

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("Baud")
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|_| "无法建立安全连接".into())
}

fn fetch(client: &Client, url: &str) -> Result<Response, String> {
    client
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .and_then(Response::error_for_status)
        .map_err(|_| "更新信息暂不可用".into())
}

fn metadata(client: &Client, version: &semver::Version, portable: bool) -> Result<Offer, String> {
    let base = format!("{RELEASES}/v{version}");
    let json = manifest::limited(fetch(client, &format!("{base}/update.json"))?, MAX_MANIFEST)?;
    let signature = manifest::limited(fetch(client, &format!("{base}/update.sig"))?, 64)?;
    let offer = Offer::signed(json, signature, portable)?;
    if offer.version != *version {
        return Err("签名清单与发布版本不一致".into());
    }
    Ok(offer)
}

pub fn latest() -> Result<Option<Offer>, String> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let client = client()?;
    let data = manifest::limited(fetch(&client, LATEST)?, 1024 * 1024)?;
    let release: Release = serde_json::from_slice(&data).map_err(|_| "无法解析发布信息")?;
    let tag = release.tag_name.strip_prefix('v').ok_or("版本格式错误")?;
    let v = manifest::stable(tag)?;
    if v <= manifest::stable(CURRENT)? {
        return Ok(None);
    }
    metadata(&client, &v, crate::platform::portable_dir().is_some()).map(Some)
}

pub struct Ready {
    pub(super) dir: TempDir,
    pub version: semver::Version,
}

pub enum Progress {
    Bytes(u64, u64),
    Verifying,
}

fn receive(
    client: &Client,
    offer: &Offer,
    dir: &Path,
    progress: &mut impl FnMut(Progress) -> Result<(), String>,
    offset: u64,
    total: u64,
) -> Result<(), String> {
    let asset = &offer.asset;
    let url = format!("{RELEASES}/v{}/{}", offer.version, asset.name);
    let io_error = |_| "无法写入更新缓存，请检查磁盘空间";
    fs::create_dir(dir).map_err(io_error)?;
    fs::write(dir.join("update.json"), &offer.json).map_err(io_error)?;
    fs::write(dir.join("update.sig"), &offer.signature).map_err(io_error)?;
    progress(Progress::Bytes(offset, total))?;
    let mut response = client
        .get(url)
        .send()
        .and_then(Response::error_for_status)
        .map_err(|_| "下载更新包失败")?;
    if response.content_length().is_some_and(|n| n != asset.size) {
        return Err("更新包大小不匹配".into());
    }
    let mut file = File::create_new(dir.join(&asset.name)).map_err(io_error)?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut done = 0;
    loop {
        let count = response.read(&mut buf).map_err(|_| "网络连接中断")?;
        if count == 0 {
            break;
        }
        done += count as u64;
        if done > asset.size {
            return Err("更新包超出签名清单大小".into());
        }
        file.write_all(&buf[..count]).map_err(io_error)?;
        progress(Progress::Bytes(offset + done, total))?;
    }
    file.sync_all().map_err(io_error)?;
    drop(file);
    progress(Progress::Verifying)?;
    offer.check_file(dir)?;
    Ok(())
}

impl Offer {
    pub fn size(&self) -> u64 {
        self.asset.size
    }

    pub fn download(
        &self,
        mut progress: impl FnMut(Progress) -> Result<(), String>,
    ) -> Result<Ready, String> {
        let client = client()?;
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
            Some(
                metadata(&client, &manifest::stable(CURRENT)?, false)
                    .map_err(|_| "无法验证当前版本的回滚包")?,
            )
        };
        let total = self.size() + old.as_ref().map_or(0, Offer::size);
        receive(
            &client,
            self,
            &dir.path().join("new"),
            &mut progress,
            0,
            total,
        )?;
        if let Some(old) = old {
            receive(
                &client,
                &old,
                &dir.path().join("old"),
                &mut progress,
                self.size(),
                total,
            )?;
        }
        Ok(Ready {
            dir,
            version: self.version.clone(),
        })
    }
}
