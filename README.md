# FormulaDash（公式快输）

Windows 上的公式编辑器：**Rust + Direct2D/DirectWrite** 实现，单个 exe 只有 **832 KB**，不需要 Python、不需要运行时。自 1.2.0 起从 Python 版整体重写为 Rust 版（旧版见提交历史）。

> 作者：GLM & AROPRA & Gemini · MIT
> 平台：Windows 10/11 x64

## 功能

- **公式编辑区**：所见即所得的二维排版（分式、根号、上下标、大型运算符、矩阵、方程组、括号伸缩等），基于自研 AST（`ast.rs`）。
- **多种输出**：
  - 复制 **LaTeX**（`Ctrl+V` 贴到任意编辑器）；
  - 复制 **高清 PNG**（Direct2D 渲染，粘贴到任意支持图片的窗口）；
  - **「导入 Office」**：把当前公式以 OMML 原生公式（Flat OPC XML）写进 Word / WPS，另带 PNG 兜底给 PPT / Excel；
  - 一键粘贴图片到上一个活动窗口；保存 PNG 到文件。
- **自动联想**：手打 `fx`、`sin`、`sum`、`int`、`cases`、`mat`、`hbar`、`jw`、`pi` 等会给出模板，`↑↓` 选、`Enter` 确认；方程组内回车加行。
- **编辑操作**：`Ctrl+Z / Ctrl+Y` 撤销重做，光标 / 选区编辑。
- **函数绘图**：输入一元表达式（如 `sqrt(9 - x^2)`、`2sin(x)/x`）生成 1:1 函数图像。
- **悬浮球（Orb）**：逐像素透明、呼吸动画、自动吸附屏幕边缘的浮窗入口。
- **模板库**：分式、倒数、定积分、根号等一键插入。

## 直接用

双击 `FormulaDash.exe`。

命令行自检（不打开主窗口）：

```powershell
FormulaDash.exe --self-test D:\temp\self_test_rs.txt
```

会跑一遍 AST→LaTeX/OMML 序列化、Direct2D 渲染 PNG、自动补全、表达式求值，写出 `SELF_TEST_PASS` 和若干 PNG。

## 从源码构建

依赖：

- Rust stable（`rustc 1.100` / `cargo 1.100` 测过）；
- MSVC 链接器（Visual Studio Build Tools 的「使用 C++ 的桌面开发」）；
- Windows SDK 的 `rc.exe`（`build.rs` 会到 `C:\Program Files (x86)\Windows Kits\10\bin` 找它来编译图标与 manifest）；
- crate 只有 `windows 0.58`（features 已在 `Cargo.toml` 里列好）。

```powershell
cd formuladash-rs
cargo build --release
# 产物：target\release\FormulaDash.exe
```

`build.rs` 用 `CARGO_MANIFEST_DIR/../build/app.ico` 作图标，`src/d2d.rs` 用 `include_bytes!("../../build/app_logo.png")` 内嵌 logo——两处都相对仓库根目录，**保留下面的目录结构即可**。

## 目录

```
FormulaDash.exe       成品（打包自下面的源码）
formuladash-rs/
  Cargo.toml / Cargo.lock   包定义与锁定依赖（edition 2021，包名 formuladash-rs，bin 名 FormulaDash）
  build.rs                  编译图标/manifest 资源，链接进 exe
  src/
    main.rs                 入口：画窗口或走 --self-test
    ast.rs                  结构化公式 AST：LaTeX / OMML 序列化、光标与撤销
    math_layout.rs          二维排版（框 / 基线、PNG 渲染）
    d2d.rs                  Direct2D / DirectWrite / WIC 封装
    ui_main.rs              主窗口、按钮、状态栏、模板区
    ui_editor.rs            编辑区交互、自动补全、快捷键
    ui_graph.rs             函数绘图窗口
    ui_orb.rs               悬浮球（逐像素透明分层窗口）
    autocomplete.rs         补全词条
    expr_eval.rs            表达式求值（绘图用）
    symbols.rs              符号表
    win32_ops.rs            Win32：剪贴板、粘贴注入、图标、DPI 等
build/
  app.ico                   应用图标（build.rs 使用）
  app_logo.png              logo（d2d.rs include_bytes 内嵌）
```

## 已知限制

- 仅 Windows x64（Direct2D + Win32 窗口样式）。
- 公式排版与渲染基于 Direct2D/DirectWrite，需要系统字体（数学字体由系统提供）。
- 没有做安装包，单 exe 便携运行；配置/数据位置以程序内部实现为准。

## 许可

MIT（见 `LICENSE`）。
