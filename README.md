# PATRAN 船体线型坐标提取工具 v2.8（Rust + egui）

原 Python/Tkinter 脚本的原生重写版：单文件 exe，不依赖 Python 运行时，界面与 v2.0 Python 版保持同一套视觉，换算逻辑与原脚本逐条对齐。

- 产物：`PATRAN船体线型坐标提取工具_v2.8.exe`（约 6.9 MB，Windows GUI 子系统，静态 CRT，仅依赖 kernel32/user32/gdi32/opengl32 等系统 DLL）
- 图形后端：eframe 0.29 / glow（OpenGL）。系统若只有 Microsoft Basic Display Driver，请装显卡驱动后再运行。
- 作者：王岩浩（界面页脚、exe 属性里的 Author / CompanyName / LegalCopyright 均写入，构建日期由 `build.rs` 注入）。
- 图标与版本信息：编译时由 `build.rs` + windres 写入 exe 资源（图标 + VERSIONINFO），资源管理器「属性 → 详细信息」可见产品名与版本号。

## 功能

- 三种换算：水线面（X/Y 平移 + 自定义 Z）、横剖面（固定 X、点序反转）、纵剖面（X/Z 平移 + 自定义 Y）
- 解析宽松：只有同时含 `X=` 与 `Y=` 的行才算坐标点；表头、节点号、说明文字、只写了一半的行一律忽略，状态栏报告「已忽略 N 行」
- 空格无关：`X=1`、`X = 1`、`X　=　1`（全角空格）、`X =1 2 3 4` 都能识别
- 横剖面可勾选「输出 Y 取绝对值」，半宽统一为正数，便于先建左舷再镜像
- 输入 / 结果两个文本域固定高度、框内滚动，粘贴上百行也不会把按钮顶出窗口
- 快捷键：`Ctrl+Enter` 转换、`Ctrl+D` 复制结果、`Ctrl+1/2/3` 切页

## 界面预览

| 主界面 | 长文本框内滚动 |
|---|---|
| ![主界面](docs/screenshots/main.png) | ![长文本](docs/screenshots/long-text-scroll.png) |

| 转换结果 | 横剖面 Y 取绝对值 |
|---|---|
| ![结果](docs/screenshots/result.png) | ![横剖面](docs/screenshots/cross-abs.png) |

## 目录

```
Cargo.toml       # bin patran_extract + lib patran_core
build.rs         # 注入构建日期；Windows 目标下用 windres 编译 app.rc
app.rc           # 图标 + VERSIONINFO（改版本号改这里）
src/logic.rs     # 纯逻辑（解析/换算/舍入），带单元测试
src/main.rs      # egui 界面
assets/          # app.ico、图标 RGBA、内嵌中文字体子集
docs/screenshots # 界面截图
```

## 本机构建（Linux 调试/验证）

```bash
cargo run --release
cargo test --lib        # 13 项逻辑回归，不需要图形环境
```

## 交叉编译 Windows 单文件 exe（Linux 主机）

必须走 **MSVC 目标**。原因：musl.cc 那套 2021 年的 mingw-w64 9.0 / gcc 11.2 编译出的产物在 Win11 25H2 上启动即崩（0xC0000005，未进 main），换 MSVC 目标后正常。

```bash
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin                     # 提供 MSVC CRT/SDK 头与库

# 只需 windres（其余由 cargo-xwin 提供）。Debian/Ubuntu 上最小安装：
#   curl -O http://ftp.debian.org/debian/pool/main/b/binutils-mingw-w64/binutils-mingw-w64-x86-64_2.40-2+10.4_amd64.deb
#   dpkg-deb -x binutils-mingw-w64-x86-64_*_amd64.deb /tmp/mingw-bu
export WINDRES=/tmp/mingw-bu/usr/bin/x86_64-w64-mingw32-windres
export RUSTFLAGS="-C target-feature=+crt-static"   # 静态 CRT，去掉 VCRUNTIME140 依赖
cargo xwin build --release --target x86_64-pc-windows-msvc --bin patran_extract
```

产物在 `target/x86_64-pc-windows-msvc/release/patran_extract.exe`，复制成 `PATRAN船体线型坐标提取工具_v<版本>.exe` 即可分发。

注意：
- `cargo test` 不要带 `RUSTFLAGS`，`+crt-static` 会让 proc-macro 编译失败。
- `app.rc` 不 `#include` 任何头文件（`ICON` / `VERSIONINFO` 是 windres 内置关键字），这样只装 binutils 的 windres 也能编译，不需要完整 mingw 头文件。

## 换图标 / 改版本号

- 图标：替换 `assets/app.ico`（多尺寸 ico），窗口图标换 `assets/icon_256.rgba`（256×256 原始 RGBA，无头）与 `assets/icon_256.png`。
- 版本号：`app.rc` 里的 `FILEVERSION` / `PRODUCTVERSION` / 字符串表，以及 `Cargo.toml` 的 `version`。

## 中文字体

容器里没有可用的 CJK 字体，构建时用 fonttools 从 `NotoSansCJK-Regular.ttc` 抽出 SC Regular，按 GB2312 + ASCII + 源码字符裁剪成 3.5 MB 的 `assets/NotoSansSC-Regular.subset.otf`，由 `include_bytes!` 内嵌，比例字体首选、等宽字体作回退。要换字体，重新生成该文件并保持文件名即可。

## 逻辑与原脚本的对应关系

| 原 Python | Rust |
|---|---|
| `re.search(r'X=\s*([+-]?\d+\.?\d*)')` | `axis_value()`：先剔除整行空白再匹配，`X = 0000`、`X　=　1` 都能识别；同样要求整数部分，`MAX=` 也会命中 |
| 逐行 `re.search`，缺值即抛错 | `parse_points()`：只保留同时含 `X=` 与 `Y=` 的行，表头/节点号/分隔线/说明文字自动忽略并计数；整段无有效行才报错 |
| `round()`（银行家舍入） | `py_round()`，.5 向偶数靠拢 |
| `str(round(x))` 输出整数 | `fmt_num()`，`-0.0` 输出 `0` |
| `int(s)` 解析 5.5 抛错 | `parse_int()` 返回 `Result`，报错行号一致 |

## 快捷键

- `Ctrl+Enter` 开始转换（转换成功后自动滚到结果区）
- `Ctrl+D` 复制结果
- `Ctrl+1/2/3` 切换水线面 / 横剖面 / 纵剖面
