[返回 Baud](../README.md) · [更新记录](../CHANGELOG.md) · [构建记录](https://github.com/zyckx/Baud/actions/workflows/build.yml) · [发布记录](https://github.com/zyckx/Baud/actions/workflows/release.yml)

**版本与变更说明**

发布使用 `v主版本.次版本.修订号` 形式的带注释标签。以下以 `0.3.1` 为例，发布其他版本时替换示例版本号。

1. 更新根目录 `Cargo.toml` 中的 `workspace.package.version`。运行 `cargo check --workspace` 并核对 `Cargo.lock` 中的三个工作区包版本。
2. 更新 `assets/Info.plist` 的 `CFBundleShortVersionString`，递增 `CFBundleVersion`。Windows 文件版本由 `build.rs` 读取 Cargo 版本生成。
3. 同步 `THIRD_PARTY_LICENSES.txt` 的工作区版本和依赖许可。在 `CHANGELOG.md` 开头添加 `## 0.3.1` 这样的版本行，正文会用于 GitHub Release。发布说明使用完整链接。
4. 用 Node.js 24 和项目指定的 Rust 工具链在本地执行检查。

```sh
node scripts/package.mjs version
node --test tests/package.test.mjs tests/serial.test.mjs tests/update.test.mjs
cargo fmt --all --check
cargo test --workspace --locked --release
```

**本地打包**

[打包脚本](../scripts/package.mjs) 从 `target/release` 读取桌面程序，也支持 `CARGO_TARGET_DIR`。先在对应系统运行 `cargo build --workspace --locked --release`，再执行该平台命令。网页端先按[构建说明](../README.md)安装 wasm-bindgen CLI 和 WebAssembly 目标。

| 平台 | 命令 | 工具与产物 |
| --- | --- | --- |
| Windows x64 | `node scripts/package.mjs windows-x64` | Inno Setup 6、7-Zip，生成 EXE 安装版与 ZIP 便携版 |
| Linux x64 | `node scripts/package.mjs linux-x64` | dpkg-deb、tar，生成 DEB 安装版与 TAR.GZ 便携版 |
| macOS Apple Silicon | `node scripts/package.mjs macos-arm64` | codesign、pkgbuild、tar，生成 PKG 安装版与 TAR.GZ 便携版 |
| macOS Intel | `node scripts/package.mjs macos-x64` | codesign、pkgbuild、tar，生成 PKG 安装版与 TAR.GZ 便携版 |
| Web | `node web/build.mjs` 后运行 `node scripts/package.mjs web` | `index.html` |

产物写到 `dist/release/`。每个包携带程序、依赖、图标和字体的许可文件。macOS 在打包时运行 `codesign` 做本地签名和校验，不包含 Developer ID 或公证。Web 包只包含当前加载器和它引用的模块。

**更新签名**

桌面客户端在编译时嵌入 Ed25519 公钥。首次签名发布前，在 GitHub Actions 配置同一对密钥的两个值。

| 名称 | 存放位置 | 格式 |
| --- | --- | --- |
| `BAUD_UPDATE_PUBLIC_KEY` | Repository variable | 原始 32 字节公钥的 64 位十六进制文本 |
| `BAUD_UPDATE_PRIVATE_KEY` | Repository secret | PKCS#8 DER 私钥的单行 Base64 文本 |

只有签名步骤使用私钥。构建工作流逐个平台检查便携包内的程序是否包含预期公钥。未设置公钥时可以编译和运行测试，但客户端无法接受更新，正式发布也会停止。变更公钥前需安排旧客户端的信任迁移。

[签名脚本](../scripts/update.mjs)核对九份文件的校验和，将版本、更新说明及八个桌面包的文件名、长度和 SHA-256 写入 `update.json`，对原始文件字节签名并生成 64 字节的 `update.sig`。保留所有可升级版本的标签、安装包、清单和签名，安装版需要从当前版本获取回滚包。首次支持在线更新的版本需要用户手动安装一次。

**发布到 GitHub**

[Build](../.github/workflows/build.yml) 在推送到 `main`、提交 Pull Request 或手动触发时执行。桌面矩阵为四个目标各构建安装版与便携版，Linux 使用伪终端测试实际收发。Web 作业运行 Web Serial、原型和浏览器场景。校验作业汇总九个包，核对架构、目录、版本、许可证和 Web 模块，生成 `verified-release` 产物和 `SHA256SUMS.txt`。推送到 `main` 时，校验通过后由 GitHub Pages 部署网页。

先在本机验证可执行程序和打包结果，再推送 `main`。确认该提交的五项构建与汇总校验全部成功，再为该提交打标签。

```sh
git push origin main
gh run list --workflow build.yml --branch main --event push --commit "$(git rev-parse HEAD)"
git tag -a v0.3.1 -m "Baud v0.3.1"
git push origin refs/tags/v0.3.1
```

[Release](../.github/workflows/release.yml) 从标签所指提交的成功构建中下载 `verified-release`，重新核对九份摘要、内嵌公钥和签名密钥，发布九个包、`SHA256SUMS.txt`、`update.json` 和 `update.sig`。只有发布作业拥有 `contents: write`。若先推了标签，待同一提交的主分支构建成功后重新运行 Release。已公开版本的代码修正使用新版本号和新标签。

**下载核验**

在对应标签的检出目录中下载九个包和校验文件。以下示例使用新的下载目录。

```sh
gh release download v0.3.1 --dir dist/downloads/v0.3.1
cd dist/downloads/v0.3.1
sha256sum -c SHA256SUMS.txt
```

macOS 可用 `shasum -a 256 -c SHA256SUMS.txt`。Windows 在 PowerShell 中运行 `Get-FileHash -Algorithm SHA256 .\Baud-0.3.1-windows-x64-portable.zip`，将结果与同名文件的 SHA-256 对照。
