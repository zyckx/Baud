<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/baud-dark.svg">
  <img src="assets/baud.svg" width="136" alt="Baud">
</picture>

[在线使用](https://zyckx.github.io/Baud/) · [下载发行包](https://github.com/zyckx/Baud/releases/latest) · [更新记录](CHANGELOG.md) · [参与贡献](CONTRIBUTING.md) · [构建记录](https://github.com/zyckx/Baud/actions/workflows/build.yml)

Baud 是一款用 Rust 编写的串口调试工具。它能收发文本、十六进制数据和文件，按方向检索日志，并把设备输出的数值画成波形。串口数据在本机处理。

![Windows 桌面端首次启动](assets/desktop-terminal.png)

**选择运行方式**

| 平台 | 安装版 | 便携版 |
| --- | --- | --- |
| Windows x64 | 运行 `windows-x64-setup.exe` | 解压 `windows-x64-portable.zip`，运行 `baud.exe` |
| Linux x64 | 用系统软件安装器打开 `linux-x64-setup.deb` | 解压 `linux-x64-portable.tar.gz`，运行 `./baud` |
| macOS Apple Silicon | 打开 `macos-arm64-setup.pkg` | 解压 `macos-arm64-portable.tar.gz`，打开 `Baud.app` |
| macOS Intel | 打开 `macos-x64-setup.pkg` | 解压 `macos-x64-portable.tar.gz`，打开 `Baud.app` |

下载页上的文件名均以 `Baud-版本号-` 开头。安装版使用用户目录保存配置，便携版请将 `Baud.portable` 和程序保存在同一可写目录，指令和设置会写入旁边的 `data/`。macOS 应用使用本地签名，未做 Apple 公证。

桌面端首次打开时不连接设备。选中真实端口并点击「连接」，也可用 `Ctrl + O` 输入设备路径。

**应用内更新**

在「偏好设置」中点击「检查更新」查看新版说明。点击「立即更新」后，Baud 在后台下载并验证对应平台和安装方式的更新包。下载可以取消。准备完成后，断开串口或退出回环，等设备任务结束，再点击「重启更新」。

「自动检查更新」默认关闭，开启后每 24 小时检查一次。「自动下载更新」单独开启，下载完成后仍由你决定何时重启。安装版会同时下载当前版本的签名安装包，用于失败时回滚。Linux 和 macOS 安装版由系统请求管理员授权。便携版在原目录更新，保留 `Baud.portable` 和 `data/`。

- 点击「跳过此版」可关闭该版本的自动提醒和自动下载。手动检查仍能找到它，后续版本照常提醒。
- 遇到临时网络故障，检查和下载各自最多自动重试 3 次，界面显示倒计时。签名或文件校验失败时停止更新。
- 升级成功后，首次启动会显示本次更新内容。点击「全部版本」或随时打开「偏好设置 → 更新日志」，即可离线查看当前版本及历次更新。「全部发布」可打开 GitHub 查看发布包。

v0.3.2 及更早版本需要先手动升级到包含更新助手和签名公钥的版本。从源码构建时请参考[更新签名配置](docs/releasing.md)。

浏览器可用 Chrome 或 Edge 打开[在线版](https://zyckx.github.io/Baud/)，点击「打开串口」选择设备。自托管可解压 `Baud-<version>-web.zip`，将网页文件及子目录原样部署到 HTTPS 站点，确保 `.wasm` 使用 `application/wasm`。网页绘制需要 WebGPU 或 WebGL 2。

桌面端使用 [serialport](https://github.com/serialport/serialport-rs)，网页使用 [Web Serial](https://developer.chrome.com/docs/capabilities/serial)。两端共用 [GPUI Kit 1.2.0](https://gpui-kit.com/) 和 [GPUI 0.3.0](https://github.com/zed-industries/gpui/tree/v0.3.0)。[单文件交互原型](docs/serial-workbench.html) 可下载后离线打开，使用模拟设备演示界面。

**没有硬件也能试用**

1. 在桌面端的端口列表中选择「本地回环测试」。网页版点击「回环测试」。
2. 在发送区输入 `T:25`，选择 CRLF 并发送，检查日志和波形。回环只回显自己发送的内容。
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

每份日志在内存中保留最近 10,000 行。文本按换行和长行边界分段，行数与协议帧数可能不同。安装版沿用 `~/.serial-gpui/`，网页使用站点本地存储。可读取 v0.1.0 保存的指令。

**波形和操作栏**

让设备按行输出 `24.6`、`24.6,56.2` 或 `Temp:24.6, RH:56.2`。在桌面端点击「波形」，选择曲线或阶梯，切换 15、30 或 60 秒窗口。悬停查看读数，点击通道切换显示。波形与日志可独立暂停，CSV 导出当前窗口中启用的通道。

![桌面端多通道波形](assets/desktop-wave.png)

右键点击桌面标题栏或点击右上角的下拉箭头，可固定常用操作并拖动手柄排序。终端、波形和烧录分别保存布局。齿轮菜单可调整主题、动效、字号、时间戳和字节数。网页端可在[监视器](assets/preview.png)与[波形](assets/plot.png)之间切换，也可查看[搜索选区](assets/search.png)、[窄屏布局](assets/compact.png)和[折叠发送区的波形](assets/compact-plot.png)。

**桌面端固件读写**

在终端断开目标串口，打开「烧录」，选择芯片和串口或探针。读取和备份可直接使用，无需先添加固件。

| 操作 | 用法 |
| --- | --- |
| 读取固件 | 输入起始地址和字节数，支持十进制和 `0x` 十六进制。选定范围保存为 BIN。 |
| 完整备份 | 从 Flash 起始地址读取整个芯片的主 Flash，校验通过后保存 BIN。日志显示文件 SHA-256。 |
| 校验固件 | 添加并勾选本地文件，按每个地址段逐字节比对设备内容。遇到差异时显示首个不同地址。此操作不擦写 Flash。 |
| 开始烧录 | 核对设备、地址和文件，点击「确认烧录」才会写入。默认按需擦除并校验，整片擦除会清空 Flash。 |

完整备份的 BIN 起始地址为 ESP32 的 `0x00000000` 或 STM32 的 `0x08000000`。其他 BIN 按构建产物填写地址，HEX 使用文件内的地址。导入后修改了源文件，需要重新添加。对比会在启动时更新配置的固件时，可先关闭「完成后复位」或「完成后运行」，校验结束再复位。

- **ESP32-S3、C6、P4** 内置 [espflash](https://github.com/esp-rs/espflash)。点击「识别」读取芯片型号和 Flash 容量，期间开发板会复位。可以写入合并 BIN，也可以按构建时的偏移分别添加引导程序、分区表和应用。
- **STM32F103C8T6、F411CEU6、F407VGT6** 需要安装 [STM32CubeProgrammer](https://www.st.com/en/development-tools/stm32cubeprog.html)。可将 `STM32_Programmer_CLI` 加入 PATH，或将环境变量 `STM32_PROGRAMMER_CLI` 设为可执行文件路径。串口 ISP 需要先让芯片进入系统引导模式，SWD 需要连接并选择 ST-LINK。支持 BIN 和分段 Intel HEX，HEX 自动读取地址。按需擦除以页或扇区为单位。

![STM32 分段固件导入与烧录参数](assets/desktop-stm32.png)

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
npx --yes http-server@14.1.1 dist/web -a 127.0.0.1 -p 8080 -c-1
```

打开 [本机网页](http://127.0.0.1:8080/)。开发时使用 `node web/build.mjs --debug`。测试命令见[交互回归](docs/interaction-review.md)，模块入口见[代码结构](docs/architecture.md)，提交流程见[贡献指南](CONTRIBUTING.md)，打包步骤见[发布指南](docs/releasing.md)。

**许可**

源码采用 [Apache License 2.0](LICENSE)，© 2026 zyckx。界面使用 [Lucide 图标](assets/LICENSE-LUCIDE.txt)。[IBM Plex 与 Serial UI 字体](assets/fonts/README.md)按各自的 SIL Open Font License 1.1 分发。[第三方依赖许可](THIRD_PARTY_LICENSES.txt)由 cargo-about 0.9.3 根据锁定版本生成。
