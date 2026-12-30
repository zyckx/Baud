[返回 Baud](../README.md) · [交互回归](interaction-review.md) · [贡献指南](../CONTRIBUTING.md)

**模块边界**

```mermaid
flowchart LR
    Desktop["桌面工作区"] --> Kit["GPUI Kit"]
    Web["网页工作区"] --> Kit
    Desktop --> Session["Session"]
    Web --> Session
    Session --> IO["serial-io"]
    IO --> Core["serial-core"]
    IO --> Native["serialport"]
    IO --> Browser["Web Serial"]
    IO --> Local["本地回环"]
    Session --> Monitor["MonitorView"]
    Monitor --> Core
    Desktop --> Flash["FlashView · 固件烧录"]
```

`serial-core` 负责字节与记录处理，可以在无图形环境下单独测试。`serial-io` 负责设备读写和异步事件。两个底层包都不依赖 GPUI。应用入口在 [src/main.rs](../src/main.rs)，通过 `target_family = "wasm"` 区分网页和原生窗口。

| 改动范围 | 实现入口 | 回归入口 |
| --- | --- | --- |
| 编码、校验、结束符、旧指令兼容 | [帧编码](../crates/serial-core/src/frame.rs)、[发送计划](../crates/serial-core/src/plan.rs) | [帧测试](../crates/serial-core/tests/frames.rs) |
| 分包、ANSI、筛选、冻结和选区 | [原始记录](../crates/serial-core/src/trace.rs)、[ANSI 状态](../crates/serial-core/src/ansi.rs)、[日志索引](../crates/serial-core/src/monitor.rs)、[选区](../crates/serial-core/src/monitor/selection.rs) | [ANSI 测试](../crates/serial-core/tests/ansi.rs)、`cargo test -p serial-core` |
| 设备枚举、收发、控制线、回环 | [传输层](../crates/serial-io/src)、[会话](../src/session.rs) | [Web Serial 测试](../tests/serial.test.mjs)、[Linux 伪终端](../tests/linux_window.mjs) |
| 窗口、标题栏、面板和快捷键 | [工作区](../src/workspace/mod.rs)、[桌面布局](../src/workspace/desktop.rs)、[桌面操作栏](../src/workspace/bar.rs)、[按键绑定](../src/ui/shortcuts.rs) | [焦点与设备选择](../tests/web/session.mjs)、[桌面操作](interaction-review.md) |
| 快捷指令、搜索、历史、顺序发送 | [指令目录](../src/commands/catalog.rs)、[编辑器](../src/commands/editor.rs)、[写入任务](../src/composer/transfer.rs) | [指令场景](../tests/web/commands.mjs)、[发送场景](../tests/web/sender.mjs) |
| 日志渲染、着色和鼠标拖选 | [监视器](../src/monitor/mod.rs)、[颜色映射](../src/monitor/ansi.rs)、[桌面拖选](../src/monitor/desktop/drag.rs)、[网页日志](../src/monitor/view.rs) | `cargo test -p baud monitor`、[浏览器日志场景](../tests/web/monitor.mjs) |
| 数值、曲线和 CSV | [数值解析](../crates/serial-core/src/series.rs)、[桌面采样](../src/monitor/desktop/samples.rs)、[桌面绘图](../src/monitor/desktop/graph.rs)、[网页绘图](../src/monitor/plot.rs) | `cargo test -p baud monitor::desktop` |
| 主题、动效、控件和帧预览 | [主题](../src/ui/theme.rs)、[动效](../src/ui/motion.rs)、[网页布局](../src/ui/layout.rs)、[选项](../src/ui/choice.rs)、[帧编辑器](../src/ui/frame_editor.rs) | `cargo test -p baud ui::`、[浏览器场景](../tests/browser.mjs) |
| 偏好、文件选择和导出 | [配置存储](../src/preferences.rs)、[平台接口](../src/platform)、[网页适配](../web/platform.mjs) | `cargo test -p baud platform`、[文件传输](../tests/web/sender.mjs) |
| 固件读写与校验 | [固件与地址段](../src/flash/firmware.rs)、[任务与进度](../src/flash/program.rs)、[读取与校验](../src/flash/readback.rs)、[ESP32](../src/flash/esp.rs)、[STM32](../src/flash/stm.rs) | `cargo test -p baud flash` |

**一次串口收发**

1. [连接面板](../src/connection) 读取用户选择的设备和串口参数。`Session` 持有连接。网页在用户操作中调用设备选择器，取消后回到空闲状态。控制线按请求顺序更新，失败时回到最近确认的电平。
2. `CommandLibrary` 通过 `LibraryEvent` 通知窗口填入草稿、单发或建立序列。`Composer` 与指令编辑弹窗共用帧编辑器，预览和发送都调用 `Command::bytes`。发送计划在开始前检查整个序列的编码。
3. `serial-io` 通过有界通道与桌面工作线程或浏览器异步任务通信。网页可在等待写入时继续接收。定时、顺序和文件任务等当前写入确认后再提交下一次。若用户中途停止，当前分块完成后才更新最终计数。TX 表示写入完成，设备回包单独计入 RX。
4. `Session` 将收发内容合并成 `Feed::Data`，桌面状态栏统计流量，`MonitorView` 更新日志和波形。信号变化通过 `PinsChanged` 通知连接面板。
5. 日志保存原始字节。文本视图解码后解析 ANSI SGR 的颜色和字形，搜索与复制使用可见文本。HEX 和原始字节导出读取原始数据。暂停会冻结当前快照，新数据仍写入有容量上限的实时日志。

**界面状态**

- [桌面标题栏](../src/workspace/bar.rs) 切换终端、波形和烧录。各页的按钮顺序与固定状态写入偏好设置。工作区、指令编辑器和指令筛选框有各自的按键上下文。窄窗口用 GPUI Kit 的 `Sheet` 展开波形与指令。
- 指令列表的点击回调共享渲染时的只读快照。搜索结果保留原列表索引，批量发送按索引排序，筛选不改变已选项。编辑先在副本上进行，持久化成功后才替换内存数据。已写入的指令通过 `ComposerEvent` 回到指令库。
- 日志按绝对行号保存选区和搜索前的滚动位置。虚拟列表只替换本批次淘汰或变化的行。鼠标拖选用可见行的实际字形布局命中字符，再以记录 ID 和 UTF-8 字节偏移保存选区端点。
- 桌面右栏和波形页共用采样窗口。波形增量解析以 LF 结束的接收行，保留最近 60 秒内至多 10,000 条采样。波形和日志可以独立暂停。网页波形沿用日志的方向筛选。
- [桌面烧录页](../src/flash/mod.rs) 在导入时保存固件字节，按勾选项和地址生成写入计划。用户确认后，后台任务通过通道报告进度和结果。ESP32 使用 espflash 分块写入，按需擦除时保留首尾扇区内范围外的数据。STM32 将所有选中段合并成临时 HEX，交给 STM32CubeProgrammer 一次写入。
- 读取和备份按 256 KiB 分块，先写入目标目录的临时文件。ESP32 对比设备读取前后的 MD5 和文件 MD5，非对齐范围与 STM32 通过复读比对。校验成功后才保存文件并记录 SHA-256。独立校验直接比较勾选的地址段，跳过 HEX 中的空洞。

**桌面更新**

- [工作区](../src/workspace/updates.rs)负责检查周期、进度、取消和重启确认。下载期间串口仍可使用。交接前后都检查串口、发送和芯片任务，忙碌时保留下载结果。
- 偏好设置记录用户跳过的版本。自动检查只对这个版本停止提醒和下载，手动检查不受影响。网络重试按每次检查或下载计数，下载中断时仅从头重取未完成的包。
- [更新内容](../src/updater/notes.rs)在写入启动回执前读取并验证本次签名清单。手动安装时根据本地版本记录和内置更新日志展示摘要，首次使用、同版本启动及失败回滚不会触发弹窗。
- [下载模块](../src/updater/download.rs)只从固定的 GitHub Release 路径获取文件。[清单验证](../src/updater/manifest.rs)使用编译时公钥验证原始清单，按版本、平台、架构和发行方式选择文件，下载后核对大小与 SHA-256。
- [更新助手](../src/updater/mod.rs)以独立进程等待主程序退出。Windows 安装版调用 Inno Setup，Linux 和 macOS 通过[系统助手](../src/updater/system.rs)复核两份安装包并请求系统安装。新版由普通用户启动，首帧回执中的版本与清单一致后才确认成功。安装或启动失败时恢复旧版。
- [便携版](../src/updater/portable.rs)只解出清单允许的普通文件，在同一文件系统保留旧程序并替换，失败时按逆序还原。macOS 以整个应用包为单位更新。

**开源参考**

- [Tig 的动作绑定](https://github.com/longbridge/gpui-kit/blob/66a90c06cde7e21e109f92ed2ffacf0f82731592/examples/tig/src/app.rs) 和 [Sheet 的焦点管理](https://github.com/longbridge/gpui-kit/blob/66a90c06cde7e21e109f92ed2ffacf0f82731592/crates/base/src/sheet.rs) 用于检查模态区与输入框的键盘行为。
- [Zedis 表格投影](https://github.com/vicanso/zedis/blob/a7ad69d464cc67769de1d50fd1ec88107ebc94ea/src/components/kv_projection.rs) 与 [字节编辑器工具栏](https://github.com/vicanso/zedis/blob/a7ad69d464cc67769de1d50fd1ec88107ebc94ea/src/views/bytes_editor/bars.rs) 分离可测试的数据处理和控件装配。
- [Argus 的选区模型](https://github.com/Ray-lea/Argus/blob/2c792ae3513fa513900fd7c48dc7357c405f6bff/crates/argus-view-logic/src/selection.rs) 使用稳定标识和范围起点。[Netcatty 的终端工具栏](https://github.com/binaricat/Netcatty/blob/d6f96fb77b0dd8698c008c9ca4fe9c581ae2d2fd/crates/netcatty-terminal/src/chrome/toolbar_layout.rs) 独立组织工具栏的布局规则。
- [GPUI Kit 编码指南](https://github.com/longbridge/gpui-kit/blob/66a90c06cde7e21e109f92ed2ffacf0f82731592/skills/gpui-kit/references/coding-guides.md) 和 [Tig 示例](https://github.com/longbridge/gpui-kit/tree/66a90c06cde7e21e109f92ed2ffacf0f82731592/examples/tig/src) 提供了按功能组织、窗口装配和实体生命周期的参考。
- [Argus 前端架构](https://github.com/Ray-lea/Argus/blob/22f712df943863f713d7d3f1b785fb0bb9b3ea96/docs/architecture/frontend.md) 将筛选、历史和数据显示逻辑单独测试。本项目采用同样的边界，把可见行索引和曲线解析放入纯 Rust 包。
- [Netcatty 终端](https://github.com/binaricat/Netcatty/blob/d90f8407b86c38e1e93f4451573c9e44d74314be/crates/netcatty-terminal/src/lib.rs) 和 [共享 UI](https://github.com/binaricat/Netcatty/blob/d90f8407b86c38e1e93f4451573c9e44d74314be/crates/netcatty-ui/src/lib.rs) 展示了终端传输、工作区和复用控件的职责划分。
