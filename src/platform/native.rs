use super::CHUNK_SIZE;
use async_channel::Receiver;
use std::{
    io::{ErrorKind, Read},
    path::PathBuf,
    thread,
};
pub fn clock() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%H:%M:%S%.3f")
        .to_string()
}

pub fn portable_root(exe: &std::path::Path) -> Option<&std::path::Path> {
    let folder = exe.parent()?;
    #[cfg(target_os = "macos")]
    let folder = if folder.ends_with("Contents/MacOS") {
        folder.ancestors().nth(3)?
    } else {
        folder
    };
    folder.join("Baud.portable").is_file().then_some(folder)
}

pub fn portable_dir() -> Option<&'static std::path::Path> {
    static PORTABLE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PORTABLE
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            Some(portable_root(&exe)?.join("data"))
        })
        .as_deref()
}

fn storage_file(key: &str) -> Result<std::path::PathBuf, String> {
    portable_dir()
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|path| path.join(".serial-gpui")))
        .map(|path| path.join(format!("{key}.json")))
        .ok_or_else(|| "未找到用户目录".to_string())
}

pub fn load_local(key: &str) -> Result<Option<String>, String> {
    match std::fs::read_to_string(storage_file(key)?) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save_local(key: &str, text: &str) -> Result<(), String> {
    let path = storage_file(key)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| std::fs::write(&temp, text))
        .and_then(|_| std::fs::rename(temp, path))
        .map_err(|e| e.to_string())
}

#[derive(Clone)]
pub struct InputFile {
    pub name: String,
    pub size: u64,
    path: PathBuf,
}

pub fn pick_file(
    cx: &mut gpui::App,
) -> impl Future<Output = Result<Option<InputFile>, String>> + use<> {
    let picker = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("选择发送文件".into()),
    });
    let executor = cx.background_executor().clone();
    async move {
        let paths = picker
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let Some(path) = paths.and_then(|mut paths| paths.pop()) else {
            return Ok(None);
        };
        executor
            .spawn(async move { InputFile::from_path(path).map(Some) })
            .await
    }
}

impl InputFile {
    pub fn from_path(path: PathBuf) -> Result<Self, String> {
        let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("请选择文件".into());
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Ok(Self {
            name,
            size: meta.len(),
            path,
        })
    }

    pub fn chunks(&self) -> Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = async_channel::bounded(1);
        let path = self.path.clone();
        let len = self.size;
        thread::spawn(move || {
            let result = (|| -> std::io::Result<()> {
                let mut file = std::fs::File::open(path)?;
                let mut remaining = len;
                while remaining > 0 && !tx.is_closed() {
                    let mut chunk = vec![0; remaining.min(CHUNK_SIZE as u64) as usize];
                    file.read_exact(&mut chunk)?;
                    remaining -= chunk.len() as u64;
                    if tx.send_blocking(Ok(chunk)).is_err() {
                        break;
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = tx.send_blocking(Err(e.to_string()));
            }
        });
        rx
    }
}

pub fn save_file(
    name: String,
    data: Vec<u8>,
    _: bool,
    cx: &gpui::App,
) -> impl Future<Output = Result<bool, String>> + use<> {
    let dir = std::env::home_dir().unwrap_or_default();
    let choice = cx.prompt_for_new_path(&dir, Some(&name));
    let executor = cx.background_executor().clone();
    async move {
        let Some(path) = choice
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?
        else {
            return Ok(false);
        };
        executor
            .spawn(async move { std::fs::write(path, data).map_err(|e| e.to_string()) })
            .await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamp_is_local_with_milliseconds() {
        let stamp = clock();
        assert_eq!(stamp.len(), 12, "{stamp}");
        assert_eq!(&stamp[8..9], ".");
    }

    #[test]
    fn file_stream_matches_the_source_and_reports_short_reads() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock");
        let original = std::fs::read(&path).unwrap();
        let mut file = InputFile::from_path(path).unwrap();
        assert_eq!(file.name, "Cargo.lock");
        assert_eq!(file.size, original.len() as u64);
        assert!(InputFile::from_path(PathBuf::from(env!("CARGO_MANIFEST_DIR"))).is_err());
        let chunks = file.chunks();
        let mut copy = Vec::new();
        while let Ok(result) = chunks.recv_blocking() {
            let chunk = result.unwrap();
            assert!(chunk.len() <= CHUNK_SIZE);
            copy.extend(chunk);
        }
        assert_eq!(copy, original);
        file.size += 1;
        let chunks = file.chunks();
        let mut failed = false;
        while let Ok(result) = chunks.recv_blocking() {
            failed |= result.is_err();
        }
        assert!(failed);
    }
}
