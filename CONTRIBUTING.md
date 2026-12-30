**参与 Baud 开发**

从 [README](README.md) 安装对应平台的工具链。协议和数据处理放在 `crates/serial-core`，设备与浏览器读写放在 `crates/serial-io`，GPUI 组件和工作区放在 `src`。可从[代码结构](docs/architecture.md)找到相关模块和测试入口。

**报告问题**

在 [Issues](https://github.com/zyckx/serial-gpui/issues) 中说明使用的版本、系统、处理器架构和复现步骤。串口问题请注明实际设备、模拟设备或回环模式，附上波特率、数据位、校验、停止位和最小收发样例。涉及二进制时用 HEX 描述字节，去掉密钥、序列号和私人数据。

**提交修改**

从最新的 `main` 创建分支。一个提交解决一个问题，把对应的测试放在同一提交中。提交主题使用 `类型(范围): 简要说明`，类型和范围用小写英文，说明可用中文或英文。

```text
feat(monitor): support ANSI colors in serial logs
fix(serial): cancel pending reads on disconnect
test(web): cover reconnect after device removal
docs(usage): explain how to copy a range of log text
```

功能、修复、重构、测试、文档和构建分别使用 `feat`、`fix`、`refactor`、`test`、`docs`、`build`。工作流采用 `ci`。提交说明可补充引入变更的原因、兼容性影响和迁移方法。

**本地验证**

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
node --test tests/serial.test.mjs
```

只改协议层时可先运行 `cargo test --locked -p serial-core`。触及网页、桌面交互或发布脚本时，参照[交互回归清单](docs/interaction-review.md)和[发布指南](docs/releasing.md)运行对应检查。

向 `main` 提交 Pull Request，写明改动目的、验证方式及结果。界面改动附上截图或录屏，并注明缩放比例。构建产物、串口日志、个人配置和本机工具目录留在仓库外。
