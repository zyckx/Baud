[返回 Baud](../README.md) · [更新记录](../CHANGELOG.md) · [构建记录](https://github.com/zyckx/serial-gpui/actions/workflows/build.yml) · [发布记录](https://github.com/zyckx/serial-gpui/actions/workflows/release.yml)

**版本与变更说明**

发布使用 `v主版本.次版本.修订号` 形式的带注释标签。以下以 `0.3.0` 为例，发布其他版本时替换示例版本号。

1. 更新根目录 `Cargo.toml` 中的 `workspace.package.version`。运行 `cargo check --workspace` 并核对 `Cargo.lock` 中的三个工作区包版本。
2. 更新 `assets/Info.plist` 的 `CFBundleShortVersionString`，递增 `CFBundleVersion`。Windows 文件版本由 `build.rs` 读取 Cargo 版本生成。
3. 同步 `THIRD_PARTY_LICENSES.txt` 的工作区版本和依赖许可。在 `CHANGELOG.md` 开头添加 `## 0.3.0` 这样的版本行，正文会用于 GitHub Release。发布说明使用完整链接。
4. 使用 Python 3.11 或更新版本运行以下命令。Windows 可用 `py`。

```sh
python scripts/package.py version
python -B -m unittest discover -s tests -p test_package.py -v
cargo fmt --all --check
cargo test --workspace --locked --release
```

**本地打包**

[打包脚本](../scripts/package.py) 从 `target/release` 读取桌面程序，也支持 `CARGO_TARGET_DIR`。先在对应系统运行 `cargo build --workspace --locked --release`，再执行该平台命令。网页端先按[构建说明](../README.md)安装 wasm-bindgen CLI 和 WebAssembly 目标。

| 平台 | 命令 | 包内入口 |
| --- | --- | --- |
| Windows x64 | `python scripts/package.py windows-x64` | `baud.exe` |
| Linux x64 | `python scripts/package.py linux-x64` | `baud` |
| macOS Apple Silicon | `python scripts/package.py macos-arm64` | `Baud.app` |
| macOS Intel | `python scripts/package.py macos-x64` | `Baud.app` |
| Web | `node web/build.mjs` 后运行 `python scripts/package.py web` | `index.html` |

产物写到 `dist/release/`。每个包携带程序、依赖、图标和字体的许可文件。macOS 在打包时运行 `codesign` 做本地签名和校验，不包含 Developer ID 或公证。Web 包只包含当前加载器和它引用的模块。

**发布到 GitHub**

[Build](../.github/workflows/build.yml) 在推送到 `main`、提交 Pull Request 或手动触发时执行。桌面矩阵构建四个原生包，Linux 使用伪终端测试实际收发。Web 作业运行 Web Serial、原型和浏览器场景。校验作业汇总五个包，核对架构、目录、版本、许可证和 Web 模块，生成 `verified-release` 产物和 `SHA256SUMS.txt`。推送到 `main` 时，校验通过后由 GitHub Pages 部署网页。

先推送 `main`，确认目标提交的 Build 成功，再为该提交打标签。

```sh
git push origin main
gh run list --workflow build.yml --branch main --event push --commit "$(git rev-parse HEAD)"
git tag -a v0.3.0 -m "Baud v0.3.0"
git push origin refs/tags/v0.3.0
```

[Release](../.github/workflows/release.yml) 从标签所指提交的成功构建中下载 `verified-release`，重新计算五份摘要并与构建结果比较，再上传相同的包和校验文件。工作流通过仓库的 `GITHUB_TOKEN` 操作，只有发布作业拥有 `contents: write`。若先推了标签，待同一提交的主分支构建成功后重新运行 Release。已公开版本的代码修正使用新版本号和新标签。

**下载核验**

在对应标签的检出目录中下载五个包和校验文件。以下示例使用新的下载目录。

```sh
gh release download v0.3.0 --dir dist/downloads/v0.3.0
cd dist/downloads/v0.3.0
sha256sum -c SHA256SUMS.txt
```

macOS 可用 `shasum -a 256 -c SHA256SUMS.txt`。Windows 在 PowerShell 中运行 `Get-FileHash -Algorithm SHA256 .\Baud-0.3.0-windows-x64.zip`，将结果与同名文件的 SHA-256 对照。
