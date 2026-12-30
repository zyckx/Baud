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
