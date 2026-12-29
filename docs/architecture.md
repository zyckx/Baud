# Serial GPUI 的代码结构

```mermaid
flowchart LR
    App["serial-gpui"] --> Kit["GPUI Kit"]
    App --> IO["serial-io"]
    App --> Core["serial-core"]
    IO --> Core
    IO --> Port["serialport / Web Serial"]
```

| 要改的行为 | 入口 | 验证 |
| --- | --- | --- |
| 编码、校验、结束符、旧指令兼容 | [frame.rs](../crates/serial-core/src/frame.rs) | `cargo test -p serial-core --test frames` |
| 定时与多条发送顺序 | [plan.rs](../crates/serial-core/src/plan.rs) | `cargo test -p serial-core plan` |
| 接收分段、日志筛选、冻结画面与数值解析 | [serial-core](../crates/serial-core/src) | `cargo test -p serial-core` |
| 设备枚举、打开、读写、控制线与回环 | [serial-io](../crates/serial-io/src) | `cargo test -p serial-io` 和 `node --test tests/serial.test.mjs` |
| 会话生命周期与事件分发 | [session.rs](../src/session.rs) | [浏览器场景](../tests/web) 和 [Linux 伪终端](../tests/linux_window.py) |
| 窗口、导航、快捷键与面板之间的操作 | [workspace](../src/workspace) | `node tests/browser.mjs` |
| 连接表单、监视器、指令库、发送区 | [connection](../src/connection)、[monitor](../src/monitor)、[commands](../src/commands)、[composer](../src/composer) | 各目录内的视图和事件 |
| 主题、图标、共用输入与帧预览 | [ui](../src/ui) | 浅色、深色、宽屏和窄屏 |
| 用户存储、文件选择、导入导出、时钟 | [platform](../src/platform) 和 [网页平台适配](../web/platform.mjs) | `cargo test -p serial-gpui` 和浏览器文件传输场景 |

**一次收发经过哪些模块**

1. `ConnectionPanel` 从表单读取参数，交给 `Session` 打开设备。网页在点击事件中调用设备选择器，选中的设备由 Rust 端口对象持有。
2. `Composer` 把草稿或选中的指令交给 `SendPlan`。整个序列通过编码校验后才开始写入。发送框、指令弹窗和发送任务使用同一个 `Command::bytes`。
3. `serial-io` 用有界通道连接 UI 与串口工作线程或浏览器异步任务。定时、顺序与文件发送均等待当前写入完成才推进。写入完成代表系统或浏览器已接受数据，设备端的协议应答通过 RX 返回。
4. `Session` 将收发数据合并为 `Feed::Data` 事件。只有 `MonitorView` 订阅数据流。信号变化通过 `PinsChanged` 通知连接面板。界面按批更新虚拟列表，避免逐字节重绘。
5. 暂停时保留当前视图的快照。新字节继续进入有上限的实时日志。文本导出使用可见行，原始导出从当前快照中逐行取出 RX 字节。

**状态归属**

窗口保留四个面板的 `Entity` 和连接会话。指令库通过 `LibraryEvent` 请求填入、单发或建立序列。发送区通过 `ComposerEvent` 返回已写入的指令。窗口只负责把事件交给对应面板。帧编辑器同时服务主发送区与指令编辑弹窗。指令名称、排序、保存和移除由指令库处理。

`serial-core` 不依赖窗口或设备驱动。可以单独在无桌面环境的机器上运行。两个底层包都不引入 GPUI。只有应用层初始化 GPUI Kit、主题和平台资源。

**架构参考**

- [GPUI Kit 编码指南](https://github.com/longbridge/gpui-kit/blob/66a90c06cde7e21e109f92ed2ffacf0f82731592/skills/gpui-kit/references/coding-guides.md) 和 [Tig 示例](https://github.com/longbridge/gpui-kit/tree/66a90c06cde7e21e109f92ed2ffacf0f82731592/examples/tig/src) 提供了按功能组织、窗口装配和实体生命周期的参考。
- [Argus 前端架构](https://github.com/Ray-lea/Argus/blob/22f712df943863f713d7d3f1b785fb0bb9b3ea96/docs/architecture/frontend.md) 将筛选、历史和数据显示逻辑单独测试。本项目采用同样的边界，把可见行索引和曲线解析放入纯 Rust 包。
- [Netcatty 终端](https://github.com/binaricat/Netcatty/blob/d90f8407b86c38e1e93f4451573c9e44d74314be/crates/netcatty-terminal/src/lib.rs) 和 [共享 UI](https://github.com/binaricat/Netcatty/blob/d90f8407b86c38e1e93f4451573c9e44d74314be/crates/netcatty-ui/src/lib.rs) 展示了终端传输、工作区和复用控件的职责划分。
