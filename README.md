# Serial GPUI

[在线使用](https://zyckx.github.io/serial-gpui/) · [桌面与自托管下载](https://github.com/zyckx/serial-gpui/releases/latest) · [代码结构](docs/architecture.md) · [构建记录](https://github.com/zyckx/serial-gpui/actions/workflows/build.yml)

在浏览器或桌面调试本机串口设备。Windows、macOS、Linux 和 WebAssembly 共用 [GPUI Kit 1.2.0](https://gpui-kit.com/) 与 [GPUI 0.3.0](https://github.com/zed-industries/gpui/tree/v0.3.0) 界面。网页使用 [Web Serial](https://developer.chrome.com/docs/capabilities/serial)，桌面端使用 [serialport](https://github.com/serialport/serialport-rs)。串口数据在本机处理。

![浅色主题中的 AT 指令、设备响应和帧预览](assets/preview.png)

**快速试用**

1. 没有硬件时，点击「回环测试」。程序会发送并回显一条本地问候。发送区选择 HEX，输入 `01 03 00 00 00 0A`，校验选择 `CRC16/MODBUS`，保留「无结束符」。
2. 预览应显示 `01 03 00 00 00 0A C5 CD`，共 8 B。点击「发送」，把监视器切到 HEX，核对 TX 和 RX 的字节。
3. 使用真实设备时退出回环。先按设备要求设置参数，再点「打开串口」。网页使用桌面 Chrome 或 Edge 选择设备，桌面应用也可以直接输入端口名或设备路径。窄屏从顶部「串口」进入设置。

**连接与收发**

| 操作 | 用法 |
| --- | --- |
| 串口 | 默认 115200、8N1、无流控。支持自定义波特率、7/8 数据位、1/2 停止位、奇偶校验、RTS/CTS。记录上一次成功打开时的配置。 |
| 信号 | 连接后可切换 DTR、RTS，查看 CTS、DSR、DCD、RI。启用硬件流控时由驱动管理 RTS。 |
| 发送 | UTF-8、GBK、HEX 独立于监视器格式。支持 `AA55`、`AA 55` 和 `0xAA, 0x55`。校验可选 CRC16/MODBUS、XOR8 或 SUM8。校验仅计算正文，随后按需追加 CR、LF 或 CRLF。 |
| 定时和顺序 | 勾选定时，填写间隔与次数。0 表示连续发送。在指令库点击列表图标，按列表顺序发送所选指令。循环次数此时表示轮数。每次等待上一条完成写入，慢设备可能延长实际间隔。 |
| 指令库 | 点击内容填入编辑器，点击三角按钮直接单发。可命名、调整顺序、编辑、删除。历史只保留本次运行最近的 50 条不同指令。 |
| 文件 | 选择后核对名称和大小，点击「发送文件」以 4 KiB 分块发送原始字节。文件不追加校验或结束符，可中止后续分块。 |
| 监视器 | 按方向和关键词筛选。暂停只冻结画面，后台继续接收。可单独清零计数或清空整个日志。 |
| 导出 | TXT 导出当前可见记录，跟随格式、筛选和时间戳设置。BIN 导出当前视图保留的全部 RX 原始字节，忽略筛选。暂停期间两种导出都使用冻结时的快照。 |

监视器在内存保留最近 10,000 行，总字节数独立累计。文本按换行和长行边界分段，含控制字节的二进制块保留内部换行。行数不代表协议帧数。网页通过站点本地存储保存指令库和偏好，桌面端使用 `~/.serial-gpui/`。支持读取 v0.1.0 保存的指令。

**实时波形**

按行发送 `24.6`、`24.6,56.2` 或 `Temp:24.6, RH:56.2`，在监视器点「波形」。点击通道查看最近样本，悬停读时间和数值。「全部」和 RX 绘制接收值，TX 绘制发送值。横轴表示当前窗口内的样本序号。波形与日志共用筛选和暂停状态。

![深色主题中的 GPUI Kit 实时曲线](assets/plot.png)

以上截图使用模拟串口。另见[窄屏界面](assets/compact.png)。

**键盘操作**

| 快捷键 | 动作 |
| --- | --- |
| Enter | 在发送框内换行 |
| Ctrl + Enter | 发送或停止。编辑指令时保存 |
| Ctrl + F | 聚焦日志筛选 |
| Ctrl + Shift + C | 复制当前日志 |
| Esc | 关闭当前对话框、侧栏或筛选 |

macOS 可使用 ⌘ 代替 Ctrl。

**本地开发**

安装 [Rustup](https://rustup.rs/)。工具链版本由 `rust-toolchain.toml` 指定。Windows 需要 MSVC 和 Windows SDK，macOS 需要 Xcode 命令行工具。Ubuntu 24.04 可先安装下列依赖。

```sh
sudo apt install build-essential pkg-config libudev-dev libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
```

```sh
cargo run --locked -p serial-gpui
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo build --locked --release -p serial-gpui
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

项目源码采用 [MIT](LICENSE)。界面使用 [Lucide 图标](assets/LICENSE-LUCIDE.txt)。[IBM Plex 与 Serial UI 字体](assets/fonts/README.md)按各自的 SIL Open Font License 1.1 分发。[第三方依赖许可](THIRD_PARTY_LICENSES.txt)由 cargo-about 0.9.3 根据锁定版本生成。
