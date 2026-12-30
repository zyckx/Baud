use ring::signature::{ED25519, UnparsedPublicKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    env::consts::{ARCH, OS},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

pub(super) const MAX_MANIFEST: u64 = 128 * 1024;
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
pub(super) const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Deserialize)]
pub(super) struct Asset {
    pub name: String,
    pub size: u64,
    sha256: String,
}
#[derive(Deserialize)]
struct Manifest {
    version: String,
    notes: String,
    assets: Vec<Asset>,
}

pub(crate) struct Offer {
    pub version: Version,
    pub notes: String,
    pub(super) asset: Asset,
    pub(super) json: Vec<u8>,
    pub(super) signature: Vec<u8>,
}

pub(super) fn stable(value: &str) -> Result<Version, String> {
    Version::parse(value)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .ok_or_else(|| "更新版本格式错误".into())
}

fn name(os: &str, arch: &str, version: &Version, portable: bool) -> Result<String, String> {
    let (platform, extension) = match (os, arch) {
        ("windows", "x86_64") => (
            "windows-x64",
            if portable {
                "portable.zip"
            } else {
                "setup.exe"
            },
        ),
        ("linux", "x86_64") => (
            "linux-x64",
            if portable {
                "portable.tar.gz"
            } else {
                "setup.deb"
            },
        ),
        ("macos", "x86_64") => (
            "macos-x64",
            if portable {
                "portable.tar.gz"
            } else {
                "setup.pkg"
            },
        ),
        ("macos", "aarch64") => (
            "macos-arm64",
            if portable {
                "portable.tar.gz"
            } else {
                "setup.pkg"
            },
        ),
        _ => return Err("此平台没有对应的更新包".into()),
    };
    Ok(format!("Baud-{version}-{platform}-{extension}"))
}

fn hex32(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 || !value.is_ascii() {
        return None;
    }
    let mut result = [0; 32];
    for (i, b) in result.iter_mut().enumerate() {
        *b = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(result)
}

impl Offer {
    pub(super) fn signed(
        json: Vec<u8>,
        signature: Vec<u8>,
        portable: bool,
    ) -> Result<Self, String> {
        let key = option_env!("BAUD_UPDATE_PUBLIC_KEY")
            .and_then(hex32)
            .ok_or("当前构建未配置更新公钥")?;
        Self::parse(json, signature, portable, &key)
    }
    fn parse(
        json: Vec<u8>,
        signature: Vec<u8>,
        portable: bool,
        key: &[u8; 32],
    ) -> Result<Self, String> {
        UnparsedPublicKey::new(&ED25519, key)
            .verify(&json, &signature)
            .map_err(|_| "更新清单签名无效")?;
        let data: Manifest = serde_json::from_slice(&json).map_err(|_| "更新清单无法解析")?;
        let version = stable(&data.version)?;
        let file = name(OS, ARCH, &version, portable)?;
        let mut matches = data.assets.into_iter().filter(|a| a.name == file);
        let asset = matches.next().ok_or("未找到匹配的更新包")?;
        if matches.next().is_some()
            || !(1..=MAX_PACKAGE).contains(&asset.size)
            || hex32(&asset.sha256).is_none()
        {
            return Err("更新包信息无效".into());
        }
        Ok(Self {
            version,
            notes: data.notes,
            asset,
            json,
            signature,
        })
    }

    pub(super) fn check_file(&self, dir: &Path) -> Result<PathBuf, String> {
        let path = dir.join(&self.asset.name);
        let mut file = File::open(&path).map_err(|_| "找不到已下载的更新包")?;
        let mut sha = Sha256::new();
        let mut buf = [0u8; 32 * 1024];
        let mut len = 0;
        loop {
            let n = file.read(&mut buf).map_err(|_| "更新包读取失败")?;
            len += n as u64;
            if n == 0 || len > self.asset.size {
                break;
            }
            sha.update(&buf[..n]);
        }
        let digest: [u8; 32] = sha.finalize().into();
        if len != self.asset.size || Some(digest) != hex32(&self.asset.sha256) {
            return Err("更新包完整性校验失败".into());
        }
        Ok(path)
    }
}

pub(super) fn limited(mut source: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    source
        .by_ref()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取更新信息")?;
    if bytes.len() as u64 > limit {
        return Err("更新信息超出大小限制".into());
    }
    Ok(bytes)
}

pub(super) fn saved(dir: &Path, portable: bool) -> Result<Offer, String> {
    let read = |name: &str, limit| {
        limited(
            File::open(dir.join(name)).map_err(|_| "本地更新清单缺失")?,
            limit,
        )
    };
    Offer::signed(
        read("update.json", MAX_MANIFEST)?,
        read("update.sig", 64)?,
        portable,
    )
}

pub(super) fn checked_plan(new_dir: &Path, old_dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let new = saved(new_dir, false)?;
    let old = saved(old_dir, false)?;
    if old.version != stable(CURRENT)? || new.version <= old.version {
        return Err("更新版本或回滚版本不匹配".into());
    }
    Ok((new.check_file(new_dir)?, old.check_file(old_dir)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    #[test]
    fn signed_metadata_binds_version_edition_and_payload() {
        let rng = SystemRandom::new();
        let pair =
            Ed25519KeyPair::from_pkcs8(Ed25519KeyPair::generate_pkcs8(&rng).unwrap().as_ref())
                .unwrap();
        let key = pair.public_key().as_ref().try_into().unwrap();
        let file = name(OS, ARCH, &stable("1.1.0").unwrap(), true).unwrap();
        let json=serde_json::to_vec(&serde_json::json!({"version":"1.1.0","notes":"new","assets":[{"name":file,"size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]})).unwrap();
        let sig = pair.sign(&json).as_ref().to_vec();
        let offer = Offer::parse(json.clone(), sig.clone(), true, key).unwrap();
        assert!(Offer::parse(json.clone(), sig.clone(), false, key).is_err());
        assert!(Offer::parse(json.clone(), sig.clone(), true, &[0; 32]).is_err());
        let mut modified = json;
        modified.push(b' ');
        assert!(Offer::parse(modified, sig, true, key).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file);
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(offer.check_file(dir.path()).unwrap(), path);
        for data in [b"abd".as_slice(), b"ab", b"abcd"] {
            std::fs::write(&path, data).unwrap();
            assert!(offer.check_file(dir.path()).is_err());
        }
    }
    #[test]
    fn selects_all_eight_desktop_packages() {
        for (os, arch, slug, ext) in [
            ("macos", "x86_64", "macos-x64", "pkg"),
            ("macos", "aarch64", "macos-arm64", "pkg"),
            ("linux", "x86_64", "linux-x64", "deb"),
            ("windows", "x86_64", "windows-x64", "exe"),
        ] {
            let v = stable("0.10.0").unwrap();
            assert_eq!(
                name(os, arch, &v, false).unwrap(),
                format!("Baud-0.10.0-{slug}-setup.{ext}")
            );
            let extension = if os == "windows" { "zip" } else { "tar.gz" };
            assert_eq!(
                name(os, arch, &v, true).unwrap(),
                format!("Baud-0.10.0-{slug}-portable.{extension}")
            );
        }
        assert!(stable("0.4.0-beta.1").is_err());
        assert!(stable("0.4.0+build").is_err());
        assert!(stable("0.10.0").unwrap() > stable("0.9.0").unwrap());
    }
}
