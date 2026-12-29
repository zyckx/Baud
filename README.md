# Serial GPUI

[在线使用](https://zyckx.github.io/serial-gpui/) · [下载桌面版](https://github.com/zyckx/serial-gpui/releases/latest) · [构建记录](https://github.com/zyckx/serial-gpui/actions/workflows/build.yml)

用浏览器或桌面应用调试串口设备。Windows、macOS、Linux 和 WebAssembly 共用一套 Rust / [GPUI 0.3.0](https://github.com/zed-industries/gpui/tree/v0.3.0) 界面。网页通过 [Web Serial](https://developer.chrome.com/docs/capabilities/serial) 直接访问授权设备，桌面端使用 [serialport](https://github.com/serialport/serialport-rs)。收发数据在本机处理。

![Serial GPUI 通过模拟串口读取传感器数据](assets/preview.png)

**快速试用**

- 没有设备时，点击「回环测试」。本机会发送并回显一条问候。再点快捷指令 `AA 55 01 00 FE`，按 `Ctrl + Enter`，在监视器切到 HEX 即可核对 5 字节原文。
- 连接设备时，在桌面 Chrome 或 Edge 中打开在线版，或启动桌面应用。默认参数为 115200、8N1、无流控。按设备要求修改，点击「打开串口」。网页首次使用会弹出系统选择器。窄屏下从顶部的设置按钮进入。
- 波特率可直接输入。支持 7/8 数据位、1/2 停止位、无/奇/偶校验和 RTS/CTS。切换设备或配置前先断开连接。

**收发和记录**

| 操作 | 用法 |
| --- | --- |
| 发送 | 输入多行 UTF-8 文本或 HEX。HEX 支持 `AA55`、`AA 55`、`0xAA, 0x55`。可追加 CR、LF 或 CRLF。 |
| 快捷键 | Enter 换行，Ctrl + Enter 发送或停止定时任务。macOS 可用 ⌘ + Enter。 |
| 定时发送 | 勾选后输入毫秒数，点击「开始发送」。再次点击、编辑内容、改变发送格式或断开连接都会停止。 |
| 快捷指令 | 「+」保存当前内容、编码和结束符。点击列表项仅填入编辑框。网页使用当前站点的本地存储，桌面端写入 `~/.serial-gpui/commands.json`。 |
| 监视 | 文本与 HEX 独立切换，支持毫秒时间戳、跟随滚动、单行复制、RX/TX 字节统计和明暗主题。 |
| 导出 | 下载按钮按当前显示模式导出带时间和方向的日志。需要逐字节核对时使用 HEX。清空同时重置计数。 |

监视器在内存保留最近 10,000 行。换行符和长行分段决定显示行数，行数不代表协议帧数。总字节数独立累计。截图使用模拟串口产生的数据。

**本地开发**

安装 [Rustup](https://rustup.rs/)。工具链版本由 `rust-toolchain.toml` 指定。Windows 需要 MSVC 和 Windows SDK，macOS 需要 Xcode 命令行工具。Ubuntu 24.04 可先安装下列依赖。

```sh
sudo apt install build-essential pkg-config libudev-dev libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
```

```sh
cargo run --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
```

网页版还需要 Node.js 24 和与 `Cargo.lock` 匹配的 wasm-bindgen CLI。可使用[预编译工具](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.131)替代下面的 `cargo install`。

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
node --test tests/serial.test.mjs
node web/build.mjs
npx --yes http-server dist/web -a 127.0.0.1 -p 8080 -c-1
```

打开 [localhost:8080](http://127.0.0.1:8080/)。开发时可用 `node web/build.mjs --debug`。部署时把整个 `dist/web` 放在 HTTPS 站点，保留子目录结构和 WebAssembly 文件的 MIME 类型。浏览器需支持 WebGPU 或 WebGL 2，连接硬件还需支持 Web Serial。

用已安装的 Chrome 验证完整收发流程时，保持上述本地服务运行，再在项目目录运行以下命令。测试在独立的无头浏览器中模拟设备，覆盖选择取消、非法 HEX、定时发送、重连、11,000 行突发接收和日志下载。

```sh
npm install --no-save --package-lock=false --ignore-scripts playwright-core@1.66.1
node tests/browser.mjs
```

**许可**

项目源码采用 [MIT](LICENSE)。[IBM Plex 与 Serial UI 字体](assets/fonts/README.md)按各自的 SIL Open Font License 1.1 分发。[第三方依赖许可](THIRD_PARTY_LICENSES.txt)由 cargo-about 0.9.3 根据锁定版本生成。
