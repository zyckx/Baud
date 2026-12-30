use super::{Direction, Event, Parity, Pin, Receiver, Request, Sender, Settings};
use futures::{
    FutureExt,
    future::{AbortHandle, Abortable},
    select_biased,
};
use js_sys::{Promise, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

#[wasm_bindgen(module = "/web/serial.mjs")]
extern "C" {
    fn choose() -> Promise;
    #[derive(Clone)]
    type Device;
    #[wasm_bindgen(method, getter)]
    fn name(this: &Device) -> String;
    type SerialLink;
    #[wasm_bindgen(method,catch,js_name=setPin)]
    async fn set_pin(this: &SerialLink, dtr: bool, level: bool) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn pins(this: &SerialLink) -> Result<js_sys::Array, JsValue>;
    #[wasm_bindgen(catch, js_name = openPort)]
    async fn open_port(
        device: &Device,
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

#[derive(Clone)]
pub struct Port {
    pub name: String,
    device: Device,
}

pub fn request_port() -> impl Future<Output = Result<Option<Port>, String>> {
    let choice = JsFuture::from(choose());
    async move {
        let chosen = choice.await.map_err(message)?;
        if chosen.is_undefined() {
            return Ok(None);
        }
        let device = chosen.unchecked_into::<Device>();
        Ok(Some(Port {
            name: device.name(),
            device,
        }))
    }
}

pub(super) fn start(
    selected: Port,
    config: Settings,
    commands: Receiver<Request>,
    events: Sender<Event>,
) -> AbortHandle {
    let (stop, cancellation) = AbortHandle::new_pair();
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
        let result = match open_port(
            &selected.device,
            config.baud,
            config.bits,
            config.stop,
            parity,
            flow,
        )
        .await
        {
            Ok(port) => {
                let result = Abortable::new(pump(&port, commands, &events), cancellation)
                    .await
                    .unwrap_or(Ok(()));
                let closed = port.close().await.map_err(message);
                result.and(closed)
            }
            Err(e) => Err(format!("打开失败 · {}", message(e))),
        };
        let _ = events.send(Event::Closed(result)).await;
    });
    stop
}

async fn pump(
    port: &SerialLink,
    commands: Receiver<Request>,
    events: &Sender<Event>,
) -> Result<(), String> {
    let send = async |event| {
        events
            .send(event)
            .await
            .map_err(|_| "窗口已关闭".to_string())
    };
    send(Event::Open).await?;
    // Keep a single outstanding read alive even while the device is applying backpressure.
    let receive = async {
        loop {
            let data = port.read().await.map_err(message)?;
            if data.is_null() {
                return Err("串口已断开".into());
            }
            send(Event::Data(
                Direction::Rx,
                data.unchecked_into::<Uint8Array>().to_vec(),
            ))
            .await?;
        }
    };
    let transmit = async {
        while let Ok(request) = commands.recv().await {
            if commands.is_closed() {
                break;
            }
            match request {
                Request::Write(bytes, ack) => {
                    if ack.is_closed() {
                        continue;
                    }
                    port.write(Uint8Array::from(bytes.as_slice()))
                        .await
                        .map_err(message)?;
                    send(Event::Data(Direction::Tx, bytes)).await?;
                    let _ = ack.try_send(());
                }
                Request::Signal(pin, level) => {
                    let result = port.set_pin(pin == Pin::Dtr, level).await.map_err(message);
                    send(Event::Signal(pin, level, result)).await?;
                }
                Request::ReadPins => {
                    let status = port
                        .pins()
                        .await
                        .ok()
                        .map(|pins| std::array::from_fn(|i| pins.get(i as u32).is_truthy()));
                    send(Event::Pins(status)).await?;
                }
            }
        }
        Ok(())
    };
    select_biased! {
        result = transmit.fuse() => result,
        result = receive.fuse() => result,
    }
}
