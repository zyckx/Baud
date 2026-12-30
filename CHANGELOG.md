## 0.3.3

Baud 桌面端新增应用内更新。**使用 v0.3.2 或更早版本的用户，请先手动安装 v0.3.3，或解压新版便携包。** 从这个版本起，后续升级可在「偏好设置」中完成。

- **检查与下载** 支持手动检查、自动检查和后台下载。可查看进度、取消下载或跳过指定版本。临时网络故障最多自动重试 3 次。
- **签名与校验** 使用内置公钥验证 Ed25519 更新清单签名，再核对安装包或便携包的大小与 SHA-256。校验失败时停止更新。
- **重启与回滚** 下载完成后由你决定何时重启。串口连接、发送或固件操作期间会暂缓重启。安装或新版启动失败时，更新助手会尝试恢复旧版。
- **更新日志** 升级成功后首次启动显示本次变化。在「偏好设置 → 更新日志」中可离线查阅所有随包版本记录。

| 平台 | 安装版 | 便携版 |
| --- | --- | --- |
| Windows x64 | [EXE](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-windows-x64-setup.exe) | [ZIP](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-windows-x64-portable.zip) |
| Linux x64 | [DEB](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-linux-x64-setup.deb) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-linux-x64-portable.tar.gz) |
| macOS Apple Silicon | [PKG](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-macos-arm64-setup.pkg) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-macos-arm64-portable.tar.gz) |
| macOS Intel | [PKG](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-macos-x64-setup.pkg) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-macos-x64-portable.tar.gz) |

便携版升级请保留原目录中的 `Baud.portable` 和 `data/`。Linux 和 macOS 安装版升级时需要系统授权。macOS 应用使用本地签名，安装包未做 Apple 公证。

[在线使用](https://zyckx.github.io/Baud/) · [Web 自托管包](https://github.com/zyckx/Baud/releases/download/v0.3.3/Baud-0.3.3-web.zip) · [SHA-256](https://github.com/zyckx/Baud/releases/download/v0.3.3/SHA256SUMS.txt) · [更新清单](https://github.com/zyckx/Baud/releases/download/v0.3.3/update.json) · [清单签名](https://github.com/zyckx/Baud/releases/download/v0.3.3/update.sig) · [完整变更](https://github.com/zyckx/Baud/compare/v0.3.2...v0.3.3)

## 0.3.2

桌面端现在可以读取、备份、校验和烧录 ESP32 与 STM32 固件。**点击「确认烧录」会实际改写设备的 Flash。** 首次操作建议先做完整备份。

- **ESP32** 支持 S3、C6 和 P4。内置 espflash，可识别芯片和 Flash 容量，按指定地址写入一个或多个 BIN。按需擦除时保留首尾扇区中写入范围外的数据。
- **STM32** 支持 F103C8T6、F411CEU6 和 F407VGT6，可通过串口 ISP 或 ST-LINK / SWD 操作 BIN 和分段 Intel HEX。需先安装 [STM32CubeProgrammer](https://www.st.com/en/development-tools/stm32cubeprog.html)。
- **读取与备份** 支持按地址读取或导出整片主 Flash。校验通过后保存 BIN，并在日志中记录 SHA-256。中途停止不会留下不完整的目标文件。
- **独立校验** 按勾选的固件地址逐字节比对，发现差异时显示首个不一致的地址。校验不会擦写 Flash。
- 项目许可证改为 [Apache-2.0](https://github.com/zyckx/Baud/blob/v0.3.2/LICENSE)。第三方组件保留各自的许可证。

ESP32-S3 已完成 16 MB 实板备份、写回和整片回读比对。STM32 已通过命令行接口模拟测试，尚未验证实板。

| 平台 | 安装版 | 便携版 |
| --- | --- | --- |
| Windows x64 | [EXE](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-windows-x64-setup.exe) | [ZIP](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-windows-x64-portable.zip) |
| Linux x64 | [DEB](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-linux-x64-setup.deb) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-linux-x64-portable.tar.gz) |
| macOS Apple Silicon | [PKG](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-macos-arm64-setup.pkg) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-macos-arm64-portable.tar.gz) |
| macOS Intel | [PKG](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-macos-x64-setup.pkg) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-macos-x64-portable.tar.gz) |

便携版解压后请保留 `Baud.portable` 和同目录的配置文件。macOS 应用使用本地签名，安装包未做 Apple 公证。固件读写仅限桌面端。

[在线使用](https://zyckx.github.io/Baud/) · [Web 自托管包](https://github.com/zyckx/Baud/releases/download/v0.3.2/Baud-0.3.2-web.zip) · [SHA-256 校验文件](https://github.com/zyckx/Baud/releases/download/v0.3.2/SHA256SUMS.txt) · [使用说明](https://github.com/zyckx/Baud/blob/v0.3.2/README.md) · [完整变更](https://github.com/zyckx/Baud/compare/v0.3.1...v0.3.2)

## 0.3.1

桌面端增加手动检查更新和自动检查开关。自动检查默认关闭，开启后每 24 小时检查一次。有新版本时，点击「下载更新」可获取与当前系统和安装方式匹配的文件。

- 启动时不再填入模拟串口、日志、波形、指令、发送草稿或固件。保留用户已保存的指令和按需开启的本地回环。
- 安装版使用用户目录保存设置。便携版解压后保留程序旁的 `Baud.portable`，配置随 `data/` 目录一起移动。
- 仓库改名为 [zyckx/Baud](https://github.com/zyckx/Baud)，[在线版](https://zyckx.github.io/Baud/)已同步换址。

| 平台 | 安装版 | 便携版 |
| --- | --- | --- |
| Windows x64 | [EXE](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-windows-x64-setup.exe) | [ZIP](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-windows-x64-portable.zip) |
| Linux x64 | [DEB](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-linux-x64-setup.deb) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-linux-x64-portable.tar.gz) |
| macOS Apple Silicon | [PKG](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-macos-arm64-setup.pkg) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-macos-arm64-portable.tar.gz) |
| macOS Intel | [PKG](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-macos-x64-setup.pkg) | [TAR.GZ](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-macos-x64-portable.tar.gz) |

[Web 自托管包](https://github.com/zyckx/Baud/releases/download/v0.3.1/Baud-0.3.1-web.zip) · [SHA-256 校验文件](https://github.com/zyckx/Baud/releases/download/v0.3.1/SHA256SUMS.txt)

macOS 应用使用本地签名，安装包未做 Apple 公证。固件预演不会写入实体设备。

## 0.3.0

Serial GPUI 更名为 **Baud**。保留原仓库和桌面配置目录 `~/.serial-gpui/`，已有指令库可以继续使用。

- 桌面端整合标题栏、端口选择和窗口控制。终端、波形、烧录三页可分别固定和排列常用按钮，偏好设置支持关闭动效。
- 日志支持 ANSI 16 色、256 色和真彩色。直接拖选正文可跨行复制，从时间列或方向列拖动可复制整行。筛选、搜索和暂停期间的选区与显示内容一致。
- 实时波形可独立暂停，支持多通道、曲线与阶梯、15 / 30 / 60 秒窗口及 CSV 导出。
- 发送区支持文本与 HEX 转换、帧预览、文件发送、定时和顺序发送。Web Serial 在写入期间继续接收数据，断开时取消挂起的读写。
- ESP32 和 STM32 **模拟烧录**支持 BIN 地址检查，STM32 还支持分段 Intel HEX。模拟操作不会擦写实体设备。

桌面端默认连接模拟设备。发送 `AT+ANSI?` 查看彩色日志，按 `Ctrl + O` 手动打开真实串口。macOS 用户可用 `⌘ + O`。

**下载**

| 平台 | 文件 |
| --- | --- |
| Windows x64 | `Baud-0.3.0-windows-x64.zip` |
| Linux x64 | `Baud-0.3.0-linux-x64.tar.gz` |
| macOS Apple Silicon | `Baud-0.3.0-macos-arm64.tar.gz` |
| macOS Intel | `Baud-0.3.0-macos-x64.tar.gz` |
| Web 自托管 | `Baud-0.3.0-web.zip` |

macOS 应用使用本地签名，未做 Apple 公证。可用同一版本的 `SHA256SUMS.txt` 核对所下载的文件。

[打开在线版](https://zyckx.github.io/Baud/) · [使用与构建说明](https://github.com/zyckx/Baud/blob/v0.3.0/README.md) · [查看完整变更](https://github.com/zyckx/Baud/compare/v0.2.0...v0.3.0)

## 0.2.0

- 迁移至 GPUI Kit，拆分串口传输、协议核心和界面。
- 增加 GBK、CRC16/MODBUS、XOR8、SUM8、日志筛选、波形、顺序发送和文件分块发送。
- 增加桌面伪终端和浏览器串口回归测试。

[查看 v0.2.0](https://github.com/zyckx/Baud/releases/tag/v0.2.0)

## 0.1.0

- 提供 Windows、Linux、macOS 和浏览器版本，支持串口配置、文本与 HEX 收发、定时发送、本地回环和日志导出。

[查看 v0.1.0](https://github.com/zyckx/Baud/releases/tag/v0.1.0)
