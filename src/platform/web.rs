use super::CHUNK_SIZE;
use async_channel::Receiver;
use js_sys::{Promise, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
#[wasm_bindgen(module = "/web/platform.mjs")]
extern "C" {
    pub fn ready();
    pub fn clock() -> String;
    pub fn download(name: &str, bytes: &[u8], binary: bool);
    #[wasm_bindgen(catch, js_name = loadLocal)]
    fn load(key: &str) -> Result<Option<String>, JsValue>;
    #[wasm_bindgen(catch, js_name = saveLocal)]
    fn store(key: &str, text: &str) -> Result<(), JsValue>;

    #[derive(Clone)]
    type BrowserFile;
    #[wasm_bindgen(method, getter)]
    fn name(this: &BrowserFile) -> String;
    #[wasm_bindgen(method, getter)]
    fn size(this: &BrowserFile) -> f64;
    #[wasm_bindgen(js_name=pickFile)]
    fn select_file() -> Promise;
    #[wasm_bindgen(catch,js_name=fileChunk)]
    async fn file_chunk(file: &BrowserFile, start: f64, end: f64) -> Result<Uint8Array, JsValue>;

}
fn message(error: JsValue) -> String {
    js_sys::Error::from(error).message().into()
}

pub fn load_local(key: &str) -> Result<Option<String>, String> {
    load(key).map_err(message)
}

pub fn save_local(key: &str, text: &str) -> Result<(), String> {
    store(key, text).map_err(message)
}

#[derive(Clone)]
pub struct InputFile {
    pub name: String,
    pub size: u64,
    source: BrowserFile,
}

pub fn pick_file(
    _: &mut gpui::App,
) -> impl Future<Output = Result<Option<InputFile>, String>> + use<> {
    let choice = JsFuture::from(select_file());
    async move {
        let selected = choice.await.map_err(message)?;
        if selected.is_null() {
            return Ok(None);
        }
        let source = selected.unchecked_into::<BrowserFile>();
        Ok(Some(InputFile {
            name: source.name(),
            size: source.size() as u64,
            source,
        }))
    }
}

impl InputFile {
    pub fn chunks(&self) -> Receiver<Result<Vec<u8>, String>> {
        let (tx, rx) = async_channel::bounded(1);
        let source = self.source.clone();
        let size = self.size;
        spawn_local(async move {
            for start in (0..size).step_by(CHUNK_SIZE) {
                if tx.is_closed() {
                    break;
                }
                let end = (start + CHUNK_SIZE as u64).min(size);
                let data = file_chunk(&source, start as f64, end as f64)
                    .await
                    .map(|array| array.to_vec())
                    .map_err(message);
                let failed = data.is_err();
                if tx.send(data).await.is_err() || failed {
                    break;
                }
            }
        });
        rx
    }
}
pub fn save_file(
    name: String,
    data: Vec<u8>,
    binary: bool,
    _: &gpui::App,
) -> impl Future<Output = Result<bool, String>> + use<> {
    download(&name, &data, binary);
    std::future::ready(Ok(true))
}
