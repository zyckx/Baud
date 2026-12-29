use super::{Direction, Event, Parity, Receiver, Sender, Settings};
use futures::{FutureExt, pin_mut, select_biased};
use js_sys::{Promise, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

#[wasm_bindgen(module = "/web/serial.mjs")]
extern "C" {
    pub fn clock() -> String;
    pub fn supported() -> bool;
    pub fn download(name: &str, text: &str);
    #[wasm_bindgen(catch, js_name = loadCommands)]
    fn load() -> Result<Option<String>, JsValue>;
    #[wasm_bindgen(catch, js_name = saveCommands)]
    fn store(text: &str) -> Result<(), JsValue>;
    fn choose() -> Promise;

    type SerialLink;
    #[wasm_bindgen(catch, js_name = openPort)]
    async fn open_port(
        baud: u32,
        bits: u8,
        stop: u8,
        parity: &str,
        flow: &str,
    ) -> Result<SerialLink, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn read(this: &SerialLink) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn write(this: &SerialLink, bytes: Uint8Array) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn close(this: &SerialLink) -> Result<(), JsValue>;
}

fn message(error: JsValue) -> String {
    js_sys::Error::from(error).message().into()
}

pub fn load_commands() -> Result<Option<String>, String> {
    load().map_err(message)
}

pub fn save_commands(text: &str) -> Result<(), String> {
    store(text).map_err(message)
}

pub fn request_port() -> impl Future<Output = Result<Option<String>, String>> {
    // The chooser must start in the click's user activation, before yielding to GPUI.
    let choice = JsFuture::from(choose());
    async move { Ok(choice.await.map_err(message)?.as_string()) }
}

pub(super) fn start(
    _: String,
    config: Settings,
    commands: Receiver<Vec<u8>>,
    events: Sender<Event>,
) {
    spawn_local(async move {
        let parity = match config.parity {
            Parity::None => "none",
            Parity::Even => "even",
            Parity::Odd => "odd",
        };
        let flow = if config.hardware_flow {
            "hardware"
        } else {
            "none"
        };
        let result = match open_port(config.baud, config.bits, config.stop, parity, flow).await {
            Ok(port) => {
                let result = pump(&port, commands, &events).await;
                let closed = port.close().await.map_err(message);
                result.and(closed)
            }
            Err(e) => Err(format!("打开失败 · {}", message(e))),
        };
        let _ = events.send(Event::Closed(result)).await;
    });
}

async fn pump(
    port: &SerialLink,
    commands: Receiver<Vec<u8>>,
    events: &Sender<Event>,
) -> Result<(), String> {
    let send = async |event| {
        events
            .send(event)
            .await
            .map_err(|_| "窗口已关闭".to_string())
    };
    send(Event::Open).await?;
    loop {
        // Reuse the outstanding read across writes. A dropped JS promise still consumes bytes.
        let read = port.read().fuse();
        pin_mut!(read);
        loop {
            select_biased! {
                command = commands.recv().fuse() => {
                    let Ok(bytes) = command else { return Ok(()) };
                    port.write(Uint8Array::from(bytes.as_slice())).await.map_err(message)?;
                    send(Event::Data(Direction::Tx, bytes)).await?;
                }
                data = read => {
                    let data = data.map_err(message)?;
                    if data.is_null() { return Err("串口已断开".into()); }
                    send(Event::Data(Direction::Rx, data.unchecked_into::<Uint8Array>().to_vec())).await?;
                    break;
                }
            }
        }
    }
}
