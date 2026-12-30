<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/baud-dark.svg">
  <img src="assets/baud.svg" width="136" alt="Baud">
</picture>

[在线使用](https://zyckx.github.io/serial-gpui/) · [下载发行包](https://github.com/zyckx/serial-gpui/releases/latest) · [更新记录](CHANGELOG.md) · [参与贡献](CONTRIBUTING.md) · [构建记录](https://github.com/zyckx/serial-gpui/actions/workflows/build.yml)

Baud 是一款用 Rust 编写的串口调试工具。它能收发文本、十六进制数据和文件，按方向检索日志，并把设备输出的数值画成波形。串口数据在本机处理。

![Windows 桌面端的终端、实时波形、快捷指令和发送帧预览](assets/desktop-terminal.png)

**选择运行方式**

| 环境 | 如何启动 | 如何连接 |
| --- | --- | --- |
| Windows x64 | 解压 `Baud-<version>-windows-x64.zip`，运行 `baud.exe` | 点击标题栏端口列表，选设备并点「连接」 |
| Linux x64 | 解压 `Baud-<version>-linux-x64.tar.gz`，在解压目录运行 `./baud` | 在列表中选择端口，也可按 `Ctrl + O` 输入设备路径 |
| macOS Apple Silicon | 解压 `Baud-<version>-macos-arm64.tar.gz`，打开 `Baud.app` | 从列表选择端口，或按 `⌘ + O` 输入设备路径 |
| macOS Intel | 解压 `Baud-<version>-macos-x64.tar.gz`，打开 `Baud.app` | 从列表选择端口，或按 `⌘ + O` 输入设备路径 |
| 浏览器 | 在支持 Web Serial 的桌面 Chrome 或 Edge 中打开[在线版](https://zyckx.github.io/serial-gpui/) | 点击「打开串口」，在浏览器的授权窗口选择设备 |

包名中的 `<version>` 对应所选发行版。自托管可解压 `Baud-<version>-web.zip`，将网页文件及子目录原样部署到 HTTPS 站点，确保 `.wasm` 使用 `application/wasm`。网页绘制需要 WebGPU 或 WebGL 2。

桌面端使用 [serialport](https://github.com/serialport/serialport-rs)，网页使用 [Web Serial](https://developer.chrome.com/docs/capabilities/serial)。两端共用 [GPUI Kit 1.2.0](https://gpui-kit.com/) 和 [GPUI 0.3.0](https://github.com/zed-industries/gpui/tree/v0.3.0)。[单文件交互原型](docs/serial-workbench.html) 可下载后离线打开，使用模拟设备演示界面。

**没有硬件也能试用**

1. 桌面端启动后默认连接模拟设备。发送 `AT+SENSOR?` 查看温度、湿度和电压，发送 `AT+ANSI?` 查看彩色日志。
2. 想核对发送字节时，断开模拟设备，在端口列表选择「本地回环测试」。网页版直接点击「回环测试」。
3. 发送区选择 HEX，输入 `01 03 00 00 00 0A`，选择 `CRC16/MODBUS` 和「无结束符」。预览应为 `01 03 00 00 00 0A C5 CD`，共 8 B。
4. 点击「发送」，将日志格式也切到 HEX，核对 TX 和 RX 两行。连接实际设备前先退出回环，再按设备要求设置串口参数。

**日常调试**

| 操作 | 用法 |
| --- | --- |
| 配置串口 | 默认 115200、8N1、无流控。可设自定义波特率、7/8 数据位、1/2 停止位、奇偶校验和 RTS/CTS 流控。设备连接后可查看 CTS、DSR、DCD、RI，切换 DTR、RTS。硬件流控开启时由驱动管理 RTS。 |
| 组帧 | 发送和日志可分别选择 UTF-8、GBK 或 HEX。HEX 支持 `AA55`、`AA 55` 和 `0xAA, 0x55`。先计算正文的 CRC16/MODBUS、XOR8 或 SUM8，再按需追加 CR、LF 或 CRLF。 |
| 复用指令 | 点击指令填回草稿，点击三角按钮立即发送。用书签保存草稿，可按名称或内容搜索。历史记录保留本次运行最近的 50 条不同指令。 |
| 定时或顺序发送 | 设置间隔和次数，0 次表示持续发送。顺序发送按指令库顺序执行，次数表示轮数。筛选后全选只影响匹配项。每次写入完成后再推进任务。 |
| 发送文件 | 选择文件，核对文件名和长度后发送。每块 4 KiB，末块按实际长度发送，不追加校验或结束符。停止时等待已提交的分块完成。 |
| 筛选与导出 | 按收发方向和关键词筛选。TXT 导出当前可见行，BIN 导出所保留的 RX 原始字节，忽略筛选。暂停期间两者使用冻结快照，后台继续接收。 |

桌面端在日志正文中按住左键拖选，松开后按 `Ctrl + C` 或点击「复制选中文字」。支持半行、跨行、反向拖选和边缘自动滚动。需要时间戳和 RX / TX 时，从时间或方向列起拖。单击选行，按住 Shift 连选，按住 Ctrl 点选不相邻的行。

UTF-8 和 GBK 日志识别 ANSI SGR 的 16 色、256 色、真彩色、背景、粗体和下划线。文本搜索、复制和 TXT 导出会去掉颜色控制码。HEX 视图和 BIN 导出保留原始字节。

每份日志在内存中保留最近 10,000 行。文本按换行和长行边界分段，行数与协议帧数可能不同。模拟设备与实际串口分别保留日志。桌面端将偏好和指令库存放在 `~/.serial-gpui/`，网页使用站点本地存储。可读取 v0.1.0 保存的指令。

**波形和操作栏**

让设备按行输出 `24.6`、`24.6,56.2` 或 `Temp:24.6, RH:56.2`。在桌面端点击「波形」，选择曲线或阶梯，切换 15、30 或 60 秒窗口。悬停查看读数，点击通道切换显示。波形与日志可独立暂停，CSV 导出当前窗口中启用的通道。

![桌面端多通道波形](assets/desktop-wave.png)

右键点击桌面标题栏或点击右上角的下拉箭头，可固定常用操作并拖动手柄排序。终端、波形和烧录分别保存布局。齿轮菜单可调整主题、动效、字号、时间戳和字节数。网页端可在[监视器](assets/preview.png)与[波形](assets/plot.png)之间切换，也可查看[搜索选区](assets/search.png)、[窄屏布局](assets/compact.png)和[折叠发送区的波形](assets/compact-plot.png)。

**模拟烧录**

桌面端「烧录」页支持 ESP32、STM32 两个系列。选择芯片后添加 BIN 并填写地址，或导入 STM32 的 Intel HEX 自动读取地址与分段。程序检查 HEX 记录校验和、地址范围及固件重叠。STM32 可切换串口 ISP 与 ST-LINK / SWD。**擦除、写入、校验和复位均为模拟操作，不会改写开发板。**

![STM32 固件分布与烧录参数](assets/desktop-stm32.png)

**键盘操作**

| 快捷键 | 动作 |
| --- | --- |
| Ctrl + O / Ctrl + Shift + D | 桌面端手动打开串口 / 断开连接 |
| Ctrl + Enter | 发送或停止。编辑指令时保存，发送区已收起且任务空闲时展开 |
| Enter | 发送框内换行。指令搜索框内填入首条匹配项，批量模式下切换勾选 |
| Ctrl + Shift + M | 收起或展开发送区 |
| Ctrl + F | 聚焦日志搜索。Enter 查找下一条，Shift + Enter 查找上一条 |
| ← / → | 桌面方向筛选器获得焦点后，切换全部、接收和发送 |
| ↑ / ↓ | 日志获得焦点后移动选中行，按住 Shift 扩展选区 |
| Ctrl + A / Ctrl + C | 在日志中全选可见行 / 复制当前选区 |
| Ctrl + Shift + C | 复制全部可见日志，保留方向、时间戳和筛选设置 |
| Esc | 关闭当前对话框、侧栏或筛选，或取消选区 |

macOS 可用 ⌘ 代替 Ctrl。

**从源码运行**

安装 [Rustup](https://rustup.rs/)，工具链由 [rust-toolchain.toml](rust-toolchain.toml) 固定。Windows 需要 MSVC 和 Windows SDK，macOS 需要 Xcode 命令行工具。Ubuntu 24.04 的构建依赖可用以下命令安装。

```sh
sudo apt install build-essential pkg-config libudev-dev libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
```

在仓库根目录运行桌面端或构建发行程序。

```sh
cargo run --locked -p baud
cargo build --locked --release -p baud
```

网页构建还需要 Node.js 24 和与 [Cargo.lock](Cargo.lock) 匹配的 [wasm-bindgen CLI](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.131)。以下命令在本机启动静态站点。

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
node web/build.mjs
python3 -m http.server 8080 --directory dist/web --bind 127.0.0.1
```

打开 [本机网页](http://127.0.0.1:8080/)。Windows 可将 `python3` 换成 `py`。开发时使用 `node web/build.mjs --debug`。测试命令见[交互回归](docs/interaction-review.md)，模块入口见[代码结构](docs/architecture.md)，提交流程见[贡献指南](CONTRIBUTING.md)，打包步骤见[发布指南](docs/releasing.md)。

**许可**

源码采用 [MIT 许可证](LICENSE)，版权归 zyckx。界面使用 [Lucide 图标](assets/LICENSE-LUCIDE.txt)。[IBM Plex 与 Serial UI 字体](assets/fonts/README.md)按各自的 SIL Open Font License 1.1 分发。[第三方依赖许可](THIRD_PARTY_LICENSES.txt)由 cargo-about 0.9.3 根据锁定版本生成。
