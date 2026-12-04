# FormulaDash（公式快输）

Windows 上的常驻置顶小面板：**点一下符号或公式片段，直接粘贴到你正在用的聊天框 / 编辑器光标处**。

技术要点：窗口带 `WS_EX_NOACTIVATE`，点击面板时**不抢焦点**，所以粘贴发生时目标窗口仍是前台，`Ctrl+V` 落在你原本要输入的位置。

作者：GLM & AROPRA & Gemini

---

## 使用说明

**直接用（免安装）**

双击 `FormulaDash.exe`。它是 PyInstaller 打的单文件包，不需要装 Python。

**基本操作**

| 动作 | 说明 |
|---|---|
| 点符号 | 把符号送进剪贴板并粘贴到当前光标处（默认「自动粘贴」开着，点完即发送 Ctrl+V） |
| `Ctrl + Alt + K` | 全局热键，呼出 / 收起面板 |
| 标签页 | 常用 / 上标 / 下标 / 箭头逻辑 / 集合数域 / 分数 / 常用组合 / 公式模板，另有「收藏」「自定义」两页 |
| 右键符号 | 加入收藏、编辑或删除自定义项 |
| 公式编辑器 | 输 LaTeX 片段，实时渲染预览，可复制成图片 |
| 关闭窗口 | 收进后台，热键仍可唤出 |

**命令行参数**（自动化 / 截图用）

```powershell
FormulaDash.exe --tab 常用
FormulaDash.exe --open-editor --ed-tab 上下标
FormulaDash.exe --plot "\int_0^\infty e^{-x^2}\,dx"
```

**数据在哪**：`%APPDATA%\FormulaPad\data.json`，存收藏、自定义项与窗口位置；出错日志在同目录 `error.log`。程序不联网。

> 想彻底重置：关掉程序、删掉那个 `data.json`，再开。

---

## 自己客制化

### 从源码跑

需要 **Python 3.10+**（源码用了较新的语法），依赖：

```powershell
python -m pip install -r requirements.txt
python formula_pad.py
```

`requirements.txt` 里三样：

| 依赖 | 用途 |
|---|---|
| `Pillow` | 生成/合成图片公式、圆角玻璃质感 |
| `matplotlib` | 用 mathtext 把 LaTeX 渲染成位图 |
| `numpy` | matplotlib 的间接依赖，公式渲染里也用得到 |

`tkinter` 是标准库，Windows 版 Python 自带；若报缺，重装 Python 时勾选 “tcl/tk and IDLE”。

### 改哪里

| 想改的东西 | 位置 |
|---|---|
| 符号表 / 标签页 | `formula_pad.py` 里的 `CATEGORIES`（约 521 行），结构是 `(页名, [(显示, 搜索关键字, 光标偏移), ...])` |
| 默认数据 | `DEFAULT_DATA`（约 820 行）：`favorites` / `custom` / `auto_paste` / `topmost` / `shift_insert` / `pos` |
| 配色 | 顶部常量 `BG` / `TITLE_BG` / `BORDER` / `MUTED` / `ACCENT` 等 |
| 热键 | `HOTKEY_VKS`（`Ctrl + Alt + K` 对应 `0x11, 0x12, 0x4B`） |
| 字体 | 搜 `Microsoft YaHei` / `SimHei`，以及 `matplotlib.rcParams` 里的字体列表 |
| 数据目录 | `DATA_DIR`（默认 `%APPDATA%\FormulaPad`） |

### 改完重新打包

```powershell
python -m pip install pyinstaller
cd build
pyinstaller FormulaDash.spec
```

`build/FormulaDash.spec` 已用相对路径（源码 `../formula_pad.py`、图标 `app.ico`），产物在 `build/dist/FormulaDash.exe`。

### 依赖环境小结

- 运行 exe：无依赖，Windows 10/11 x64；
- 从源码运行：Python 3.10+、Pillow、matplotlib、numpy（tkinter 自带）；
- 重新打包：再加 PyInstaller。

---

## 已知限制

- 仅 Windows：窗口样式、剪贴板、按键注入都走 Win32 API；
- 靠 `Ctrl+V` / `Shift+Insert` 投递到前台窗口，个别接管键盘的程序（远程桌面、部分游戏）可能不认；
- 公式渲染用 matplotlib mathtext，不覆盖完整 LaTeX 宏包。

## 许可

MIT
