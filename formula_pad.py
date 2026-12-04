# -*- coding: utf-8 -*-
"""
公式快输 (FormulaPad)
一个常驻置顶的小面板：点一下符号 / 公式片段，自动粘贴到当前聊天框光标处。
核心思路：窗口设置 WS_EX_NOACTIVATE（点击时不抢焦点），所以 Ctrl+V 直接发给你正在用的窗口。
"""
import copy
import ctypes
import io
import json
import os
import re
import struct
import sys
import time
import traceback
from ctypes import wintypes

import tkinter as tk
from tkinter import font as tkfont
from tkinter import ttk

APP_NAME = "FormulaDash"
HOTKEY_VKS = (0x11, 0x12, 0x4B)  # Ctrl + Alt + K

DATA_DIR = os.path.join(os.environ.get("APPDATA", os.path.expanduser("~")), "FormulaPad")
DATA_FILE = os.path.join(DATA_DIR, "data.json")
LOG_FILE = os.path.join(DATA_DIR, "error.log")

# ----------------------------------------------------------------------------
# Win32
# ----------------------------------------------------------------------------
user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

user32.GetForegroundWindow.restype = wintypes.HWND
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
user32.GetWindowLongW.restype = wintypes.LONG
user32.SetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int, wintypes.LONG]
user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
user32.SetWindowPos.restype = wintypes.BOOL
user32.SetWindowLongW.restype = wintypes.LONG
user32.GetAncestor.argtypes = [wintypes.HWND, wintypes.UINT]
user32.GetAncestor.restype = wintypes.HWND
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
user32.IsIconic.argtypes = [wintypes.HWND]
user32.IsWindow.argtypes = [wintypes.HWND]
user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.BringWindowToTop.argtypes = [wintypes.HWND]
user32.SetFocus.argtypes = [wintypes.HWND]
user32.SetFocus.restype = wintypes.HWND
user32.AttachThreadInput.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.BOOL]
user32.GetAsyncKeyState.argtypes = [ctypes.c_int]
user32.GetAsyncKeyState.restype = ctypes.c_short
user32.keybd_event.argtypes = [ctypes.c_ubyte, ctypes.c_ubyte, wintypes.DWORD, ctypes.c_size_t]
user32.OpenClipboard.argtypes = [wintypes.HWND]
user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
user32.SetClipboardData.restype = wintypes.HANDLE
kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
kernel32.GlobalAlloc.restype = wintypes.HGLOBAL
kernel32.GlobalLock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalLock.restype = ctypes.c_void_p
kernel32.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalFree.argtypes = [wintypes.HGLOBAL]

GWL_STYLE = -16
GWL_EXSTYLE = -20
WS_MINIMIZEBOX = 0x00020000
WS_SYSMENU = 0x00080000
WS_EX_TOOLWINDOW = 0x00000080
WS_EX_APPWINDOW = 0x00040000
WS_EX_NOACTIVATE = 0x08000000
GA_ROOT = 2
HWND_TOP, HWND_TOPMOST, HWND_NOTOPMOST = 0, -1, -2
SWP_NOSIZE, SWP_NOMOVE, SWP_NOACTIVATE = 0x0001, 0x0002, 0x0010
DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND = 33, 2
SW_MINIMIZE = 6
SW_RESTORE = 9
GMEM_MOVEABLE = 0x0002
CF_UNICODETEXT = 13
VK_SHIFT, VK_CONTROL, VK_LEFT, VK_INSERT = 0x10, 0x11, 0x25, 0x2D
KEYEVENTF_KEYUP = 0x0002

IGNORED_CLASSES = {"Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd",
                   "Windows.UI.Core.CoreWindow", "Xaml_WindowedPopupClass", "ForegroundStaging",
                   "MultitaskingViewFrame"}


def _key(vk, up=False):
    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)


def _dwm_set(hwnd, attr, value):
    try:
        dwm = ctypes.WinDLL("dwmapi")
        v = ctypes.c_int(value)
        dwm.DwmSetWindowAttribute(wintypes.HWND(hwnd), attr, ctypes.byref(v), 4)
        return True
    except Exception:
        return False


def round_corners(hwnd):
    """Win11：让无边框窗口也拥有系统级圆角（和普通窗口一致）；旧系统静默忽略。"""
    return _dwm_set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)


def set_topmost(tkwin, on):
    """置顶/取消置顶。同步调用 Tk 与 Win32 SetWindowPos，确保无边框与普通窗口均立刻生效。"""
    tkwin.attributes("-topmost", bool(on))
    tkwin.update_idletasks()
    hwnd = user32.GetAncestor(tkwin.winfo_id(), GA_ROOT)
    if hwnd:
        user32.SetWindowPos(hwnd, HWND_TOPMOST if on else HWND_NOTOPMOST, 0, 0, 0, 0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)


def tint_caption(tkwin, bg="#ebf0fa", fg="#1e293b"):
    """Win11：把系统标题栏染成与界面一致的淡雾蓝；旧系统会静默忽略。"""
    tkwin.update_idletasks()
    hwnd = user32.GetAncestor(tkwin.winfo_id(), GA_ROOT)
    _dwm_set(hwnd, 35, int(bg[5:7] + bg[3:5] + bg[1:3], 16))     # COLORREF: 0x00BBGGRR
    _dwm_set(hwnd, 36, int(fg[5:7] + fg[3:5] + fg[1:3], 16))


def apply_icon(tkwin):
    """为窗口与任务栏设置自定义应用图标。"""
    bases = [getattr(sys, "_MEIPASS", ""), os.path.dirname(os.path.abspath(__file__)),
             os.path.join(os.path.dirname(os.path.abspath(__file__)), "build")]
    for base in bases:
        if not base:
            continue
        p = os.path.join(base, "app.ico")
        if os.path.isfile(p):
            try:
                tkwin.iconbitmap(p)
                return True
            except Exception:
                pass
    return False


def set_clipboard_text(text):
    """通过 Win32 写剪贴板 (CF_UNICODETEXT)，即使程序退出内容也还在。"""
    data = text.encode("utf-16-le") + b"\x00\x00"
    for _ in range(5):
        if not user32.OpenClipboard(None):
            time.sleep(0.04)
            continue
        try:
            user32.EmptyClipboard()
            h = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
            if not h:
                return False
            p = kernel32.GlobalLock(h)
            ctypes.memmove(p, data, len(data))
            kernel32.GlobalUnlock(h)
            if not user32.SetClipboardData(CF_UNICODETEXT, h):
                kernel32.GlobalFree(h)
                return False
            return True
        finally:
            user32.CloseClipboard()
    return False


def force_foreground(hwnd):
    """把目标窗口拉到前台 (通过 AttachThreadInput 绕过系统限制)。"""
    if not hwnd or not user32.IsWindow(hwnd):
        return False
    if user32.IsIconic(hwnd):
        user32.ShowWindow(hwnd, SW_RESTORE)
    fg = user32.GetForegroundWindow()
    t_fg = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    t_me = kernel32.GetCurrentThreadId()
    attached = False
    if t_fg and t_fg != t_me:
        attached = bool(user32.AttachThreadInput(t_me, t_fg, True))
    try:
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
        user32.SetFocus(hwnd)
    finally:
        if attached:
            user32.AttachThreadInput(t_me, t_fg, False)
    return user32.GetForegroundWindow() == hwnd


def send_paste(use_shift_insert=False):
    time.sleep(0.03)
    if use_shift_insert:
        _key(VK_SHIFT)
        _key(VK_INSERT)
        time.sleep(0.03)
        _key(VK_INSERT, True)
        _key(VK_SHIFT, True)
    else:
        _key(VK_CONTROL)
        time.sleep(0.02)
        _key(ord("V"))
        time.sleep(0.03)
        _key(ord("V"), True)
        _key(VK_CONTROL, True)


def send_left(n):
    time.sleep(0.04)
    for _ in range(n):
        _key(VK_LEFT)
        _key(VK_LEFT, True)
        time.sleep(0.01)


def window_title(hwnd):
    n = user32.GetWindowTextLengthW(hwnd)
    buf = ctypes.create_unicode_buffer(n + 1)
    user32.GetWindowTextW(hwnd, buf, n + 1)
    return buf.value


def window_class(hwnd):
    buf = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(hwnd, buf, 256)
    return buf.value


def is_valid_target(hwnd):
    if not hwnd or not user32.IsWindow(hwnd):
        return False
    if window_class(hwnd) in IGNORED_CLASSES:
        return False
    return bool(window_title(hwnd))


user32.RegisterClipboardFormatW.argtypes = [wintypes.LPCWSTR]
user32.RegisterClipboardFormatW.restype = wintypes.UINT


def set_clipboard_image(img_rgba, dib_bg=(255, 255, 255)):
    """把 PIL RGBA 图片放进剪贴板：同时提供 CF_DIB（微信/Word/QQ 认）和 PNG 格式（Electron/Chrome 类聊天框认）。"""
    from PIL import Image
    png = io.BytesIO()
    img_rgba.save(png, "PNG")
    png_bytes = png.getvalue()
    base = Image.new("RGBA", img_rgba.size, dib_bg + (255,))
    base.alpha_composite(img_rgba)
    rgb = base.convert("RGB")
    w, h = rgb.size
    raw = rgb.tobytes("raw", "BGRX")
    rb = w * 4
    flipped = b"".join(raw[i:i + rb] for i in range(len(raw) - rb, -1, -rb))
    dib = struct.pack("<IiiHHIIiiII", 40, w, h, 1, 32, 0, len(flipped), 0, 0, 0, 0) + flipped
    cf_png = user32.RegisterClipboardFormatW("PNG")

    def _h(data):
        hmem = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
        p = kernel32.GlobalLock(hmem)
        ctypes.memmove(p, data, len(data))
        kernel32.GlobalUnlock(hmem)
        return hmem

    for _ in range(5):
        if not user32.OpenClipboard(None):
            time.sleep(0.04)
            continue
        try:
            user32.EmptyClipboard()
            user32.SetClipboardData(8, _h(dib))       # CF_DIB
            user32.SetClipboardData(cf_png, _h(png_bytes))
            return True
        finally:
            user32.CloseClipboard()
    return False


# ----------------------------------------------------------------------------
# LaTeX -> PNG（matplotlib mathtext，离线渲染）
# ----------------------------------------------------------------------------
_INT_RE = re.compile(r"\\(i{1,3}nt|oii?nt)(?![A-Za-z])")


def _read_group(s, i):
    """s[i] 是 _ 或 ^，读取它的参数（{...} 或单个 token），返回 (内容, 结束位置)。"""
    j = i + 1
    if j >= len(s):
        return "", j
    if s[j] == "{":
        depth, k = 1, j + 1
        while k < len(s) and depth:
            if s[k] == "{":
                depth += 1
            elif s[k] == "}":
                depth -= 1
            k += 1
        return s[j + 1:k - 1], k
    if s[j] == "\\":
        m = re.match(r"\\[A-Za-z]+|\\.", s[j:])
        return m.group(0), j + m.end()
    return s[j], j + 1


def _stack_int_limits(tex):
    """mathtext 不支持 \\limits，把 \\int_a^b 改写成上下堆叠的形式（只影响渲染，不改源码）。"""
    out, i = [], 0
    while i < len(tex):
        m = _INT_RE.match(tex, i)
        if not m:
            out.append(tex[i])
            i += 1
            continue
        j, lo, hi = m.end(), None, None
        while j < len(tex) and tex[j] in "_^":
            op = tex[j]
            g, j = _read_group(tex, j)
            if op == "_":
                lo = g
            else:
                hi = g
        core = r"\int"
        if lo is not None or hi is not None:
            if hi is not None:
                core = r"\overset{%s}{%s}" % (hi, core)
            if lo is not None:
                core = r"\underset{%s}{%s}" % (lo, core)
        out.append(core)
        i = j
    return "".join(out)


_MAT_RE = re.compile(r"\\begin\{(bmatrix|pmatrix|vmatrix|Bmatrix)\}(.*?)\\end\{\1\}", re.S)


def _render_matrix_png(env, body, color, fontsize):
    """把 LaTeX 矩阵环境渲染为高分辨率 PIL RGBA 图片（单元格用 mathtext，括号 4x 超采样矢量绘制）。"""
    from PIL import Image, ImageDraw
    rows_raw = [r.strip() for r in body.split(r"\\") if r.strip()]
    grid = []
    for r in rows_raw:
        cells = []
        for c in r.split("&"):
            ct = c.strip()
            cells.append(_render_line_png(ct, color, fontsize) if ct else Image.new("RGBA", (12, 12), (0, 0, 0, 0)))
        grid.append(cells)
    R = len(grid)
    C = max((len(r) for r in grid), default=1)
    for r in grid:
        while len(r) < C:
            r.append(Image.new("RGBA", (12, 12), (0, 0, 0, 0)))
    col_w = [max(grid[r][c].width for r in range(R)) for c in range(C)]
    row_h = [max(grid[r][c].height for c in range(C)) for r in range(R)]
    cgap, rgap = max(18, fontsize), max(12, fontsize // 2)
    inner_w = sum(col_w) + cgap * max(0, C - 1)
    inner_h = sum(row_h) + rgap * max(0, R - 1)
    pad_v, pad_h = 10, 10
    bw = 20 if env != "vmatrix" else 14
    W = bw + pad_h + inner_w + pad_h + bw
    H = inner_h + 2 * pad_v
    out = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    ry = pad_v
    for r in range(R):
        cx = bw + pad_h
        for c in range(C):
            im = grid[r][c]
            out.alpha_composite(im, (cx + (col_w[c] - im.width) // 2, ry + (row_h[r] - im.height) // 2))
            cx += col_w[c] + cgap
        ry += row_h[r] + rgap
    # 4x 超采样矢量括号
    S = 4
    ov = Image.new("RGBA", (W * S, H * S), (0, 0, 0, 0))
    d = ImageDraw.Draw(ov)
    rgb = tuple(int(c * 255) if isinstance(c, float) and c <= 1.0 else int(c) for c in color[:3])
    rgba = rgb + (255,)
    lw = max(3, int(round(fontsize * 0.14))) * S
    top_y, bot_y = 4 * S, (H - 4) * S

    def draw_br(bx, is_left):
        x0 = bx * S
        bws = bw * S
        if env == "bmatrix":
            xb = x0 + int(bws * (0.30 if is_left else 0.70))
            xt = xb + int(bws * (0.55 if is_left else -0.55))
            d.line([(xt, top_y), (xb, top_y), (xb, bot_y), (xt, bot_y)], fill=rgba, width=lw, joint="curve")
        elif env == "vmatrix":
            xb = x0 + bws // 2
            d.line([(xb, top_y), (xb, bot_y)], fill=rgba, width=lw)
        elif env == "pmatrix":
            xin = x0 + bws * (0.82 if is_left else 0.18)
            xout = x0 + bws * (0.22 if is_left else 0.78)
            pts = []
            for st in range(25):
                u = st / 24.0
                yy = top_y + (bot_y - top_y) * u
                xx = xin + (xout - xin) * ((4.0 * u * (1.0 - u)) ** 0.65)
                pts.append((xx, yy))
            d.line(pts, fill=rgba, width=lw, joint="curve")
        elif env == "Bmatrix":
            xin = x0 + bws * (0.82 if is_left else 0.18)
            xmid = x0 + bws * 0.5
            xout = x0 + bws * (0.14 if is_left else 0.86)
            ym = (top_y + bot_y) / 2
            pts = [(xin, top_y), (xmid, top_y + 12 * S), (xmid, ym - 12 * S),
                   (xout, ym), (xmid, ym + 12 * S), (xmid, bot_y - 12 * S), (xin, bot_y)]
            d.line(pts, fill=rgba, width=lw, joint="curve")

    draw_br(0, True)
    draw_br(W - bw, False)
    out.alpha_composite(ov.resize((W, H), Image.LANCZOS))
    return out


def _sanitize_for_mathtext(ln):
    """把未填完的空花括号补成 \\square 占位，避免 mathtext 因空分子/空分母/空根号报错。"""
    ln = re.sub(r"\\frac\{\s*\}\{\s*\}", r"\\frac{\\square}{\\square}", ln)
    ln = re.sub(r"\\frac\{\s*\}", r"\\frac{\\square}", ln)
    ln = re.sub(r"(\\frac\{[^{}]*\})\{\s*\}", r"\1{\\square}", ln)
    ln = re.sub(r"\\sqrt\{\s*\}", r"\\sqrt{\\square}", ln)
    ln = re.sub(r"\\left([(\[|{])\s*\\right([)\]|}])", r"\\left\1\\square\\right\2", ln)
    ln = re.sub(r"([_^])\{\s*\}", r"\1{\\square}", ln)
    return ln


def _norm_mpl_color(color):
    """把 0..255 或 0..1 的 RGB 元组统一归一为 matplotlib 接受的 0..1 浮点元组。"""
    if isinstance(color, (tuple, list)) and len(color) >= 3:
        if any(isinstance(c, (int, float)) and c > 1 for c in color[:3]):
            return tuple(max(0.0, min(1.0, float(c) / 255.0)) for c in color[:3])
        return tuple(max(0.0, min(1.0, float(c))) for c in color[:3])
    return color


def _render_line_png(ln, color, fontsize):
    """渲染单行 LaTeX（支持混合矩阵与普通公式；遇到不规范公式自动兜底纯文本渲染，永不报错）。"""
    from PIL import Image
    mpl_color = _norm_mpl_color(color)
    if _MAT_RE.search(ln):
        parts, pos = [], 0
        for m in _MAT_RE.finditer(ln):
            pre = ln[pos:m.start()].strip()
            if pre:
                parts.append(_render_line_png(pre, mpl_color, fontsize))
            parts.append(_render_matrix_png(m.group(1), m.group(2), mpl_color, fontsize))
            pos = m.end()
        tail = ln[pos:].strip()
        if tail:
            parts.append(_render_line_png(tail, mpl_color, fontsize))
        gap = 8
        w = sum(im.width for im in parts) + gap * max(0, len(parts) - 1)
        h = max((im.height for im in parts), default=1)
        out = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        x = 0
        for im in parts:
            out.alpha_composite(im, (x, (h - im.height) // 2))
            x += im.width + gap
        return out
    from matplotlib.figure import Figure
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    san = _sanitize_for_mathtext(_stack_int_limits(ln))
    for expr in ("$" + san + "$", ln):
        try:
            fig = Figure(figsize=(0.1, 0.1), dpi=200)
            FigureCanvasAgg(fig)
            fig.text(0, 0, expr, fontsize=fontsize, color=mpl_color)
            buf = io.BytesIO()
            fig.savefig(buf, format="png", dpi=200, transparent=True, bbox_inches="tight", pad_inches=0.06)
            return Image.open(buf).convert("RGBA")
        except Exception:
            continue
    # 最终兜底：禁用 mathtext 解析，直接纯文本渲染，确保任意内容都能导出图片
    fig = Figure(figsize=(0.1, 0.1), dpi=200)
    FigureCanvasAgg(fig)
    fig.text(0, 0, ln.replace("$", r"\$"), fontsize=fontsize, color=mpl_color, parse_math=False)
    buf = io.BytesIO()
    fig.savefig(buf, format="png", dpi=200, transparent=True, bbox_inches="tight", pad_inches=0.06)
    return Image.open(buf).convert("RGBA")


def render_latex(text, color=(0, 0, 0), fontsize=20):
    """返回 PIL RGBA 图片（透明底）。支持普通 mathtext、矩阵环境、未填完空位及任意非空文本。"""
    os.environ.setdefault("MPLBACKEND", "Agg")
    import matplotlib
    matplotlib.rcParams["mathtext.fontset"] = "cm"
    matplotlib.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
    from PIL import Image
    mpl_color = _norm_mpl_color(color)
    lines = [ln.strip().strip("$").strip() for ln in text.splitlines() if ln.strip()]
    if not lines:
        raise ValueError("empty")
    imgs = [_render_line_png(ln, mpl_color, fontsize) for ln in lines]
    gap = 10
    w = max(im.width for im in imgs)
    h = sum(im.height for im in imgs) + gap * (len(imgs) - 1)
    out = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    y = 0
    for im in imgs:
        out.alpha_composite(im, ((w - im.width) // 2, y))
        y += im.height + gap
    return out


# ----------------------------------------------------------------------------
# 符号库：(显示文本, 搜索关键字, 粘贴后光标左移字符数)
# ----------------------------------------------------------------------------
def _greek():
    low = [("α", "alpha 阿尔法"), ("β", "beta 贝塔"), ("γ", "gamma 伽马"), ("δ", "delta 德尔塔"),
           ("ε", "epsilon 艾普西龙"), ("ζ", "zeta 泽塔"), ("η", "eta 艾塔"), ("θ", "theta 西塔"),
           ("ι", "iota 约塔"), ("κ", "kappa 卡帕"), ("λ", "lambda 拉姆达"), ("μ", "mu 缪"),
           ("ν", "nu 纽"), ("ξ", "xi 克西"), ("π", "pi 派"), ("ρ", "rho 柔"),
           ("σ", "sigma 西格玛"), ("τ", "tau 陶"), ("υ", "upsilon 宇普西龙"), ("φ", "phi 斐"),
           ("χ", "chi 希"), ("ψ", "psi 普西"), ("ω", "omega 欧米伽"), ("ϑ", "vartheta 变体theta")]
    up = [("Γ", "Gamma 大写伽马"), ("Δ", "Delta 大写德尔塔 增量"), ("Θ", "Theta 大写西塔"),
          ("Λ", "Lambda 大写拉姆达"), ("Ξ", "Xi 大写克西"), ("Π", "Pi 大写派"), ("Σ", "Sigma 大写西格玛 求和"),
          ("Φ", "Phi 大写斐"), ("Ψ", "Psi 大写普西"), ("Ω", "Omega 大写欧米伽 欧姆")]
    return [(s, l, 0) for s, l in low + up]


CATEGORIES = [
    ("常用", [
        ("×", "乘号 times multiply 乘", 0), ("÷", "除号 divide 除", 0), ("±", "正负号 plus minus 正负", 0),
        ("∓", "负正号", 0), ("≠", "不等于 not equal neq 不等于", 0), ("≈", "约等于 approximate 约等于", 0),
        ("≡", "恒等于 equivalent 全等 同余", 0), ("≤", "小于等于 leq 小于等于", 0), ("≥", "大于等于 geq 大于等于", 0),
        ("≪", "远小于", 0), ("≫", "远大于", 0), ("∝", "正比于 proportional 正比", 0), ("≃", "渐近等于", 0),
        ("≅", "全同 congruent", 0), ("∞", "无穷 infinity 无限", 0),
        ("∑", "求和 sum 西格玛大写", 0), ("∏", "求积 product", 0), ("∫", "积分 integral 积分", 0), ("∮", "环路积分 contour", 0),
        ("∬", "二重积分", 0), ("∂", "偏导 partial 偏微分", 0), ("∇", "nabla 梯度 del", 0), ("∆", "增量 delta 变化", 0),
        ("°", "度 degree 角度", 0), ("℃", "摄氏度", 0), ("·", "点乘 dot", 0), ("∘", "复合 compose", 0),
        ("⊗", "张量积 tensor", 0), ("⊕", "直和 xor", 0), ("∅", "空集 empty set 空集", 0), ("!", "阶乘 factorial", 0),
    ]),
    ("希腊字母", _greek()),
    ("上标", [
        ("⁰", "上标0"), ("¹", "上标1 一次"), ("²", "上标2 平方 square 二次"), ("³", "上标3 立方 cube 三次"),
        ("⁴", "上标4"), ("⁵", "上标5"), ("⁶", "上标6"), ("⁷", "上标7"), ("⁸", "上标8"), ("⁹", "上标9"),
        ("⁺", "上标正号"), ("⁻", "上标负号 minus 负"), ("⁼", "上标等号"), ("⁽", "上标左括号"), ("⁾", "上标右括号"),
        ("ⁿ", "上标n 次方"), ("ⁱ", "上标i"), ("ᵀ", "上标T 转置 transpose"), ("ᵃ", "上标a"), ("ᵇ", "上标b"), ("ᶜ", "上标c"),
        ("ᵈ", "上标d"), ("ᵉ", "上标e"), ("ᶠ", "上标f"), ("ᵍ", "上标g"), ("ʰ", "上标h"), ("ʲ", "上标j"), ("ᵏ", "上标k"),
        ("ˡ", "上标l"), ("ᵐ", "上标m"), ("ᵒ", "上标o"), ("ᵖ", "上标p"), ("ʳ", "上标r"), ("ˢ", "上标s"), ("ᵗ", "上标t"),
        ("ᵘ", "上标u"), ("ᵛ", "上标v"), ("ʷ", "上标w"), ("ˣ", "上标x"), ("ʸ", "上标y"), ("ᶻ", "上标z"),
    ]),
    ("下标", [
        ("₀", "下标0"), ("₁", "下标1"), ("₂", "下标2"), ("₃", "下标3"), ("₄", "下标4"), ("₅", "下标5"), ("₆", "下标6"),
        ("₇", "下标7"), ("₈", "下标8"), ("₉", "下标9"), ("₊", "下标加号"), ("₋", "下标减号 负"), ("₌", "下标等号"),
        ("₍", "下标左括号"), ("₎", "下标右括号"), ("ₐ", "下标a"), ("ₑ", "下标e"), ("ₕ", "下标h"), ("ᵢ", "下标i"),
        ("ⱼ", "下标j"), ("ₖ", "下标k"), ("ₗ", "下标l"), ("ₘ", "下标m"), ("ₙ", "下标n"), ("ₒ", "下标o"), ("ₚ", "下标p"),
        ("ᵣ", "下标r"), ("ₛ", "下标s"), ("ₜ", "下标t"), ("ᵤ", "下标u"), ("ᵥ", "下标v"), ("ₓ", "下标x"),
    ]),
    ("箭头逻辑", [
        ("→", "箭头 arrow 右 right to 趋于", 0), ("←", "左箭头 left", 0), ("↑", "上箭头 up", 0), ("↓", "下箭头 down", 0),
        ("↔", "左右箭头 双向", 0), ("⇒", "推出 implies 右双箭头", 0), ("⇐", "左双箭头", 0), ("⇔", "等价 当且仅当 iff 双箭头", 0),
        ("⟶", "长箭头", 0), ("⟹", "长双箭头 推出", 0), ("⟺", "长等价箭头", 0), ("↦", "映射 mapsto 映到", 0),
        ("↗", "右上箭头", 0), ("↘", "右下箭头", 0), ("⇀", "向量箭头", 0), ("¬", "非 not 否定", 0), ("∧", "与 and 且", 0),
        ("∨", "或 or", 0), ("⊕", "异或 xor", 0), ("⊙", "同或", 0), ("⊤", "真 top", 0), ("⊥", "假 bottom 垂直", 0),
        ("⊢", "推导 entails", 0), ("⊨", "逻辑蕴涵 models", 0), ("∀", "任意 forall 所有", 0), ("∃", "存在 exists 存在", 0),
        ("∄", "不存在", 0), ("∴", "所以 therefore", 0), ("∵", "因为 because since", 0), (":=", "定义为 define 赋值", 0),
        ("≔", "定义为", 0), ("†", "伪逆 dagger 共轭转置", 0),
    ]),
    ("集合数域", [
        ("∈", "属于 in 属于", 0), ("∉", "不属于 not in", 0), ("∋", "包含元素", 0), ("⊂", "真子集 subset", 0),
        ("⊃", "真包含 superset", 0), ("⊆", "子集 包含于", 0), ("⊇", "包含", 0), ("∪", "并集 union", 0),
        ("∩", "交集 intersection", 0), ("∖", "差集", 0), ("∅", "空集", 0), ("ℝ", "实数 real 实数集", 0),
        ("ℂ", "复数 complex", 0), ("ℕ", "自然数 natural", 0), ("ℤ", "整数 integer", 0), ("ℚ", "有理数 rational", 0),
        ("ℙ", "素数 / 概率 P", 0), ("ℍ", "四元数", 0), ("ℵ", "阿列夫 aleph", 0), ("𝔼", "期望 expectation", 0),
        ("ℒ", "拉普拉斯 Laplace 损失", 0), ("ℋ", "哈密顿量", 0), ("ℱ", "傅里叶 Fourier", 0),
    ]),
    ("分数", [
        ("½", "二分之一 half"), ("⅓", "三分之一"), ("⅔", "三分之二"), ("¼", "四分之一 quarter"), ("¾", "四分之三"),
        ("⅕", "五分之一"), ("⅖", "五分之二"), ("⅗", "五分之三"), ("⅘", "五分之四"), ("⅙", "六分之一"), ("⅚", "六分之五"),
        ("⅛", "八分之一"), ("⅜", "八分之三"), ("⅝", "八分之五"), ("⅞", "八分之七"), ("⅐", "七分之一"), ("⅑", "九分之一"), ("⅒", "十分之一"),
    ]),
    ("常用组合", [
        ("x²", "x平方 square"), ("xⁿ", "x的n次方 power"), ("xⁱ", "x的i次方"), ("xₙ", "x下标n"), ("aᵢ", "a下标i"),
        ("aᵢⱼ", "a下标ij"), ("e^{iπ}", "欧拉公式 euler"), ("10⁻³", "十的负三次方"), ("H₂O", "水"), ("CO₂", "二氧化碳"),
        ("cm⁻¹", "波数"), ("Δx", "增量 delta x"), ("∂f/∂x", "偏导 f对x"), ("∂²f/∂x²", "二阶偏导"), ("∇²", "拉普拉斯算子"),
        ("∇·", "散度 divergence"), ("∇×", "旋度 curl"), ("f(x)", "函数 function"), ("f′", "一阶导数 prime"), ("f″", "二阶导数"),
        ("dx/dt", "导数"), ("Aᵀ", "转置 transpose"), ("A⁻¹", "逆矩阵 inverse"), ("x̄", "均值 mean 平均"), ("σ²", "方差 variance"),
        ("∑_{i=1}^{n}", "求和 sum"), ("∫_0^∞", "定积分 integrate"), ("lim_{x→0}", "极限 limit"), ("√(x)", "根号 sqrt"),
        ("⌊x⌋", "向下取整 floor"), ("⌈x⌉", "向上取整 ceil"), ("‖x‖", "范数 norm"), ("⟨a,b⟩", "内积 inner product"),
        ("|x|", "绝对值 abs"), ("P(A|B)", "条件概率 probability"), ("E[X]", "期望 expectation"), ("O(n)", "大O 复杂度"),
        ("Ω(n)", "大Omega"), ("Θ(n)", "大Theta"), ("ℝⁿ", "n维实数空间"), ("∠", "角 angle"), ("⊥", "垂直 perpendicular"), ("∥", "平行 parallel"),
    ]),
    ("公式模板", [
        ("\\frac{}{}", "分数 frac 分式", 3), ("\\dfrac{}{}", "分数 dfrac", 6), ("\\sqrt{}", "根号 sqrt", 1),
        ("\\sqrt[{}]{}", "n次方根", 4), ("^{}", "上标", 1), ("_{}", "下标", 1), ("_{}^{}", "上下标", 4),
        ("\\sum_{}^{}", "求和 sum", 4), ("\\sum_{}^{}{}", "求和带项", 6), ("\\prod_{}^{}", "求积", 5),
        ("\\int_{}^{}", "定积分 int", 4), ("\\int_{}^{}\\,d{}", "定积分 dx", 9), ("\\lim_{}{}", "极限 limit", 3),
        ("\\mathbf{}", "粗体 bold", 1), ("\\mathrm{}", "正体 roman", 1), ("\\text{}", "文本 text", 1),
        ("\\left(\\right)", "自适应括号", 8), ("\\left[\\right]", "自适应方括号", 8), ("\\left\\{\\right\\}", "自适应花括号", 8),
        ("\\left|\\right|", "自适应绝对值", 7), ("\\overrightarrow{}", "向量箭头", 1), ("\\vec{}", "向量 vector", 1),
        ("\\hat{}", "帽子 hat", 1), ("\\bar{}", "平均 bar", 1), ("\\dot{}", "导数点 dot", 1), ("\\log_{}", "对数 log", 1),
        ("\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}", "矩阵 matrix", 0), ("\\begin{bmatrix}a&b\\\\c&d\\end{bmatrix}", "矩阵 bmatrix", 0),
        ("\\begin{cases}x,&x>0\\\\0,&\\text{else}\\end{cases}", "分段函数 cases", 0), ("\\begin{aligned}\\end{aligned}", "对齐环境", 7),
        ("\\partial", "偏导 partial", 0), ("\\nabla", "梯度 nabla", 0), ("\\infty", "无穷 infinity", 0), ("\\times", "乘 times", 0),
        ("\\cdot", "点乘 cdot", 0), ("\\le", "小于等于 le", 0), ("\\ge", "大于等于 ge", 0), ("\\neq", "不等于 neq", 0),
        ("\\approx", "约等于 approx", 0), ("\\in", "属于 in", 0), ("\\to", "箭头 to", 0), ("\\Rightarrow", "推出", 0), ("\\Leftrightarrow", "等价", 0),
        ("\\alpha", "alpha", 0), ("\\beta", "beta", 0), ("\\gamma", "gamma", 0), ("\\delta", "delta", 0), ("\\theta", "theta", 0),
        ("\\lambda", "lambda", 0), ("\\mu", "mu", 0), ("\\sigma", "sigma", 0), ("\\omega", "omega", 0), ("\\pi", "pi", 0),
    ]),
]

# 公式模板标签页的显示样例（渲染成图片给人看，点击时粘贴的是左边的 LaTeX 原文）
LATEX_SAMPLES = {
    "\\le": "a\\leq b", "\\ge": "a\\geq b", "\\neq": "a\\neq b", "\\approx": "a\\approx b", "\\times": "a\\times b",
    "\\cdot": "a\\cdot b", "\\in": "a\\in S", "\\to": "x\\to 0", "\\Rightarrow": "A\\Rightarrow B",
    "\\Leftrightarrow": "A\\Leftrightarrow B",
    "\\frac{}{}": "\\frac{a}{b}", "\\dfrac{}{}": "\\dfrac{a}{b}", "\\sqrt{}": "\\sqrt{x}", "\\sqrt[{}]{}": "\\sqrt[n]{x}",
    "^{}": "x^{a}", "_{}": "x_{i}", "_{}^{}": "x_{i}^{a}", "\\sum_{}^{}": "\\sum_{i=1}^{n}", "\\sum_{}^{}{}": "\\sum_{i=1}^{n}a_{i}",
    "\\prod_{}^{}": "\\prod_{i=1}^{n}", "\\int_{}^{}": "\\int_{a}^{b}", "\\int_{}^{}\\,d{}": "\\int_{a}^{b}f(x)\\,dx",
    "\\lim_{}{}": "\\lim_{x\\to 0}", "\\mathbf{}": "\\mathbf{x}", "\\mathrm{}": "\\mathrm{d}x", "\\text{}": "\\text{text}",
    "\\left(\\right)": "\\left(a+b\\right)", "\\left[\\right]": "\\left[a+b\\right]", "\\left\\{\\right\\}": "\\left\\{a\\right\\}",
    "\\left|\\right|": "\\left|x\\right|", "\\overrightarrow{}": "\\overrightarrow{ab}", "\\vec{}": "\\vec{a}", "\\hat{}": "\\hat{a}",
    "\\bar{}": "\\bar{x}", "\\dot{}": "\\dot{x}", "\\log_{}": "\\log_{a}x",
}
# 渲染不了的复杂环境用易读文字代替
LATEX_ALIASES = {
    "\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}": "( 矩阵 )", "\\begin{bmatrix}a&b\\\\c&d\\end{bmatrix}": "[ 矩阵 ]",
    "\\begin{cases}x,&x>0\\\\0,&\\text{else}\\end{cases}": "{ 分段函数",
    "\\begin{aligned}\\end{aligned}": "多行对齐",
}

def script_anchor(text):
    """上下标字符在按钮里靠上/靠下放，避免小号字符居中后看不出是上标还是下标。"""
    if len(text) != 1:
        return None
    cp = ord(text)
    if 0x2080 <= cp <= 0x209C or 0x1D62 <= cp <= 0x1D6A or cp in (0x2C7C,):
        return "s"
    if (0x2070 <= cp <= 0x207F or cp in (0xB2, 0xB3, 0xB9) or 0x02B0 <= cp <= 0x02FF
            or 0x1D2C <= cp <= 0x1D6A or 0x1D9B <= cp <= 0x1DBF):
        return "n"
    return None


# 柔雾瓷白按键配色：(顶部色, 底部色, 描边色, 悬停顶部, 悬停底部, 悬停描边)
GLASS_TONES = {
    "blue":   ((255, 255, 255), (246, 249, 254), (213, 223, 238),
               (238, 244, 255), (226, 236, 255), (147, 180, 253)),
    "nav":    ((248, 250, 253), (238, 243, 249), (210, 220, 235),
               (235, 241, 252), (223, 233, 248), (156, 178, 214)),
    "sakura": ((248, 247, 255), (236, 234, 255), (206, 202, 248),
               (238, 235, 255), (223, 219, 255), (148, 139, 245)),
    "accent": ((78, 125, 248),  (50, 96, 226),   (40, 82, 204),
               (92, 138, 252),  (62, 108, 236),  (50, 96, 226)),
    "violet": ((124, 106, 246), (92, 72, 228),   (76, 56, 208),
               (138, 121, 250), (106, 86, 238),  (92, 72, 228)),
    "pill":   ((255, 255, 255), (250, 252, 255), (210, 220, 236),
               (242, 246, 255), (234, 241, 255), (165, 190, 245)),
}
_glass_cache = {}


def glass_photo(w, h, tone="blue", hover=False, radius=8):
    """生成现代柔雾圆角按键底图（微渐变 + 顶部细腻高光边 + 轻量底影），按尺寸缓存。"""
    key = (w, h, tone, hover, radius)
    if key in _glass_cache:
        return _glass_cache[key]
    from PIL import Image, ImageDraw, ImageTk
    S = 4                                   # 4x 超采样抗锯齿
    W, H = max(4, w) * S, max(4, h) * S
    r = min(radius * S, W // 2, H // 2)
    t_top, t_bot, t_edge, h_top, h_bot, h_edge = GLASS_TONES[tone]
    top, bot, edge = (h_top, h_bot, h_edge) if hover else (t_top, t_bot, t_edge)

    mask = Image.new("L", (W, H), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, W - 1, H - 1), radius=r, fill=255)

    grad = Image.new("RGB", (1, H))
    for y in range(H):
        t = y / max(1, H - 1)
        grad.putpixel((0, y), tuple(int(a + (b - a) * t) for a, b in zip(top, bot)))
    img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    img.paste(grad.resize((W, H)), (0, 0), mask)

    d = ImageDraw.Draw(img)
    # 细腻顶部高光内边
    hi_alpha = 90 if tone in ("accent", "violet") else 190
    d.rounded_rectangle((S, S, W - 1 - S, H - 1 - S), radius=max(1, r - S),
                        outline=(255, 255, 255, hi_alpha), width=S)
    # 精致 1px 外描边
    d.rounded_rectangle((0, 0, W - 1, H - 1), radius=r, outline=edge + (235,), width=S)
    photo = ImageTk.PhotoImage(img.resize((max(4, w), max(4, h)), Image.LANCZOS))
    _glass_cache[key] = photo
    return photo


class Glass:
    """圆角柔雾按键：底图 + 居中文字（上下标字符按 anc 靠上/靠下）。对外模仿 Label 的常用接口。"""

    def __init__(self, parent, text, fg=None, font=None, tone="blue", anc=None, cursor="hand2",
                 width=None, height=None, radius=8):
        self.text, self.fg, self.font, self.anc = text, fg, font, anc
        self.tone, self.hover, self.radius = tone, False, radius
        self.base_fg = fg
        bg = parent.cget("bg")
        if width is None and font is not None:       # 未指定宽度时按文字实测，供 pack 放置的按钮用
            try:
                width = tkfont.Font(font=font).measure(text) + 20
            except Exception:
                width = 44
        self.w = tk.Canvas(parent, bg=bg, highlightthickness=0, bd=0, cursor=cursor,
                           width=width or 10, height=height or 10)
        self._img = None
        self.photo = None
        self.w.bind("<Configure>", lambda e: self._draw())

    def set_image(self, photo):
        """公式模板页：把渲染好的公式小图放在按键中央（取代文字）。"""
        self.photo = photo
        self._draw()

    def _draw(self):
        cw, h = self.w.winfo_width(), self.w.winfo_height()
        if cw < 6 or h < 6:
            return
        self._img = glass_photo(cw, h, self.tone, self.hover, self.radius)
        self.w.delete("all")
        self.w.create_image(0, 0, image=self._img, anchor="nw")
        if self.photo is not None:
            self.w.create_image(cw / 2, h / 2, image=self.photo)
            return
        y = h / 2 if not self.anc else h * (0.34 if self.anc == "n" else 0.70)
        self.w.create_text(cw / 2, y, text=self.text, font=self.font, fill=self.fg)

    def set_hover(self, on):
        if self.hover != on:
            self.hover = on
            self._draw()

    def set_tone(self, tone):
        if self.tone != tone:
            self.tone = tone
            self._draw()

    def configure(self, **kw):
        """兼容 Label 的 configure：text / fg / tone 直接生效。"""
        if "tone" in kw:
            self.tone = kw["tone"]
        if "bg" in kw:
            self.set_hover(kw["bg"] in (BTN_HOVER, SAKURA_HOVER, "#e0e4ff", ACCENT_HOVER))
        if "text" in kw:
            self.text = kw["text"]
        if "fg" in kw:
            self.fg = kw["fg"]
        self._draw()

    config = configure

    def __getattr__(self, name):
        if name.startswith("_") or name == "w":
            raise AttributeError(name)
        return getattr(self.w, name)


class PillTabs(tk.Frame):
    """现代胶囊标签栏：替代生硬的 ttk.Notebook，兼容 add / select / index('current') / <<NotebookTabChanged>>。"""

    def __init__(self, parent, scale=1.0, bg=None):
        super().__init__(parent, bg=bg or TAB_TRACK_BG, padx=3, pady=3)
        self.scale = scale
        self._tabs = []          # [(name, Glass)]
        self._current = 0
        self._callbacks = []

    def add(self, _child=None, text=""):
        idx = len(self._tabs)
        h = int(25 * self.scale)
        font = UF(8.5)
        w = max(int(36 * self.scale), tkfont.Font(font=font).measure(text) + int(16 * self.scale))
        btn = tk.Label(self, text=text, bg=TAB_TRACK_BG, fg=MUTED, font=font,
                       cursor="hand2", padx=int(8 * self.scale), pady=int(3 * self.scale))
        btn.pack(side="left", padx=1)
        btn.bind("<ButtonRelease-1>", lambda e, i=idx: self.select(i))
        btn.bind("<Enter>", lambda e, i=idx: self._hover(i, True))
        btn.bind("<Leave>", lambda e, i=idx: self._hover(i, False))
        self._tabs.append((text, btn))
        if idx == 0:
            self._paint()

    def _hover(self, idx, on):
        if idx == self._current:
            return
        _, btn = self._tabs[idx]
        btn.configure(bg="#dfe6f2" if on else TAB_TRACK_BG, fg=TEXT if on else MUTED)

    def _paint(self):
        for i, (_, btn) in enumerate(self._tabs):
            if i == self._current:
                btn.configure(bg=PANEL, fg=ACCENT, font=UF(8.5, bold=True))
            else:
                btn.configure(bg=TAB_TRACK_BG, fg=MUTED, font=UF(8.5))

    def select(self, idx):
        if not self._tabs:
            return
        idx = max(0, min(int(idx), len(self._tabs) - 1))
        changed = (idx != self._current)
        self._current = idx
        self._paint()
        if changed:
            for cb in self._callbacks:
                cb(None)

    def index(self, what):
        if what == "current":
            return self._current if self._tabs else -1
        return int(what)

    def bind(self, sequence=None, func=None, add=None):
        if sequence == "<<NotebookTabChanged>>" and func is not None:
            self._callbacks.append(func)
            return
        return super().bind(sequence, func, add)


# ----------------------------------------------------------------------------
# 数据持久化
# ----------------------------------------------------------------------------
DEFAULT_DATA = {"favorites": [], "custom": [], "auto_paste": True, "topmost": True, "shift_insert": False, "pos": None}


def load_data():
    try:
        with open(DATA_FILE, "r", encoding="utf-8") as f:
            d = json.load(f)
        out = dict(DEFAULT_DATA)
        out.update({k: v for k, v in d.items() if k in DEFAULT_DATA})
        return out
    except Exception:
        return dict(DEFAULT_DATA)


def save_data(d):
    try:
        os.makedirs(DATA_DIR, exist_ok=True)
        with open(DATA_FILE, "w", encoding="utf-8") as f:
            json.dump(d, f, ensure_ascii=False, indent=2)
    except Exception:
        pass


def log_error():
    try:
        os.makedirs(DATA_DIR, exist_ok=True)
        with open(LOG_FILE, "a", encoding="utf-8") as f:
            f.write(time.strftime("%Y-%m-%d %H:%M:%S\n") + traceback.format_exc() + "\n")
    except Exception:
        pass


# ----------------------------------------------------------------------------
# UI（晴空薄雾 · 柔雾瓷白主题）
# ----------------------------------------------------------------------------
BG = "#f5f7fb"            # 底色：晴空瓷白
TITLE_BG = "#ebf0fa"      # 标题栏：淡雾靛蓝
TITLE_TEXT = "#1e293b"    # 标题文字：深岩板蓝
PANEL = "#ffffff"         # 卡片 / 输入框纯白
BORDER = "#d8e1ef"        # 细腻边框
TAB_TRACK_BG = "#e8edf6"  # 标签栏轨道底色
BTN = "#ffffff"           # 普通按键
BTN_HOVER = "#eef4ff"
TEXT = "#1e293b"          # 主文字：深岩板色
MUTED = "#64748b"         # 次要文字：石板灰
ACCENT = "#3563e9"        # 主强调：晴空钴蓝
ACCENT_BG = "#3b6ef5"     # 实心强调按钮
ACCENT_HOVER = "#2a56d6"
ACCENT_TEXT = "#ffffff"
OK_GREEN = "#0f9d6e"      # 成功翡翠绿
WARN = "#d97706"          # 警告琥珀橙
SAKURA = "#6366f1"        # 结构强调：柔光靛紫
SAKURA_BG = "#eef0ff"
SAKURA_HOVER = "#e0e4ff"
SAKURA_TEXT = "#4338ca"
VIOLET = "#6d5dfc"        # 特色功能强调：星云紫
INK_ON_PINK = "#334155"
UI_FONT = "Microsoft YaHei UI"
SYM_FONT = "Cambria Math"
CODE_FONT = "Consolas"
AUTHOR = "GLM & AROPRA & Gemini"


def UF(size, bold=False):
    """界面字体：现代微软雅黑 UI，仅标题/强调项加粗。"""
    return (UI_FONT, int(round(size)), "bold" if bold else "normal")


COLS = 10
CELL_W, CELL_H = 62, 44


class App:
    def __init__(self, root, layout_out=None):
        self.root = root
        self.layout_out = layout_out
        self.prev_fg = user32.GetForegroundWindow()  # 面板出现之前用户正在用的窗口
        self.data = load_data()
        self.data["topmost"] = True                  # 每次启动默认强制置顶，点击「取消置顶」可切换状态
        self.last_target = None
        self.last_title = ""
        self.typing = False
        self.hot_down = False
        self.status_job = None
        self.hwnd = None
        self.editor = None
        self.latex_imgs = {}
        self.latex_queue = []
        self.cells = {}
        self.all_items = []
        for name, items in CATEGORIES:
            for t, l, *rest in items:
                self.all_items.append((t, l, rest[0] if rest else 0, name))
        root.withdraw()
        self._build()
        self._init_win32()
        self._place()
        root.deiconify()
        root.update_idletasks()
        self._apply_topmost()          # 窗口显示后再置顶，Tk 才不会把状态弄丢
        round_corners(self.hwnd)       # 四个圆角
        self.nb.select(1 if not self.data["favorites"] else 0)
        self._refresh()
        self._poll()
        self.debug = []
        if layout_out:
            root.after(600, self._dump_layout)
        root.after(150, self._restore_prev_focus)

    def _restore_prev_focus(self):
        """启动时不要抢走用户正在用的窗口的焦点。"""
        h = self.prev_fg
        if (h and h != self.hwnd and user32.IsWindow(h)
                and user32.GetForegroundWindow() == self.hwnd and is_valid_target(h)):
            self.last_target = h
            self.last_title = window_title(h)
            force_foreground(h)

    # ---------------- 布局 ----------------
    def _build(self):
        r = self.root
        r.title(APP_NAME)
        r.configure(bg=BG, highlightthickness=1, highlightbackground=BORDER)
        r.overrideredirect(True)
        self.scale = max(1.0, r.winfo_fpixels("1i") / 96.0)
        self.cw, self.ch = int(CELL_W * self.scale), int(CELL_H * self.scale)

        self.f_title = tk.Frame(r, bg=TITLE_BG, height=int(40 * self.scale))
        self.f_title.pack(fill="x")
        self.f_title.pack_propagate(False)
        self.lbl_mark = tk.Label(self.f_title, text="✦", bg=TITLE_BG, fg=ACCENT, font=UF(11, bold=True))
        self.lbl_mark.pack(side="left", padx=(12, 2), pady=6)
        self.lbl_title = tk.Label(self.f_title, text=APP_NAME, bg=TITLE_BG, fg=TITLE_TEXT, font=UF(10, bold=True))
        self.lbl_title.pack(side="left", padx=(2, 6), pady=6)
        self.lbl_hint = tk.Label(self.f_title, text="点击即粘贴", bg=TITLE_BG, fg=MUTED, font=UF(8))
        self.lbl_hint.pack(side="left", padx=2, pady=6)
        self.btn_close = self._title_btn("×", self._quit, padx=(2, 8))
        self.btn_min = self._title_btn("—", self._hide)
        self.btn_mode = self._title_btn("自动粘贴", self._toggle_mode)
        self.btn_top = self._title_btn("取消置顶", self._toggle_topmost)
        self.btn_editor = self._title_btn("✦ 编辑区", self.open_editor, tone="accent", fg=ACCENT_TEXT)
        for w in (self.f_title, self.lbl_mark, self.lbl_title, self.lbl_hint):
            w.bind("<Button-1>", self._drag_start)
            w.bind("<B1-Motion>", self._drag_move)
        tk.Frame(r, bg=BORDER, height=1).pack(fill="x")

        self.f_search = tk.Frame(r, bg=BG)
        self.f_search.pack(fill="x", padx=10, pady=(8, 5))
        self.search_box = tk.Frame(self.f_search, bg=PANEL, highlightthickness=1, highlightbackground=BORDER)
        self.search_box.pack(side="left", fill="x", expand=True)
        tk.Label(self.search_box, text="⌕", bg=PANEL, fg=MUTED, font=(UI_FONT, 11)).pack(side="left", padx=(8, 2))
        self.var_search = tk.StringVar()
        self.var_search.trace_add("write", lambda *a: self._refresh())
        self.search = tk.Entry(self.search_box, textvariable=self.var_search, bg=PANEL, fg=TEXT, insertbackground=ACCENT,
                               relief="flat", font=UF(9))
        self.search.pack(side="left", fill="x", expand=True, ipady=5, padx=(2, 4))
        self.search.bind("<Button-1>", lambda e: self._enter_typing(), add="+")
        self.search.bind("<Return>", lambda e: self._leave_typing())
        self.search.bind("<Escape>", lambda e: self._escape())
        self.btn_clear_search = tk.Label(self.search_box, text="×", bg=PANEL, fg=MUTED, font=UF(10), cursor="hand2", padx=6)
        self.btn_clear_search.bind("<ButtonRelease-1>", lambda e: self._escape())
        self.lbl_count = tk.Label(self.f_search, text="", bg=BG, fg=ACCENT, font=UF(8, bold=True))
        self.lbl_count.pack(side="right", padx=(8, 0))
        self.placeholder = tk.Label(self.search_box, text="搜索符号或模板：积分 / alpha / 箭头 …", bg=PANEL, fg="#94a3b8",
                                    font=UF(9), anchor="w", cursor="xterm")
        self.placeholder.place(x=28, y=0, relheight=1.0, relwidth=0.78)
        self.placeholder.bind("<Button-1>", lambda e: self._enter_typing())

        self.style = ttk.Style(r)
        self.style.theme_use("clam")
        self.nb = PillTabs(r, scale=self.scale)
        self.nb.pack(fill="x", padx=10, pady=(1, 5))
        self.tab_names = ["收藏"] + [c[0] for c in CATEGORIES] + ["自定义"]
        for n in self.tab_names:
            self.nb.add(None, text=n)
        self.nb.bind("<<NotebookTabChanged>>", lambda e: self._refresh())

        self.canvas = tk.Canvas(r, bg=BG, highlightthickness=0, bd=0)
        self.canvas.pack(fill="both", expand=True, padx=(8, 8))
        self.style.configure("Dark.Vertical.TScrollbar", background=ACCENT_BG, troughcolor=TAB_TRACK_BG, borderwidth=0,
                             arrowcolor=TEXT, lightcolor=ACCENT_BG, darkcolor=ACCENT_BG)
        self.vbar = ttk.Scrollbar(r, orient="vertical", command=self.canvas.yview, style="Dark.Vertical.TScrollbar")
        self.inner = tk.Frame(self.canvas, bg=BG)
        self._win = self.canvas.create_window((0, 0), window=self.inner, anchor="nw")
        self.inner.bind("<Configure>", lambda e: self.canvas.configure(scrollregion=self.canvas.bbox("all")))
        self.canvas.bind("<Configure>", lambda e: self.canvas.itemconfigure(self._win, width=e.width))
        r.bind_all("<MouseWheel>", self._wheel)

        tk.Frame(r, bg=BORDER, height=1).pack(fill="x", padx=10, pady=(4, 0))
        self.f_footer = tk.Frame(r, bg=BG)
        self.f_footer.pack(fill="x", padx=10, pady=(4, 7))
        self.var_status = tk.StringVar()
        self.lbl_status = tk.Label(self.f_footer, textvariable=self.var_status, bg=BG, fg=MUTED, anchor="w", font=UF(8))
        self.lbl_status.pack(side="left", fill="x", expand=True)
        self.lbl_status.bind("<Button-1>", self._drag_start)
        self.lbl_status.bind("<B1-Motion>", self._drag_move)
        self.lbl_author = tk.Label(self.f_footer, text=AUTHOR, bg=BG, fg="#94a3b8", font=UF(7.5))
        self.lbl_author.pack(side="right", padx=(8, 0))
        self._default_status()

    def _title_btn(self, text, cmd, tone="nav", fg=None, padx=(2, 3)):
        b = Glass(self.f_title, text, fg=fg or TEXT, font=UF(8.5, bold=(tone == "accent")),
                  tone=tone, radius=7, height=int(26 * self.scale))
        b.w.pack(side="right", padx=padx, pady=5, ipadx=3)
        b.bind("<ButtonRelease-1>", lambda e: cmd())
        b.bind("<Enter>", lambda e: b.set_hover(True))
        b.bind("<Leave>", lambda e: b.set_hover(False))
        return b

    def _wheel(self, e):
        if e.widget is not None and e.widget.winfo_toplevel() is not self.root:
            return                                  # 鼠标在别的窗口（如编辑区）里，不抢滚轮
        if self.inner.winfo_height() > self.canvas.winfo_height():
            self.canvas.yview_scroll(-1 if e.delta > 0 else 1, "units")

    def _drag_start(self, e):
        self._dx, self._dy = e.x, e.y

    def _drag_move(self, e):
        self.root.geometry(f"+{e.x_root - self._dx}+{e.y_root - self._dy}")

    # ---------------- Win32 窗口属性 ----------------
    def _init_win32(self):
        apply_icon(self.root)
        self.root.update_idletasks()
        self.hwnd = user32.GetAncestor(self.root.winfo_id(), GA_ROOT)
        # 为无边框窗口启用任务栏图标与最小化/还原支持
        ws = user32.GetWindowLongW(self.hwnd, GWL_STYLE)
        user32.SetWindowLongW(self.hwnd, GWL_STYLE, ws | WS_MINIMIZEBOX | WS_SYSMENU)
        self._set_noactivate(True)
        self._update_mode_labels()

    def _set_noactivate(self, on):
        style = user32.GetWindowLongW(self.hwnd, GWL_EXSTYLE)
        style = (style & ~WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW
        style = (style | WS_EX_NOACTIVATE) if on else (style & ~WS_EX_NOACTIVATE)
        user32.SetWindowLongW(self.hwnd, GWL_EXSTYLE, style)

    def _apply_topmost(self):
        """同步主面板、编辑区、函数图像窗口的置顶状态。
        置顶时主面板启用 WS_EX_NOACTIVATE（点击不抢焦点、全程悬浮）；
        取消置顶时关闭 WS_EX_NOACTIVATE，使其与编辑区/图像窗口完全一致地遵循 Windows 默认堆叠与激活规则。
        """
        on = bool(self.data["topmost"])
        self.hwnd = user32.GetAncestor(self.root.winfo_id(), GA_ROOT)
        self._set_noactivate(on)
        set_topmost(self.root, on)
        if not on:
            # 取消置顶瞬间让主面板成为正常前景窗口，这样下次点其他窗口只需点一次即可立即切上来
            force_foreground(self.hwnd)
        self.btn_top.configure(text="取消置顶" if on else "置顶", fg=ACCENT if on else MUTED)
        if getattr(self, "editor", None) is not None and self.editor.root.winfo_exists():
            self.editor.apply_topmost(on)
            for child in self.editor.root.winfo_children():
                if isinstance(child, tk.Toplevel) and child.winfo_exists():
                    set_topmost(child, on)

    def open_editor(self):
        if getattr(self, "editor", None) is None or not self.editor.root.winfo_exists():
            self.editor = Editor(self)
        else:
            self.editor.root.lift()
            self.editor.root.focus_force()

    def _toggle_topmost(self):
        self.data["topmost"] = not self.data["topmost"]
        self._apply_topmost()
        self._flash("已开启全程置顶" if self.data["topmost"] else "已取消置顶（按 Windows 默认窗口顺序堆叠）")

    def _update_mode_labels(self):
        self.btn_mode.configure(text="自动粘贴" if self.data["auto_paste"] else "仅复制",
                                fg=ACCENT if self.data["auto_paste"] else MUTED)

    def _toggle_mode(self):
        self.data["auto_paste"] = not self.data["auto_paste"]
        save_data(self.data)
        self._update_mode_labels()
        self._flash("点击符号后将自动粘贴到当前窗口" if self.data["auto_paste"] else "点击符号只复制到剪贴板，需手动 Ctrl+V")

    def _place(self):
        sw = self.root.winfo_screenwidth()
        sh = self.root.winfo_screenheight()
        w = int(24 + COLS * (self.cw + 4) + 12)
        self.root.minsize(w, 0)
        pos = self.data.get("pos")
        if isinstance(pos, list) and len(pos) == 2:
            x = max(0, min(int(pos[0]), max(0, sw - w - 8)))
            y = max(0, min(int(pos[1]), max(0, sh - 120)))
        else:
            x, y = max(0, int(sw - w - 40)), 60
        self.root.geometry(f"+{x}+{y}")

    # ---------------- 输入模式切换 ----------------
    def _enter_typing(self):
        if self.typing:
            return
        self.typing = True
        self.placeholder.place_forget()
        self.search_box.configure(highlightbackground=ACCENT)
        self._set_noactivate(False)
        force_foreground(self.hwnd)
        self.root.focus_force()
        self.search.focus_set()
        self.search.icursor("end")
        self._flash("输入关键字筛选，回车返回，Esc 清空并返回")

    def _leave_typing(self):
        if not self.typing:
            return
        self.typing = False
        self.search_box.configure(highlightbackground=BORDER)
        self._set_noactivate(bool(self.data["topmost"]))
        self._show_placeholder()
        self.root.focus_set()
        if self.data["topmost"] and self.last_target and user32.IsWindow(self.last_target):
            force_foreground(self.last_target)
        self._default_status()

    def _show_placeholder(self):
        if not self.var_search.get():
            self.placeholder.place(x=28, y=0, relheight=1.0, relwidth=0.78)

    def _escape(self):
        self.var_search.set("")
        self._leave_typing()

    # ---------------- 内容刷新 ----------------
    def _current_items(self):
        q = self.var_search.get().strip().lower()
        if q:
            res, seen = [], set()
            for t, l, b, c in self.all_items + [(t, l, b, "自定义") for t, l, b in self.data["custom"]]:
                if t not in seen and (q in t.lower() or q in l.lower()):
                    seen.add(t)
                    res.append((t, l, b, c))
            return res
        tab = self.tab_names[self.nb.index("current")]
        if tab == "收藏":
            lookup = {t: (l, b) for t, l, b, _ in self.all_items}
            return [(t, lookup.get(t, ("", 0))[0], lookup.get(t, ("", 0))[1], "收藏") for t in self.data["favorites"]]
        if tab == "自定义":
            return [(t, l, b, "自定义") for t, l, b in self.data["custom"]]
        for name, items in CATEGORIES:
            if name == tab:
                return [(t, l, rest[0] if rest else 0, name) for t, l, *rest in items]
        return []

    def _refresh(self):
        if not hasattr(self, "inner"):
            return
        self.cells = {}
        for w in self.inner.winfo_children():
            w.destroy()
        searching = bool(self.var_search.get().strip())
        if searching:
            self.placeholder.place_forget()
            self.btn_clear_search.pack(side="right", padx=(0, 4))
        else:
            self.btn_clear_search.pack_forget()
            if not self.typing:
                self._show_placeholder()
        items = self._current_items()
        tab = self.tab_names[self.nb.index("current")]
        self.lbl_count.configure(text=f"{len(items)} 项" if searching else "")
        idx = 0
        if tab == "自定义" and not searching:
            self._add_cell("+ 添加", "", self._add_custom, ui=True, accent=True, row=0, col=0)
            idx = 1
        if tab == "收藏" and not items and not searching:
            tk.Label(self.inner, text="还没有收藏。在其它标签里右键点击符号即可加入收藏。", bg=BG, fg=MUTED,
                     font=UF(9)).grid(row=0, column=0, columnspan=COLS, pady=30, padx=10)
        for t, l, b, c in items:
            self._add_cell(t, l, lambda it=(t, l, b, c): self._click(it), row=idx // COLS, col=idx % COLS, cat=c)
            idx += 1
        for c in range(COLS):
            self.inner.grid_columnconfigure(c, weight=1, uniform="cell")
        rows = max(1, (idx + COLS - 1) // COLS)
        self.canvas.configure(height=min(rows * (self.ch + 4), int(8.5 * (self.ch + 4))))
        if tab == "公式模板" and not searching:
            self._ensure_latex_images([t for t, *_ in items])
        self.root.update_idletasks()
        self.canvas.yview_moveto(0)

    def _add_cell(self, text, label, cmd, ui=False, accent=False, row=0, col=0, cat=""):
        cell = tk.Frame(self.inner, bg=BG, width=self.cw, height=self.ch)
        cell.pack_propagate(False)
        cell.grid(row=row, column=col, padx=2, pady=2)
        code = cat == "LaTeX" or "\\" in text
        if accent:
            font = UF(9, bold=True)
        elif code:
            font = (CODE_FONT, 7 if len(text) > 8 else 8)
        elif len(text) > 2:
            font = UF(8) if len(text) > 5 else UF(8.5)
        else:
            font = (SYM_FONT, 14)
        show = LATEX_ALIASES.get(text, text) if cat == "公式模板" else text
        anc = script_anchor(show)
        if anc:
            b = Glass(cell, show, ACCENT if accent else TEXT, (SYM_FONT, 15), tone="blue", anc=anc)
        else:
            b = Glass(cell, show, ACCENT if accent else TEXT, font, tone="blue")
        b.pack(fill="both", expand=True)
        b.bind("<ButtonRelease-1>", lambda e: cmd())
        b.bind("<Button-3>", lambda e: cmd() if accent else self._right_click(text, label))
        b.bind("<Enter>", lambda e: (b.set_hover(True), self.var_status.set(self._describe(text, label))))
        b.bind("<Leave>", lambda e: (b.set_hover(False), self._default_status()))
        self.cells[text] = b
        return b

    def _describe(self, text, label):
        if text in LATEX_SAMPLES:
            return f"{label}    →  粘贴: {text}"
        return f"{text}    {label}" if label else text

    def _ensure_latex_images(self, texts):
        """公式模板页：把 LaTeX 渲染成小图给人看，分批渲染避免卡顿。已缓存的图片立即贴回新格子。"""
        todo = []
        for t in texts:
            if t in self.latex_imgs:
                photo = self.latex_imgs[t]
                w = self.cells.get(t)
                if photo is not None and w is not None and w.winfo_exists():
                    w.set_image(photo)
            else:
                todo.append(t)
        was_empty = not self.latex_queue
        for t in todo:
            self.latex_imgs[t] = None          # 占位，避免重复排队
            if t not in self.latex_queue:
                self.latex_queue.append(t)
        if was_empty and self.latex_queue:
            self.root.after(30, self._render_latex_batch)

    def _render_latex_batch(self):
        from PIL import Image, ImageTk
        for _ in range(4):
            if not self.latex_queue:
                self._flash("公式模板已加载，点击即可粘贴对应 LaTeX", OK_GREEN)
                return
            t = self.latex_queue.pop(0)
            try:
                img = render_latex(LATEX_SAMPLES.get(t, t), color=(0.16, 0.22, 0.42), fontsize=13)
                max_w, max_h = self.cw - 12, self.ch - 12
                sc = min(1.0, max_w / img.width, max_h / img.height)
                if sc < 1.0:
                    img = img.resize((max(1, int(img.width * sc)), max(1, int(img.height * sc))), Image.LANCZOS)
                photo = ImageTk.PhotoImage(img)
                self.latex_imgs[t] = photo
                w = self.cells.get(t)
                if w is not None and w.winfo_exists():
                    w.set_image(photo)
            except Exception:
                self.latex_imgs[t] = None
        if self.latex_queue:
            self.root.after(30, self._render_latex_batch)

    def _right_click(self, text, label):
        tab = self.tab_names[self.nb.index("current")]
        if tab == "自定义":
            self.data["custom"] = [c for c in self.data["custom"] if c[0] != text]
            save_data(self.data)
            self._flash(f"已删除自定义: {text}")
            self._refresh()
        elif tab == "收藏":
            self.data["favorites"] = [f for f in self.data["favorites"] if f != text]
            save_data(self.data)
            self._flash(f"已移出收藏: {text}")
            self._refresh()
        elif text in self.data["favorites"]:
            self._flash(f"已在收藏中: {text}")
        else:
            self.data["favorites"].append(text)
            save_data(self.data)
            self._flash(f"已加入收藏: {text}")

    # ---------------- 点击 -> 粘贴 ----------------
    def _click(self, item):
        text, label, back, _ = item
        dbg = [f"fg0={user32.GetForegroundWindow()}"]
        self._leave_typing()
        if not set_clipboard_text(text):
            self._flash("剪贴板被占用，写入失败，请重试", WARN)
            return
        target = self.last_target
        dbg.append(f"target={target}")
        if not self.data["auto_paste"] or not target or not user32.IsWindow(target):
            self._flash(f"已复制: {text}   (切换到目标窗口按 Ctrl+V)")
            return
        if user32.GetForegroundWindow() != target:
            force_foreground(target)
            time.sleep(0.15)
        dbg.append(f"fg1={user32.GetForegroundWindow()} err={ctypes.get_last_error()}")
        self.debug = dbg
        if user32.GetForegroundWindow() != target:
            self._flash(f"无法切换到目标窗口，已复制: {text}，请手动 Ctrl+V", WARN)
            return
        send_paste(bool(self.data.get("shift_insert")))
        if back:
            send_left(back)
        self._flash(f"已粘贴到「{self.last_title[:30]}」: {text}", OK_GREEN)

    # ---------------- 自定义 ----------------
    def _add_custom(self):
        dlg = tk.Toplevel(self.root)
        dlg.title(f"{APP_NAME} · 添加自定义片段")
        dlg.configure(bg=BG)
        dlg.grab_set()
        x = self.root.winfo_rootx() + 60
        y = self.root.winfo_rooty() + 50
        dlg.geometry(f"+{x}+{y}")
        apply_icon(dlg)
        tint_caption(dlg)
        f = tk.Frame(dlg, bg=BG)
        f.pack(fill="both", expand=True, padx=16, pady=12)
        tk.Label(f, text="片段内容", bg=BG, fg=TEXT, font=UF(9)).pack(anchor="w")
        e1 = tk.Entry(f, bg=PANEL, fg=TEXT, insertbackground=ACCENT, relief="flat",
                      highlightthickness=1, highlightbackground=BORDER, highlightcolor=ACCENT,
                      font=(CODE_FONT, 10), width=44)
        e1.pack(fill="x", ipady=5, pady=(4, 10))
        tk.Label(f, text="说明 / 搜索关键字（可空）", bg=BG, fg=TEXT, font=UF(9)).pack(anchor="w")
        e2 = tk.Entry(f, bg=PANEL, fg=TEXT, insertbackground=ACCENT, relief="flat",
                      highlightthickness=1, highlightbackground=BORDER, highlightcolor=ACCENT,
                      font=UF(9), width=44)
        e2.pack(fill="x", ipady=5, pady=(4, 10))
        tk.Label(f, text="提示：内容里若含有 {}，粘贴后光标会自动移到 {} 内。", bg=BG, fg=MUTED, font=UF(8)).pack(anchor="w")

        def save(*_):
            t = e1.get()
            if t.strip():
                back = len(t) - t.index("{}") - 1 if "{}" in t else 0
                self.data["custom"].append([t, e2.get().strip(), back])
                save_data(self.data)
                self.nb.select(len(self.tab_names) - 1)
                self._refresh()
                self._flash(f"已添加自定义: {t}", OK_GREEN)
            dlg.destroy()

        bf = tk.Frame(f, bg=BG)
        bf.pack(fill="x", pady=(10, 0))
        bok = Glass(bf, "保存", ACCENT_TEXT, UF(9, bold=True), tone="accent", radius=7, height=int(28 * self.scale))
        bok.pack(side="right", ipadx=16)
        bok.bind("<ButtonRelease-1>", save)
        bok.bind("<Enter>", lambda e: bok.set_hover(True))
        bok.bind("<Leave>", lambda e: bok.set_hover(False))
        bcancel = Glass(bf, "取消", MUTED, UF(9), tone="nav", radius=7, height=int(28 * self.scale))
        bcancel.pack(side="right", padx=6, ipadx=16)
        bcancel.bind("<ButtonRelease-1>", lambda e: dlg.destroy())
        bcancel.bind("<Enter>", lambda e: bcancel.set_hover(True))
        bcancel.bind("<Leave>", lambda e: bcancel.set_hover(False))
        dlg.bind("<Return>", save)
        dlg.bind("<Escape>", lambda e: dlg.destroy())
        set_topmost(dlg, bool(self.data["topmost"]))
        force_foreground(user32.GetAncestor(dlg.winfo_id(), GA_ROOT))
        e1.focus_set()

    # ---------------- 状态栏 ----------------
    def _default_status(self):
        self.var_status.set("点击符号即可粘贴到当前窗口 · 右键加入收藏 · Ctrl+Alt+K 显示/隐藏")

    def _flash(self, msg, color=None):
        self.var_status.set(msg)
        self.lbl_status.configure(fg=color or ACCENT)
        if self.status_job:
            self.root.after_cancel(self.status_job)
        self.status_job = self.root.after(2500, self._reset_status)

    def _reset_status(self):
        self.lbl_status.configure(fg=MUTED)
        self._default_status()

    # ---------------- 轮询：记录目标窗口 + 热键 ----------------
    def _poll(self):
        try:
            fg = user32.GetForegroundWindow()
            pid = wintypes.DWORD(0)
            if fg:
                user32.GetWindowThreadProcessId(fg, ctypes.byref(pid))
            if fg and pid.value != os.getpid() and is_valid_target(fg):
                self.last_target = fg
                self.last_title = window_title(fg)
            pressed = all(user32.GetAsyncKeyState(vk) & 0x8000 for vk in HOTKEY_VKS)
            if pressed and not self.hot_down:
                self._toggle_visibility()
            self.hot_down = pressed
        finally:
            self.root.after(80, self._poll)

    def _toggle_visibility(self):
        if user32.IsIconic(self.hwnd) or self.root.state() in ("withdrawn", "iconic"):
            self.root.deiconify()
            user32.ShowWindow(self.hwnd, SW_RESTORE)
            self._apply_topmost()
            self._enter_typing()
        else:
            self._hide()

    def _hide(self):
        self.var_search.set("")
        self.typing = False
        self._set_noactivate(bool(self.data["topmost"]))
        self._save_pos()
        user32.ShowWindow(self.hwnd, SW_MINIMIZE)
        if self.last_target and user32.IsWindow(self.last_target):
            force_foreground(self.last_target)

    def _save_pos(self):
        if self.hwnd and user32.IsIconic(self.hwnd):
            return
        x, y = self.root.winfo_x(), self.root.winfo_y()
        if x > -10000 and y > -10000:
            self.data["pos"] = [x, y]
            save_data(self.data)

    def _dump_layout(self):
        """--dump-layout 用：输出窗口与按钮的屏幕坐标，供自动化测试点击。"""
        try:
            pts = {}
            for text, w in list(self.cells.items()):
                if not w.winfo_exists():
                    continue
                pts[text] = [w.winfo_rootx() + w.winfo_width() // 2, w.winfo_rooty() + w.winfo_height() // 2]
            info = {"hwnd": self.hwnd, "cells": pts, "status": self.var_status.get(),
                    "exstyle": user32.GetWindowLongW(self.hwnd, GWL_EXSTYLE),
                    "geom": [self.root.winfo_x(), self.root.winfo_y(), self.root.winfo_width(), self.root.winfo_height()],
                    "screen": [self.root.winfo_screenwidth(), self.root.winfo_screenheight()],
                    "scale": self.scale, "dpi": self.root.winfo_fpixels("1i"), "debug": self.debug, "last_target": self.last_target,
                    "ed_text": self._ed_text_for_dump(), "ed_cursor": self._ed_cursor_for_dump(),
                    "ed_status": (self.editor.var_status.get() if getattr(self, "editor", None) is not None and self.editor.root.winfo_exists() else ""), "fg_now": user32.GetForegroundWindow(), "self_pid": os.getpid()}
            if self.layout_out:
                self.root.after(500, self._dump_layout)
            with open(self.layout_out, "w", encoding="utf-8") as f:
                json.dump(info, f, ensure_ascii=False)
        except Exception:
            log_error()

    def _ed_text_for_dump(self):
        ed = getattr(self, "editor", None)
        return container_to_latex(ed.model) if ed is not None and ed.root.winfo_exists() else None

    def _ed_cursor_for_dump(self):
        ed = getattr(self, "editor", None)
        if ed is None or not ed.root.winfo_exists():
            return None
        return [ed._leaf_index(), ed.cur[2]]

    def _quit(self):
        self._save_pos()
        self.root.destroy()


# ----------------------------------------------------------------------------
# 编辑区（所见即所得）：公式是一棵"盒子"树，直接在白纸上点空位打字、套结构；
# 导出时才生成 LaTeX。每个空位是一个单行小输入框。
# ----------------------------------------------------------------------------
SLOT_FONT = "Cambria"
BASE_SIZE = 18
SMALL_SIZE = 13
PAPER_BG = "#ffffff"
INK = "#1e293b"
CURSOR_COLOR = "#3563e9"
SELECT_COLOR = "#dbeafe"
PH_COLOR = "#94a3b8"

UNICODE_TO_LATEX = {
    "α": r"\alpha", "β": r"\beta", "γ": r"\gamma", "δ": r"\delta", "ε": r"\epsilon", "ϵ": r"\varepsilon",
    "ζ": r"\zeta", "η": r"\eta", "θ": r"\theta", "ϑ": r"\vartheta", "ι": r"\iota", "κ": r"\kappa",
    "λ": r"\lambda", "μ": r"\mu", "ν": r"\nu", "ξ": r"\xi", "π": r"\pi", "ρ": r"\rho", "σ": r"\sigma",
    "τ": r"\tau", "υ": r"\upsilon", "φ": r"\phi", "ϕ": r"\varphi", "χ": r"\chi", "ψ": r"\psi", "ω": r"\omega",
    "Γ": r"\Gamma", "Δ": r"\Delta", "Θ": r"\Theta", "Λ": r"\Lambda", "Ξ": r"\Xi", "Π": r"\Pi", "Σ": r"\Sigma",
    "Φ": r"\Phi", "Ψ": r"\Psi", "Ω": r"\Omega", "∆": r"\Delta",
    "×": r"\times", "÷": r"\div", "±": r"\pm", "∓": r"\mp", "≠": r"\neq", "≈": r"\approx", "≡": r"\equiv",
    "≤": r"\le", "≥": r"\ge", "≪": r"\ll", "≫": r"\gg", "∝": r"\propto", "∼": r"\sim", "≃": r"\simeq",
    "≅": r"\cong", "√": r"\surd", "∛": r"\sqrt[3]", "∞": r"\infty", "∑": r"\sum", "∏": r"\prod",
    "∫": r"\int", "∮": r"\oint", "∬": r"\iint", "∂": r"\partial", "∇": r"\nabla", "°": r"^{\circ}",
    "·": r"\cdot", "∘": r"\circ", "⊗": r"\otimes", "⊕": r"\oplus", "∅": r"\emptyset", "∈": r"\in",
    "∉": r"\notin", "∋": r"\ni", "⊂": r"\subset", "⊃": r"\supset", "⊆": r"\subseteq", "⊇": r"\supseteq",
    "∪": r"\cup", "∩": r"\cap", "∖": r"\setminus", "ℝ": r"\mathbb{R}", "ℂ": r"\mathbb{C}",
    "ℕ": r"\mathbb{N}", "ℤ": r"\mathbb{Z}", "ℚ": r"\mathbb{Q}", "ℙ": r"\mathbb{P}", "ℍ": r"\mathbb{H}",
    "ℵ": r"\aleph", "→": r"\to", "←": r"\leftarrow", "↑": r"\uparrow", "↓": r"\downarrow", "↔": r"\leftrightarrow",
    "⇒": r"\Rightarrow", "⇐": r"\Leftarrow", "⇔": r"\Leftrightarrow", "⟶": r"\longrightarrow", "⟹": r"\Longrightarrow",
    "⟺": r"\Longleftrightarrow", "↦": r"\mapsto", "↗": r"\nearrow", "↘": r"\searrow", "⇀": r"\rightharpoonup",
    "¬": r"\neg", "∧": r"\wedge", "∨": r"\vee", "⊙": r"\odot", "⊤": r"\top", "⊥": r"\perp", "⊢": r"\vdash",
    "⊨": r"\models", "∀": r"\forall", "∃": r"\exists", "∄": r"\nexists", "∴": r"\therefore", "∵": r"\because",
    "≔": r"\coloneqq", "†": r"\dagger", "∥": r"\parallel", "⟨": r"\langle", "⟩": r"\rangle", "⌊": r"\lfloor",
    "⌋": r"\rfloor", "⌈": r"\lceil", "⌉": r"\rceil", "∠": r"\angle", "′": r"'", "″": r"''",
    "½": r"\frac{1}{2}", "⅓": r"\frac{1}{3}", "⅔": r"\frac{2}{3}", "¼": r"\frac{1}{4}", "¾": r"\frac{3}{4}",
    "⅕": r"\frac{1}{5}", "⅖": r"\frac{2}{5}", "⅗": r"\frac{3}{5}", "⅘": r"\frac{4}{5}", "⅙": r"\frac{1}{6}",
    "⅚": r"\frac{5}{6}", "⅛": r"\frac{1}{8}", "⅜": r"\frac{3}{8}", "⅝": r"\frac{5}{8}", "⅞": r"\frac{7}{8}",
    "℃": r"^{\circ}\mathrm{C}", "−": "-"
}
for _i, _c in enumerate("⁰¹²³⁴⁵⁶⁷⁸⁹"):
    UNICODE_TO_LATEX[_c] = "^{%d}" % _i
for _c, _n in (("⁺", "+"), ("⁻", "-"), ("⁼", "="), ("⁽", "("), ("⁾", ")"), ("ⁿ", "n"), ("ⁱ", "i")):
    UNICODE_TO_LATEX[_c] = "^{%s}" % _n
for _i, _c in enumerate("₀₁₂₃₄₅₆₇₈₉"):
    UNICODE_TO_LATEX[_c] = "_{%d}" % _i
for _c, _n in (("₊", "+"), ("₋", "-"), ("₌", "="), ("₍", "("), ("₎", ")")):
    UNICODE_TO_LATEX[_c] = "_{%s}" % _n
for _c in "ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ":
    UNICODE_TO_LATEX[_c] = "_{%s}" % _c.translate(str.maketrans("ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ", "aehijklmnoprstuvx"))
for _c, _n in (("ᵀ", "T"), ("ᵃ", "a"), ("ᵇ", "b"), ("ᶜ", "c"), ("ᵈ", "d"), ("ᵉ", "e"), ("ᶠ", "f"), ("ᵍ", "g"),
               ("ʰ", "h"), ("ʲ", "j"), ("ᵏ", "k"), ("ˡ", "l"), ("ᵐ", "m"), ("ᵒ", "o"), ("ᵖ", "p"), ("ʳ", "r"),
               ("ˢ", "s"), ("ᵗ", "t"), ("ᵘ", "u"), ("ᵛ", "v"), ("ʷ", "w"), ("ˣ", "x"), ("ʸ", "y"), ("ᶻ", "z")):
    UNICODE_TO_LATEX[_c] = "^{%s}" % _n


def text_to_latex(s):
    return "".join(UNICODE_TO_LATEX.get(ch, ch) for ch in s)


def _new_node(kind, content=None):
    """新建结构节点。content 是被包住的容器（选中文字或左边那个字符/结构）。"""
    body = list(content) if content else [""]
    if any(not isinstance(s, str) for s in body):
        body = [""] + body + [""]
    if kind == "frac":
        return {"t": "frac", "num": body, "den": [""]}
    if kind == "sqrt":
        return {"t": "sqrt", "body": body}
    if kind in ("sup", "sub", "subsup"):
        return {"t": kind, "base": body, "sup": [""] if kind != "sub" else None,
                "sub": [""] if kind != "sup" else None}
    if kind in ("int", "sum", "prod"):
        return {"t": kind, "lo": [""], "hi": [""], "body": body}
    if kind == "lim":
        return {"t": "lim", "sub": [""], "body": body}
    if kind == "log":
        return {"t": "func", "name": "log", "base": [""], "arg": body}
    if kind in FUNC_LATEX:
        return {"t": "func", "name": kind, "base": None, "arg": body}
    if kind == "paren":
        return {"t": "paren", "l": "(", "r": ")", "body": body}
    if kind == "abs":
        return {"t": "paren", "l": "|", "r": "|", "body": body}
    raise ValueError(kind)


def _new_matrix(rows, cols, env="bmatrix"):
    """新建 rows×cols 矩阵节点，格子键名为 c{r}_{c}。"""
    br = {"bmatrix": ("[", "]"), "pmatrix": ("(", ")"), "vmatrix": ("|", "|"), "Bmatrix": ("{", "}")}[env]
    node = {"t": "matrix", "rows": rows, "cols": cols, "env": env, "l": br[0], "r": br[1]}
    for r in range(rows):
        for c in range(cols):
            node[f"c{r}_{c}"] = [""]
    return node


def node_to_latex(n):
    t = n["t"]
    if t == "frac":
        return r"\frac{%s}{%s}" % (container_to_latex(n["num"]), container_to_latex(n["den"]))
    if t == "sqrt":
        return r"\sqrt{%s}" % container_to_latex(n["body"])
    if t in ("sup", "sub", "subsup"):
        s = container_to_latex(n["base"])
        if n.get("sub") is not None:
            sub = container_to_latex(n["sub"])
            if sub:
                s += "_{%s}" % sub
        if n.get("sup") is not None:
            sup = container_to_latex(n["sup"])
            if sup:
                s += "^{%s}" % sup
        return s
    if t in ("int", "sum", "prod"):
        sym = {"int": r"\int", "sum": r"\sum", "prod": r"\prod"}[t]
        lo, hi = container_to_latex(n["lo"]), container_to_latex(n["hi"])
        s = sym
        if lo:
            s += "_{%s}" % lo
        if hi:
            s += "^{%s}" % hi
        body = container_to_latex(n["body"]) if n.get("body") is not None else ""
        return s + (r"\," + body if body else "")
    if t == "lim":
        sub = container_to_latex(n["sub"])
        body = container_to_latex(n["body"]) if n.get("body") is not None else ""
        s = r"\lim" + (("_{%s}" % sub) if sub else "")
        return s + (r"\," + body if body else "")
    if t == "matrix":
        rows_s = []
        for r in range(n["rows"]):
            row_s = " & ".join(container_to_latex(n[f"c{r}_{c}"]) for c in range(n["cols"]))
            rows_s.append(row_s)
        return r"\begin{%s}%s\end{%s}" % (n["env"], r" \\ ".join(rows_s), n["env"])
    if t == "func":
        s = FUNC_LATEX[n["name"]]
        if n.get("base") is not None:
            b = container_to_latex(n["base"])
            if b:
                s += "_{%s}" % b
        return s + r"\left(%s\right)" % container_to_latex(n["arg"])
    if t == "paren":
        left = {"(": r"\left(", "[": r"\left[", "|": r"\left|", "{": r"\left\{"}[n["l"]]
        right = {")": r"\right)", "]": r"\right]", "|": r"\right|", "}": r"\right\}"}[n["r"]]
        return left + container_to_latex(n["body"]) + right
    return ""


def container_to_latex(cont):
    return "".join(text_to_latex(s) if isinstance(s, str) else node_to_latex(s) for s in cont)


# ----------------------------------------------------------------------------
# 公式 → Python 表达式（用于判断一元函数并绘图）
# ----------------------------------------------------------------------------
class ExprError(Exception):
    """公式无法当作一元函数绘图时抛出，消息直接给用户看。"""


_PY_SUP = {"⁰": "0", "¹": "1", "²": "2", "³": "3", "⁴": "4", "⁵": "5", "⁶": "6", "⁷": "7", "⁸": "8", "⁹": "9",
           "⁻": "-", "⁺": "+", "ⁿ": "n", "ⁱ": "i"}
_PY_SUB = {"₀": "0", "₁": "1", "₂": "2", "₃": "3", "₄": "4", "₅": "5", "₆": "6", "₇": "7", "₈": "8", "₉": "9",
           "ₙ": "n", "ᵢ": "i", "ⱼ": "j", "ₖ": "k", "ₘ": "m", "ₓ": "x", "ₐ": "a", "ₑ": "e", "ₒ": "o",
           "ₚ": "p", "ₛ": "s", "ₜ": "t", "ᵤ": "u", "ᵥ": "v", "ᵦ": "beta", "ᵨ": "gamma", "ᵩ": "phi", "ᵪ": "chi"}
_PY_TEXT = {"×": "*", "⋅": "*", "·": "*", "∙": "*", "÷": "/", "−": "-", "–": "-", "—": "-", "^": "**",
            "[": "(", "]": ")", "{": "(", "}": ")", "π": "pi", "√": "sqrt", "∛": "cbrt", "∞": None, "≠": None, "≤": None,
            "≥": None, "±": None, "∓": None, "∝": None, "≈": None, "≡": None}
_PY_FUNC = {"sqrt": "sqrt", "cbrt": "cbrt", "abs": "abs", "sin": "sin", "cos": "cos", "tan": "tan",
            "cot": "cot", "sec": "sec", "csc": "csc", "arcsin": "asin", "arccos": "acos", "arctan": "atan",
            "sinh": "sinh", "cosh": "cosh", "tanh": "tanh", "ln": "ln", "log": "log10", "log10": "log10",
            "log2": "log2", "exp": "exp", "floor": "floor", "ceil": "ceil", "sign": "sign"}
_PY_TOKEN = re.compile(r"[A-Za-z_α-ωΑ-Ω][A-Za-z_0-9α-ωΑ-Ω]*|\d+\.?\d*|\*\*|[+\-*/(),=]")


def _py_text(s):
    """一段纯文字 → Python 片段：上标→**( )，下标并入变量名，运算符转写，不认识的符号报错。"""
    out, i = [], 0
    while i < len(s):
        ch = s[i]
        if ch in _PY_SUP:
            j = i
            while j < len(s) and s[j] in _PY_SUP:
                j += 1
            out.append("**(" + "".join(_PY_SUP[c] for c in s[i:j]) + ")")
            i = j
            continue
        if ch in _PY_SUB:
            j = i
            while j < len(s) and s[j] in _PY_SUB:
                j += 1
            out.append("_" + "".join(_PY_SUB[c] for c in s[i:j]))
            i = j
            continue
        if ch in _PY_TEXT:
            if _PY_TEXT[ch] is None:
                raise ExprError("式子里含有「%s」，不是函数表达式" % ch)
            if ch in ("√", "∛"):
                fn = _PY_TEXT[ch]
                nxt = i + 1
                while nxt < len(s) and s[nxt].isspace():
                    nxt += 1
                if nxt < len(s) and s[nxt] == "(":
                    out.append(fn)
                elif nxt < len(s):
                    m_tok = re.match(r"\d+\.?\d*|[A-Za-z_α-ωΑ-Ω]", s[nxt:])
                    if m_tok:
                        tok = m_tok.group(0)
                        out.append("%s(%s)" % (fn, "pi" if tok == "π" else tok))
                        i = nxt + m_tok.end()
                        continue
                    out.append(fn)
                else:
                    out.append(fn)
            else:
                out.append(_PY_TEXT[ch])
                if ch == "π" and i + 1 < len(s) and (s[i + 1].isalnum() or s[i + 1] in "αβγδεζηθικλμνξπρστυφχψω"):
                    out.append("*")          # πx → pi*x，别让 pi 和后面的字母粘成一个名字
        elif ch.isspace():
            pass
        elif ch.isalpha() or ch.isdigit() or ch in "_.,+-*/()=":
            out.append(ch)
        else:
            raise ExprError("无法识别的符号「%s」，不能生成图像" % ch)
        i += 1
    return "".join(out)


def _py_implicit_mul(code):
    """补上省略的乘号：2x → 2*x，x(x+1) → x*(x+1)，)( → )*( ；函数名后紧跟括号除外。"""
    toks = _PY_TOKEN.findall(code)
    if "".join(toks) != code:
        raise ExprError("无法解析的表达式「%s」" % code)
    ops = {"+", "-", "*", "/", "**", ",", "(", ")"}
    out = []
    for t in toks:
        if out:
            p = out[-1]
            p_val = p not in {"+", "-", "*", "/", "**", ",", "(", "="}      # 左边是一个值
            t_val = t not in {"+", "-", "*", "/", "**", ",", ")", "="}       # 右边开始一个值
            if p_val and t_val and not (p in _PY_FUNC and t == "("):
                out.append("*")
        out.append(t)
    return "".join(out)


def _py_flat(cont):
    """容器里全是文字时返回拼起来的字符串，否则 None。"""
    if all(isinstance(s, str) for s in cont):
        return "".join(cont)
    return None


def _py_cont(cont):
    return "".join(_py_text(s) if isinstance(s, str) else _py_node(s) for s in cont)


def _py_node(n):
    t = n["t"]
    if t == "frac":
        return "((%s)/(%s))" % (_py_cont(n["num"]), _py_cont(n["den"]))
    if t == "sqrt":
        return "sqrt(%s)" % _py_cont(n["body"])
    if t in ("sup", "sub", "subsup"):
        base_items = n["base"]
        has_sub = n.get("sub") is not None and not _is_ph(n["sub"])
        has_sup = n.get("sup") is not None and not _is_ph(n["sup"])
        if has_sub:
            sub = _py_flat(n["sub"])
            # 带下标的量：底必须是单个名字，合并成 x_1 这样的独立变量
            if not sub or len(base_items) != 1 or not isinstance(base_items[0], str) or not base_items[0].isidentifier():
                raise ExprError("带下标的量太复杂，不能生成图像")
            base = "%s_%s" % (base_items[0], sub)
        else:
            base = _py_cont(base_items)
        if has_sup:
            base = "((%s)**(%s))" % (base, _py_cont(n["sup"]))
        return base
    if t in ("int", "sum", "prod"):
        raise ExprError("式子含有积分 / 求和 / 求积符号，不能直接生成图像")
    if t == "lim":
        raise ExprError("式子含有极限符号，不能直接生成图像")
    if t == "matrix":
        raise ExprError("式子含有矩阵，不能生成一元函数图像")
    if t == "func":
        fn = _PY_FUNC.get(n["name"])
        if fn is None:
            raise ExprError("函数 %s 暂不支持绘图" % n["name"])
        arg = _py_cont(n["arg"])
        has_base = n.get("base") is not None and not _is_ph(n["base"])
        if has_base:
            if n["name"] != "log":
                raise ExprError("函数 %s 不应带底数" % n["name"])
            return "(ln(%s)/ln(%s))" % (arg, _py_cont(n["base"]))
        return "%s(%s)" % (fn, arg)
    if t == "paren":
        body = _py_cont(n["body"])
        return "abs(%s)" % body if n["l"] == "|" else "(%s)" % body
    raise ExprError("无法生成图像")


PY_CONSTS = {"pi", "e", "abs", "cbrt", "asin", "acos", "atan", "cot", "sec", "csc",
             "ln", "log", "log10", "log2", "floor", "ceil", "sign"} | set(_PY_FUNC.values())


def formula_to_py(cont):
    """把编辑区的公式树翻译成 Python 表达式；返回 (表达式, 自由变量列表)。"""
    import ast
    if count_placeholders(cont):
        raise ExprError("还有空位没填，先补全再生成图像")
    if not container_to_latex(cont).strip():
        raise ExprError("公式是空的")
    code = _py_implicit_mul(_py_cont(cont))

    def free_vars(expr):
        try:
            tree = ast.parse(expr, mode="eval")
        except SyntaxError:
            raise ExprError("这不是一个有效的函数表达式：%s" % expr)
        return {nd.id for nd in ast.walk(tree) if isinstance(nd, ast.Name)} - PY_CONSTS

    # 等式 y = f(x)：左边是因变量（y、f(x) 等），右边才是要画的函数
    parts, depth, cur = [], 0, []
    for ch in code:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "=" and depth == 0:
            parts.append("".join(cur)); cur = []
        else:
            cur.append(ch)
    parts.append("".join(cur))
    if len(parts) == 2 and not parts[1].strip("=") and parts[1] == "":
        raise ExprError("等号右边是空的")
    if len(parts) == 2 and all(parts):
        lhs, rhs = parts
        nl, nr = free_vars(lhs), free_vars(rhs)
        dep = nl - nr
        if len(dep) == 1:                       # 左边只多出一个名字：它就是因变量
            return rhs, sorted(nr), dep.pop()
        if not dep:                             # 两边都含未知数：画 lhs - rhs = 0
            return "((%s)-(%s))" % (lhs, rhs), sorted(nl | nr), None
        raise ExprError("等号左边含有多个未知数（%s），不是函数" % "、".join(sorted(dep)))
    if len(parts) > 2:
        raise ExprError("式子里有多个等号，不是函数")
    return code, sorted(free_vars(code)), None


def _is_ph(cont):
    """整个容器只是一个空串 = 还没填的空位。"""
    return len(cont) == 1 and cont[0] == ""


def node_keys(node):
    """返回结构节点的全部子容器键名（按光标遍历顺序）。"""
    if node["t"] == "matrix":
        return tuple(f"c{r}_{c}" for r in range(node["rows"]) for c in range(node["cols"]))
    return KEYS[node["t"]]


def count_placeholders(cont, root=True):
    """还没填的空位个数（虚线框）。"""
    if not root and _is_ph(cont):
        return 1
    n = 0
    for item in cont:
        if isinstance(item, dict):
            for key in node_keys(item):
                sub = item.get(key)
                if sub is not None:
                    n += count_placeholders(sub, False)
    return n


IMG_MODES = [("黑字白底", (0, 0, 0), (255, 255, 255), True),
             ("黑字透明", (0, 0, 0), (255, 255, 255), False),
             ("白字透明", (255, 255, 255), (31, 33, 37), False)]

FUNC_LATEX = {"sin": r"\sin", "cos": r"\cos", "tan": r"\tan", "cot": r"\cot", "sec": r"\sec", "csc": r"\csc",
              "arcsin": r"\arcsin", "arccos": r"\arccos", "arctan": r"\arctan", "sinh": r"\sinh", "cosh": r"\cosh",
              "tanh": r"\tanh", "ln": r"\ln", "exp": r"\exp", "max": r"\max", "min": r"\min", "gcd": r"\gcd",
              "log": r"\log"}
KEYS = {"frac": ("num", "den"), "sqrt": ("body",), "sup": ("base", "sup"), "sub": ("base", "sub"),
        "subsup": ("base", "sub", "sup"), "int": ("lo", "hi", "body"), "sum": ("lo", "hi", "body"),
        "prod": ("lo", "hi", "body"), "lim": ("sub", "body"), "func": ("base", "arg"), "paren": ("body",)}


class _Box:
    """排版结果：宽度、基线以上高度、基线以下深度，以及把盒子画到 (x, 基线 y) 的函数。"""
    __slots__ = ("w", "asc", "desc", "draw")

    def __init__(self, w, asc, desc, draw=None):
        self.w, self.asc, self.desc, self.draw = w, asc, desc, draw

    @property
    def h(self):
        return self.asc + self.desc


class Editor:
    # 两行结构按键 + 计算器区：所有功能都是独立按键，不需要上档(Shift)
    ROW_STRUCT = [("√", "tpl:sqrt"), ("分数", "tpl:frac"), ("xⁿ", "tpl:sup"), ("xₙ", "tpl:sub"), ("∑", "tpl:sum"),
                  ("∫", "tpl:int"), ("log", "tpl:log"), ("ln", "tpl:ln"), ("sin", "tpl:sin"), ("cos", "tpl:cos"),
                  ("tan", "tpl:tan"), ("|x|", "tpl:abs"), ("( )", "tpl:paren"), ("矩阵", "tpl:matrix")]
    ROW_MORE = [("x²", "wrap:sup:2"), ("x³", "wrap:sup:3"), ("xₙˣ", "tpl:subsup"), ("1/x", "tpl:inv"), ("eˣ", "tpl:expx"),
                ("10ˣ", "tpl:10x"), ("lim", "tpl:lim"), ("∏", "tpl:prod"), ("[ ]", "tpl:bracket"), ("{ }", "tpl:brace"),
                ("arcsin", "tpl:arcsin"), ("arccos", "tpl:arccos"), ("arctan", "tpl:arctan"), ("行列式", "tpl:det")]
    CALC = [
        [("←", "nav:left"), ("→", "nav:right"), ("↑", "nav:up"), ("↓", "nav:down")],
        [("退格", "bksp"), ("删除", "del"), ("清空", "clear", 2)],
        [("7", "char:7"), ("8", "char:8"), ("9", "char:9"), ("÷", "char:÷")],
        [("4", "char:4"), ("5", "char:5"), ("6", "char:6"), ("×", "char:×")],
        [("1", "char:1"), ("2", "char:2"), ("3", "char:3"), ("−", "char:-")],
        [("0", "char:0"), (".", "char:."), ("=", "char:="), ("+", "char:+")],
        [("π", "char:π"), ("e", "char:e"), ("(", "char:("), (")", "char:)")],
    ]

    def __init__(self, app):
        self.app = app
        self.root = tk.Toplevel(app.root)
        self.root.title(f"{APP_NAME} · 公式编辑区")
        self.root.configure(bg=BG)
        self.scale = app.scale
        self.photo = None
        self.img_mode = 0
        self.last_img = None
        self.model = [""]                      # 公式树：容器 = [字符串 | 节点字典, ...]
        self.cur = [(), 0, 0]                  # 光标：(路径, 段下标, 字符位置)，路径元素为 (节点下标, 子容器名)
        self.sel = None                        # 选区 (起, 止)，仅限当前文字段内
        self.sel_anchor = None
        self.leaves = []
        self.undo_stack, self.redo_stack = [], []
        self._coalesce_key = None
        self._fonts = {}
        self.ops = []
        self.slot_boxes = {}
        self.cursor_item = None
        self.blink_job = None
        self._blink_on = True
        self.export_job = None
        w = int(820 * self.scale)
        self.win_w = w
        sh = self.root.winfo_screenheight()
        sw = self.root.winfo_screenwidth()
        mx, my = app.root.winfo_rootx(), app.root.winfo_rooty()
        self._build()
        # 宽高按内容自适应，保证 14 列结构键、计算器与底部按钮完整显示不裁切
        self.root.update_idletasks()
        w = max(w, self.root.winfo_reqwidth() + 10)
        self.win_w = w
        h = min(self.root.winfo_reqheight() + 6, sh - 90)
        self.root.minsize(w, min(h, int(520 * self.scale)))
        x = mx - w - 12 if mx - w - 12 > 0 else max(0, min(mx + app.root.winfo_width() + 12, sw - w - 12))
        self.root.geometry(f"{w}x{h}+{x}+{max(10, min(my, sh - h - 40))}")
        self._disable_ime()
        apply_icon(self.root)
        tint_caption(self.root)
        self.refresh()
        self.canvas.focus_set()
        # 编辑区是用户主动打开的普通窗口：拿一次前台焦点，滚轮/键盘才会送到这里
        self.root.update_idletasks()
        self.apply_topmost(bool(app.data["topmost"]))
        force_foreground(user32.GetAncestor(self.root.winfo_id(), GA_ROOT))

    def apply_topmost(self, on):
        """编辑区是普通窗口，用 Win32 方式与主面板保持一致的置顶状态。"""
        set_topmost(self.root, on)

    # ---------------- 界面 ----------------
    def _key(self, parent, label, spec, row, col, span=1, tone="calc"):
        """tone: "calc" 瓷白按键 / "sakura" 靛紫结构键 / "nav" 柔灰导航键"""
        k = self.scale
        cjk = any("\u4e00" <= c <= "\u9fff" for c in label)
        wide = cjk or len(label) > 3
        base, fg = {"calc": ("blue", TEXT), "sakura": ("sakura", SAKURA_TEXT),
                    "nav": ("nav", ACCENT)}[tone]
        font = UF(8.5) if wide else (SYM_FONT, 13)
        lb = Glass(parent, label, fg, font, tone=base, width=int((48 if not wide else 54) * k), height=int(30 * k), radius=7)
        lb.grid(row=row, column=col, columnspan=span, padx=2, pady=2, sticky="ew" if span > 1 else "")
        lb.bind("<ButtonRelease-1>", lambda e, s=spec: self.press(s))
        lb.bind("<Enter>", lambda e, lb=lb: lb.set_hover(True))
        lb.bind("<Leave>", lambda e, lb=lb: lb.set_hover(False))
        self.app.cells["ED:" + label] = lb
        return lb

    def _build(self):
        r = self.root
        k = self.scale
        r.configure(bg=BG)
        r.columnconfigure(0, weight=1)
        pad = tk.Frame(r, bg=BG)
        pad.grid(row=0, column=0, sticky="ew", padx=10, pady=(10, 0))
        for ri, row in enumerate((self.ROW_STRUCT, self.ROW_MORE)):
            for ci, item in enumerate(row):
                self._key(pad, item[0], item[1], ri, ci, tone="sakura")
            for ci in range(len(row)):
                pad.grid_columnconfigure(ci, weight=1, uniform="k")
        tk.Label(r, text="按结构键插入模板 · → 跳空位 · ↑↓ 切分子分母/上下限 · 双击选中可套用结构 · Ctrl+Z/Y 撤销重做",
                 bg=BG, fg=MUTED, font=UF(8), anchor="w", justify="left", wraplength=int(730 * k)).grid(row=1, column=0, sticky="ew", padx=12, pady=(4, 2))

        mid = tk.Frame(r, bg=BG)
        mid.grid(row=2, column=0, sticky="ew", padx=10, pady=(2, 0))
        mid.grid_columnconfigure(0, weight=1)
        self.paper_h = int(152 * k)
        self.canvas = tk.Canvas(mid, bg=PAPER_BG, highlightthickness=1, highlightbackground=BORDER,
                                highlightcolor=ACCENT, height=self.paper_h, width=int(470 * k), takefocus=True)
        self.canvas.grid(row=0, column=0, sticky="nsew")
        self.app.cells["ED:text"] = self.canvas
        c = self.canvas
        c.bind("<KeyPress>", self._on_key)
        c.bind("<Button-1>", self._on_click)
        c.bind("<B1-Motion>", self._on_drag)
        c.bind("<Double-Button-1>", self._on_dclick)
        c.bind("<Configure>", lambda e: self.refresh())
        calc = tk.Frame(mid, bg=BG)
        calc.grid(row=0, column=1, sticky="n", padx=(10, 0))
        for ri, row in enumerate(self.CALC):
            ci = 0
            for item in row:
                span = item[2] if len(item) > 2 else 1
                self._key(calc, item[0], item[1], ri, ci, span, tone="nav" if ri < 2 else "calc")
                ci += span
        for ci in range(4):
            calc.grid_columnconfigure(ci, weight=1, uniform="c")

        lf = tk.Frame(r, bg=PANEL, highlightthickness=1, highlightbackground=BORDER)
        lf.grid(row=3, column=0, sticky="ew", padx=10, pady=(8, 6))
        tk.Label(lf, text="LaTeX", bg=SAKURA_BG, fg=SAKURA_TEXT, font=UF(8, bold=True), padx=8, pady=4).pack(side="left")
        self.var_latex = tk.StringVar()
        tk.Entry(lf, textvariable=self.var_latex, bg=PANEL, fg=TEXT, relief="flat",
                 font=(CODE_FONT, int(9 * k)), state="readonly", readonlybackground=PANEL,
                 disabledforeground=MUTED).pack(side="left", fill="x", expand=True, ipady=4, padx=(8, 6))

        nb = PillTabs(r, scale=k)
        nb.grid(row=4, column=0, sticky="ew", padx=10, pady=(0, 4))
        self.nb = nb
        self.sym_tabs = [c_ for c_ in CATEGORIES if c_[0] in ("常用", "希腊字母", "上标", "下标", "箭头逻辑", "集合数域", "常用组合")]
        for name, _ in self.sym_tabs:
            nb.add(None, text=name)
        nb.bind("<<NotebookTabChanged>>", lambda e: self._fill_symbols())
        self.sym_canvas = tk.Canvas(r, bg=BG, highlightthickness=0, height=int(3 * (36 * k) + 4))
        self.sym_canvas.grid(row=5, column=0, sticky="nsew", padx=10)
        r.rowconfigure(5, weight=1)
        self.sym_inner = tk.Frame(self.sym_canvas, bg=BG)
        self.sym_win = self.sym_canvas.create_window((0, 0), window=self.sym_inner, anchor="nw")
        self.sym_inner.bind("<Configure>", lambda e: (self.sym_canvas.configure(scrollregion=self.sym_canvas.bbox("all")),
                                                      self.root.after_idle(self._update_sym_bar)))
        self.sym_canvas.bind("<Configure>", self._sym_resized)
        self.sym_canvas.bind("<MouseWheel>", self._wheel)
        self.root.bind("<MouseWheel>", self._wheel_root)
        self.sym_bar = tk.Frame(r, bg=ACCENT_BG, width=5, cursor="hand2")
        for ev in ("<Button-1>", "<B1-Motion>"):
            self.sym_bar.bind(ev, self._sym_bar_click)
        self.sym_canvas.bind("<Button-1>", self._sym_bar_click)
        self.sym_canvas.bind("<B1-Motion>", self._sym_bar_click)

        bf = tk.Frame(r, bg=BG)
        bf.grid(row=6, column=0, sticky="ew", padx=10, pady=(8, 4))
        for key, text, cmd, tone in [
            ("ED:复制公式", "复制 LaTeX", self._copy_text, "blue"),
            ("ED:复制为PNG", "复制 PNG", self._copy_png, "blue"),
            ("ED:粘贴图片", "粘贴图片到聊天框", self._paste_png, "accent"),
            ("ED:保存PNG", "保存 PNG", self._save_png, "blue"),
            ("ED:生成图像", "✦ 生成图像", self._plot_function, "violet"),
        ]:
            self.app.cells[key] = self._btn(bf, text, cmd, tone=tone)
        self.btn_mode = self._btn(bf, "图片: 黑字白底", self._cycle_mode, side="right", tone="nav")
        self.app.cells["ED:图片模式"] = self.btn_mode

        tk.Frame(r, bg=BORDER, height=1).grid(row=7, column=0, sticky="ew", padx=10, pady=(2, 0))
        foot = tk.Frame(r, bg=BG)
        foot.grid(row=8, column=0, sticky="ew", padx=10, pady=(4, 8))
        self.var_status = tk.StringVar()
        self.lbl_status = tk.Label(foot, textvariable=self.var_status, bg=BG, fg=MUTED, anchor="w", font=UF(8))
        self.lbl_status.pack(side="left", fill="x", expand=True)
        tk.Label(foot, text=AUTHOR, bg=BG, fg="#94a3b8", font=UF(7.5)).pack(side="right", padx=(8, 0))
        self._fill_symbols()

    def _btn(self, parent, text, cmd, accent=False, side="left", padx=3, tone=None):
        if tone is None:
            tone = "accent" if accent else "blue"
        is_cta = tone in ("accent", "violet")
        b = Glass(parent, text, ACCENT_TEXT if is_cta else TEXT, UF(8.5, bold=is_cta), tone=tone,
                  radius=7, height=int(28 * self.scale))
        b.pack(side=side, padx=padx, pady=2, ipadx=8)
        b.bind("<ButtonRelease-1>", lambda e: cmd())
        b.bind("<Enter>", lambda e: b.set_hover(True))
        b.bind("<Leave>", lambda e: b.set_hover(False))
        return b

    def _wheel(self, e):
        self.sym_canvas.yview_scroll(-1 if e.delta > 0 else 1, "units")
        self.root.after_idle(self._update_sym_bar)

    def _wheel_root(self, e):
        """焦点在白纸上时滚轮也会到这里：鼠标指着符号区就滚符号区。"""
        if self._over_sym_bar() >= 0 or self._pointer_in(self.sym_canvas):
            self._wheel(e)

    def _pointer_in(self, w):
        y = w.winfo_pointery() - w.winfo_rooty()
        x = w.winfo_pointerx() - w.winfo_rootx()
        return 0 <= y < w.winfo_height() and 0 <= x < w.winfo_width()

    def _over_sym_bar(self):
        if not self._pointer_in(self.sym_canvas):
            return -1
        return 1 if self.sym_canvas.winfo_pointerx() - self.sym_canvas.winfo_rootx() >= self.sym_canvas.winfo_width() - 12 else 0

    def _sym_resized(self, e):
        self.sym_canvas.itemconfigure(self.sym_win, width=max(50, e.width - 10))
        self.root.after_idle(self._update_sym_bar)

    def _update_sym_bar(self):
        """内容超出时在右侧显示一条樱花粉细滚动条（独立悬浮件，不随内容滚走）。"""
        c = self.sym_canvas
        total, page = self.sym_inner.winfo_reqheight(), c.winfo_height()
        if total <= page or page <= 1:
            self.sym_bar.place_forget()
            return
        first, last = c.yview()
        y0, y1 = first * page, last * page
        y1 = min(page, max(y1, y0 + 24))
        self.sym_bar.place(in_=c, anchor="nw", x=c.winfo_width() - 7, y=y0, width=6, height=y1 - y0)

    def _sym_bar_click(self, e):
        """点/拖滚动条：把滑块中心移到鼠标处。"""
        c = self.sym_canvas
        total, page = self.sym_inner.winfo_reqheight(), c.winfo_height()
        if total <= page:
            return
        y = c.winfo_pointery() - c.winfo_rooty()
        th = page * page / total
        c.yview_moveto(max(0.0, min(1.0, (y - th / 2) / max(1.0, page - th))))
        self.root.after_idle(self._update_sym_bar)

    def _disable_ime(self):
        """编辑区只收 ASCII 按键，关掉输入法组合，避免拼音窗口抢走按键。"""
        try:
            self.root.update_idletasks()
            imm32 = ctypes.WinDLL("imm32")
            imm32.ImmAssociateContext.argtypes = [wintypes.HWND, wintypes.HANDLE]
            imm32.ImmAssociateContext.restype = wintypes.HANDLE
            for w in (self.canvas, self.root):
                imm32.ImmAssociateContext(w.winfo_id(), None)
        except Exception:
            pass

    def _fill_symbols(self):
        for w in self.sym_inner.winfo_children():
            w.destroy()
        idx_tab = self.nb.index("current")
        cw, ch = int(50 * self.scale), int(34 * self.scale)
        for i, item in enumerate(self.sym_tabs[idx_tab][1]):
            t, l, *rest = item
            font = UF(8) if len(t) > 5 else (UF(9) if len(t) > 2 else (SYM_FONT, 13))
            cell = tk.Frame(self.sym_inner, bg=BG, width=cw, height=ch)
            cell.pack_propagate(False)
            cell.grid(row=i // 13, column=i % 13, padx=1, pady=1)
            anc = script_anchor(t)
            b = Glass(cell, t, TEXT, (SYM_FONT, 15) if anc else font, tone="blue", anc=anc)
            b.pack(fill="both", expand=True)
            b.bind("<ButtonRelease-1>", lambda e, t=t: self.insert_text(t))
            b.bind("<Enter>", lambda e, b=b: b.set_hover(True))
            b.bind("<Leave>", lambda e, b=b: b.set_hover(False))
            self.app.cells["EDSYM:" + t] = b
        for c_ in range(13):
            self.sym_inner.grid_columnconfigure(c_, weight=1, uniform="s")
        self.root.update_idletasks()
        self.sym_canvas.yview_moveto(0)
        self._fit_height()

    def _fit_height(self):
        """符号区按当前标签页的实际行数定高，窗口高度随之自适应：全部可见、不滚动、不遮挡下方按钮。"""
        idx_tab = self.nb.index("current")
        if idx_tab < 0:
            return
        rows = -(-len(self.sym_tabs[idx_tab][1]) // 13)
        self.sym_canvas.configure(height=int(rows * (36 * self.scale) + 6))
        self.root.update_idletasks()
        sh = self.root.winfo_screenheight()
        h = min(self.root.winfo_reqheight() + 6, sh - 90)
        self.root.minsize(self.win_w, h)
        y = max(10, min(self.root.winfo_y(), sh - h - 40))     # 变高后不要伸出屏幕底部
        self.root.geometry(f"{self.win_w}x{h}+{self.root.winfo_x()}+{y}")

    # ---------------- 模型工具 ----------------
    def _resolve(self, path):
        cont = self.model
        for i, key in path:
            cont = cont[i][key]
        return cont

    def _collect_leaves(self):
        out = []

        def walk(cont, path):
            for i, item in enumerate(cont):
                if isinstance(item, str):
                    out.append((path, i))
                else:
                    for key in node_keys(item):
                        sub = item.get(key)
                        if sub is not None:
                            walk(sub, path + ((i, key),))
        walk(self.model, ())
        self.leaves = out

    def _text(self):
        return self._resolve(self.cur[0])[self.cur[1]]

    def _leaf_index(self):
        try:
            return self.leaves.index((self.cur[0], self.cur[1]))
        except ValueError:
            return 0

    def _snapshot(self, coalesce=False):
        if coalesce and self._coalesce_key == (self.cur[0], self.cur[1]):
            return
        self.undo_stack.append((copy.deepcopy(self.model), list(self.cur)))
        del self.undo_stack[:-200]
        self.redo_stack.clear()

    def undo(self):
        if not self.undo_stack:
            return
        self.redo_stack.append((copy.deepcopy(self.model), list(self.cur)))
        self.model, self.cur = self.undo_stack.pop()
        self.sel = self.sel_anchor = None
        self._coalesce_key = None
        self._after_edit()

    def redo(self):
        if not self.redo_stack:
            return
        self.undo_stack.append((copy.deepcopy(self.model), list(self.cur)))
        self.model, self.cur = self.redo_stack.pop()
        self.sel = self.sel_anchor = None
        self._coalesce_key = None
        self._after_edit()

    def _after_edit(self):
        self.last_img = None
        self._update_export()
        self.refresh()

    # ---------------- 排版引擎 ----------------
    def _font(self, size, italic=False):
        key = (size, italic)
        f = self._fonts.get(key)
        if f is None:
            f = tkfont.Font(self.root, family=SLOT_FONT, size=size, slant="italic" if italic else "roman")
            self._fonts[key] = f
        return f

    def _metrics(self, f):
        asc = int(f.metrics("ascent"))
        return asc, int(f.metrics("linespace")) - asc

    def _axis(self, size):
        return int(self._font(size).metrics("ascent")) * 0.3

    def _layout_cont(self, cont, size, path):
        boxes = [self._layout_text(item, size, path, i) if isinstance(item, str) else self._layout_node(item, size, path, i)
                 for i, item in enumerate(cont)]
        w = sum(b.w for b in boxes)
        asc = max((b.asc for b in boxes), default=0)
        desc = max((b.desc for b in boxes), default=0)

        def draw(x, y):
            cx = x
            for b in boxes:
                b.draw(cx, y)
                cx += b.w
        return _Box(w, asc, desc, draw)

    def _layout_text(self, s, size, path, i):
        f0 = self._font(size)
        asc, desc = self._metrics(f0)
        chars = [(ch, self._font(size, ch.isascii() and ch.isalpha())) for ch in s]
        chars = [(ch, f, f.measure(ch)) for ch, f in chars]
        ph = bool(path) and _is_ph(self._resolve(path))
        if ph:
            w = f0.measure("0") * 1.1
        else:
            w = sum(c[2] for c in chars)
        w += 2 * self.scale
        key = (path, i)

        def draw(x, y, key=key, chars=chars, ph=ph, w=w):
            sel = self.sel if (self.cur[0], self.cur[1]) == key else None
            cx = x + self.scale
            xs = [cx]
            for ch, f, cw in chars:
                cx += cw
                xs.append(cx)
            self.slot_boxes[key] = (x, y - asc, x + w, y + desc, xs)
            if sel and sel[1] > sel[0]:
                self.ops.append(("rect", xs[sel[0]], y - asc + 1, xs[sel[1]], y + desc - 1, SELECT_COLOR))
            cuts = [0, len(chars)] if not sel else sorted({0, len(chars), *sel})
            for a, b in zip(cuts, cuts[1:]):
                j = a
                while j < b:
                    m = j + 1
                    while m < b and chars[m][1] is chars[j][1]:
                        m += 1
                    self.ops.append(("text", xs[j], y + desc, "".join(c[0] for c in chars[j:m]), chars[j][1]))
                    j = m
            if ph:
                self.ops.append(("ph", xs[0] + 1, y - asc * 0.8, xs[0] + w - 2 * self.scale - 1, y + desc * 0.6))
        return _Box(w, asc, desc, draw)

    def _glyph(self, ch, font, axis):
        """单个字符，竖直居中于数学轴（用于 ∑ ∫ 和括号）。"""
        asc, desc = self._metrics(font)
        w = font.measure(ch)
        off = -axis + (asc - desc) / 2          # 字符基线相对公式基线的偏移

        def draw(x, y):
            self.ops.append(("text", x, y + off + desc, ch, font))
        return _Box(w, asc - off, max(0.0, off + desc), draw)

    def _paren_font(self, body_h, size):
        f = self._font(size)
        ls = int(f.metrics("linespace"))
        return self._font(int(round(size * max(1.0, min(2.8, (body_h + 3 * self.scale) / ls)))))

    def _layout_node(self, n, size, path, i):
        t = n["t"]
        k = self.scale

        def cp(key):
            return path + ((i, key),)
        if t == "frac":
            num = self._layout_cont(n["num"], size, cp("num"))
            den = self._layout_cont(n["den"], size, cp("den"))
            axis, gap, pad = self._axis(size), int(3 * k), int(5 * k)
            w = max(num.w, den.w) + 2 * pad
            asc = axis + gap + num.h
            desc = max(0.0, den.h + gap - axis)

            def draw(x, y):
                by = y - axis
                num.draw(x + (w - num.w) / 2, by - gap - num.desc)
                self.ops.append(("line", x, by, x + w, by, max(1, int(1.2 * k))))
                den.draw(x + (w - den.w) / 2, by + gap + den.asc)
            return _Box(w, asc, desc, draw)
        if t == "sqrt":
            body = self._layout_cont(n["body"], size, cp("body"))
            top = int(4 * k)
            height = body.h + top
            gw = 0.62 * height
            pad = int(3 * k)
            w = gw + body.w + pad
            asc = top + body.asc

            def draw(x, y, body=body, height=height, gw=gw, w=w, asc=asc):
                top_y = y - asc
                lw = max(1, int(max(1.2 * k, height * 0.05)))
                pts = [(x + 0.02 * gw, top_y + 0.48 * height), (x + 0.22 * gw, top_y + 0.58 * height),
                       (x + 0.40 * gw, top_y + height - 0.5 * lw), (x + 0.64 * gw, top_y + 0.5 * lw), (x + w, top_y + 0.5 * lw)]
                self.ops.append(("poly", pts, lw))
                body.draw(x + gw, y)
            return _Box(w, asc, body.desc, draw)
        if t in ("sup", "sub", "subsup"):
            base = self._layout_cont(n["base"], size, cp("base"))
            ssize = max(8, int(round(size * 0.72)))
            sub = self._layout_cont(n["sub"], ssize, cp("sub")) if n.get("sub") is not None else None
            sup = self._layout_cont(n["sup"], ssize, cp("sup")) if n.get("sup") is not None else None
            asc0 = int(self._font(size).metrics("ascent"))
            up, dn = asc0 * 0.45, asc0 * 0.18
            w = base.w + max(sub.w if sub else 0, sup.w if sup else 0) + k
            asc = max(base.asc, (up + sup.asc) if sup else 0)
            desc = max(base.desc, (dn + sub.desc) if sub else 0)

            def draw(x, y, base=base, sub=sub, sup=sup, up=up, dn=dn):
                base.draw(x, y)
                if sub:
                    sub.draw(x + base.w + k, y + dn)
                if sup:
                    sup.draw(x + base.w + k, y - up)
            return _Box(w, asc, desc, draw)
        if t in ("int", "sum", "prod"):
            lo = self._layout_cont(n["lo"], SMALL_SIZE, cp("lo"))
            hi = self._layout_cont(n["hi"], SMALL_SIZE, cp("hi"))
            body = self._layout_cont(n["body"], size, cp("body")) if n.get("body") is not None else None
            gch = {"int": "∫", "sum": "∑", "prod": "∏"}[t]
            gf = self._font(int(size * (1.75 if t == "int" else 1.35)))
            g = self._glyph(gch, gf, self._axis(size))
            gap = int(2 * k)
            op_w = max(g.w, lo.w, hi.w) + 2 * k
            gtop = -g.asc
            gbot = g.desc
            op_asc = -gtop + gap + hi.h
            op_desc = gbot + gap + lo.h
            bgap = int(4 * k) if body else 0
            w = op_w + bgap + (body.w if body else 0)
            asc = max(op_asc, body.asc if body else 0)
            desc = max(op_desc, body.desc if body else 0)

            def draw(x, y, g=g, hi=hi, lo=lo, body=body, op_w=op_w, op_asc=op_asc, gbot=gbot, gap=gap, bgap=bgap):
                g.draw(x + (op_w - g.w) / 2, y)
                hi.draw(x + (op_w - hi.w) / 2, y - op_asc + hi.asc)
                lo.draw(x + (op_w - lo.w) / 2, y + gbot + gap + lo.asc)
                if body:
                    body.draw(x + op_w + bgap, y)
            return _Box(w, asc, desc, draw)
        if t == "lim":
            nf = self._font(size)
            nasc, ndesc = self._metrics(nf)
            nw = nf.measure("lim")
            sub = self._layout_cont(n["sub"], SMALL_SIZE, cp("sub"))
            body = self._layout_cont(n["body"], size, cp("body")) if n.get("body") is not None else None
            gap = int(2 * k)
            op_w = max(nw, sub.w) + 2 * k
            op_desc = ndesc + gap + sub.h
            bgap = int(5 * k) if body else 0
            w = op_w + bgap + (body.w if body else 0)
            asc = max(nasc, body.asc if body else 0)
            desc = max(op_desc, body.desc if body else 0)

            def draw(x, y, nf=nf, nw=nw, ndesc=ndesc, sub=sub, body=body, op_w=op_w, gap=gap, bgap=bgap):
                self.ops.append(("text", x + (op_w - nw) / 2, y + ndesc, "lim", nf))
                sub.draw(x + (op_w - sub.w) / 2, y + ndesc + gap + sub.asc)
                if body:
                    body.draw(x + op_w + bgap, y)
            return _Box(w, asc, desc, draw)
        if t == "matrix":
            R, C = n["rows"], n["cols"]
            msize = max(11, size - (4 if R >= 3 else 2))
            grid = [[self._layout_cont(n[f"c{r}_{c}"], msize, cp(f"c{r}_{c}")) for c in range(C)] for r in range(R)]
            col_w = [max(grid[r][c].w for r in range(R)) for c in range(C)]
            row_asc = [max(grid[r][c].asc for c in range(C)) for r in range(R)]
            row_desc = [max(grid[r][c].desc for c in range(C)) for r in range(R)]
            row_h = [row_asc[r] + row_desc[r] for r in range(R)]
            cgap, rgap = int(12 * k), int(6 * k)
            inner_w = sum(col_w) + cgap * max(0, C - 1)
            inner_h = sum(row_h) + rgap * max(0, R - 1)
            axis = self._axis(size)
            pad_v = int(4 * k)
            bh = inner_h + 2 * pad_v
            bw = int(9 * k) if n["l"] in ("[", "(", "{") else int(6 * k)
            pad_h = int(4 * k)
            w = bw + pad_h + inner_w + pad_h + bw
            asc = axis + bh / 2
            desc = max(0.0, bh / 2 - axis)

            def _draw_bracket(bx, top_y, bot_y, ch, is_left):
                lw = max(1, int(1.4 * k))
                hook = bw * 0.58
                if ch in ("[", "]"):
                    x_bar = bx + bw * (0.28 if is_left else 0.72)
                    x_tip = x_bar + (hook if is_left else -hook)
                    self.ops.append(("poly", [(x_tip, top_y), (x_bar, top_y), (x_bar, bot_y), (x_tip, bot_y)], lw))
                elif ch == "|":
                    x_bar = bx + bw * 0.5
                    self.ops.append(("line", x_bar, top_y, x_bar, bot_y, lw))
                elif ch in ("(", ")"):
                    x_in = bx + bw * (0.82 if is_left else 0.18)
                    x_out = bx + bw * (0.22 if is_left else 0.78)
                    pts = []
                    for step in range(13):
                        u = step / 12.0
                        yy = top_y + (bot_y - top_y) * u
                        bulge = 4.0 * u * (1.0 - u)
                        xx = x_in + (x_out - x_in) * (bulge ** 0.65)
                        pts.append((xx, yy))
                    self.ops.append(("poly", pts, lw))
                elif ch in ("{", "}"):
                    x_in = bx + bw * (0.82 if is_left else 0.18)
                    x_mid = bx + bw * 0.5
                    x_out = bx + bw * (0.14 if is_left else 0.86)
                    ym = (top_y + bot_y) / 2
                    pts = [(x_in, top_y), (x_mid, top_y + 4 * k), (x_mid, ym - 4 * k),
                           (x_out, ym), (x_mid, ym + 4 * k), (x_mid, bot_y - 4 * k), (x_in, bot_y)]
                    self.ops.append(("poly", pts, lw))

            def draw(x, y, grid=grid, col_w=col_w, row_asc=row_asc, row_h=row_h,
                     R=R, C=C, cgap=cgap, rgap=rgap, bw=bw, pad_h=pad_h, pad_v=pad_v, asc=asc, bh=bh, n=n):
                top_y = y - asc
                bot_y = top_y + bh
                _draw_bracket(x, top_y, bot_y, n["l"], True)
                _draw_bracket(x + w - bw, top_y, bot_y, n["r"], False)
                ry = top_y + pad_v
                for r in range(R):
                    base_y = ry + row_asc[r]
                    cx = x + bw + pad_h
                    for c in range(C):
                        cell = grid[r][c]
                        cell.draw(cx + (col_w[c] - cell.w) / 2, base_y)
                        cx += col_w[c] + cgap
                    ry += row_h[r] + rgap
            return _Box(w, asc, desc, draw)
        if t == "func":
            nf = self._font(size)
            nw = nf.measure(n["name"])
            base = self._layout_cont(n["base"], SMALL_SIZE, cp("base")) if n.get("base") is not None else None
            arg = self._layout_cont(n["arg"], size, cp("arg"))
            pf = self._paren_font(arg.h, size)
            axis = self._axis(size)
            lb, rb = self._glyph("(", pf, axis), self._glyph(")", pf, axis)
            asc0 = int(nf.metrics("ascent"))
            w = nw + (base.w if base else 0) + lb.w + arg.w + rb.w + 2 * k
            asc = max(lb.asc, arg.asc)
            desc = max(lb.desc, arg.desc, (base.desc + asc0 * 0.18) if base else 0)

            def draw(x, y, nf=nf, nw=nw, base=base, lb=lb, rb=rb, arg=arg, k=k):
                self.ops.append(("text", x, y + self._metrics(nf)[1], n["name"], nf))
                cx = x + nw
                if base:
                    base.draw(cx, y + asc0 * 0.18)
                    cx += base.w
                lb.draw(cx, y)
                arg.draw(cx + lb.w + k, y)
                rb.draw(cx + lb.w + arg.w + 2 * k, y)
            return _Box(w, asc, desc, draw)
        if t == "paren":
            body = self._layout_cont(n["body"], size, cp("body"))
            pf = self._paren_font(body.h, size)
            axis = self._axis(size)
            lb, rb = self._glyph(n["l"], pf, axis), self._glyph(n["r"], pf, axis)
            w = lb.w + body.w + rb.w + 2 * k
            asc = max(body.asc, lb.asc, rb.asc)
            desc = max(body.desc, lb.desc, rb.desc)

            def draw(x, y, lb=lb, rb=rb, body=body, k=k):
                lb.draw(x, y)
                body.draw(x + lb.w + k, y)
                rb.draw(x + lb.w + body.w + 2 * k, y)
            return _Box(w, asc, desc, draw)
        return _Box(0, 0, 0)

    # ---------------- 绘制 ----------------
    def refresh(self):
        self._collect_leaves()
        if (self.cur[0], self.cur[1]) not in self.leaves:
            self.cur = [(), 0, len(self.model[0]) if self.model and isinstance(self.model[0], str) else 0]
        self.ops = []
        self.slot_boxes = {}
        box = self._layout_cont(self.model, BASE_SIZE, ())
        c = self.canvas
        W = c.winfo_width() or int(470 * self.scale)
        H = c.winfo_height() or self.paper_h
        pad = int(14 * self.scale)
        total = box.w + 2 * pad
        c.delete("all")
        self.cursor_item = None
        c.configure(scrollregion=(0, 0, max(total, W), H))
        x0 = (W - box.w) / 2 if total <= W else pad
        y0 = max(pad, (H - box.h) / 2) + box.asc
        box.draw(x0, y0)
        for op in self.ops:
            if op[0] == "text":
                c.create_text(op[1], op[2], text=op[3], font=op[4], fill=INK, anchor="sw")
            elif op[0] == "line":
                c.create_line(op[1], op[2], op[3], op[4], fill=INK, width=op[5], capstyle="round")
            elif op[0] == "poly":
                c.create_line([v for p in op[1] for v in p], fill=INK, width=op[2], capstyle="round", joinstyle="round")
            elif op[0] == "rect":
                c.create_rectangle(op[1], op[2], op[3], op[4], fill=op[5], outline="")
            elif op[0] == "ph":
                c.create_rectangle(op[1], op[2], op[3], op[4], outline=PH_COLOR, dash=(2, 3), width=1)
        sb = self.slot_boxes.get((self.cur[0], self.cur[1]))
        if sb is not None:
            xs = sb[4]
            p = min(max(self.cur[2], 0), len(xs) - 1)
            cx = xs[p]
            self.cursor_item = c.create_line(cx, sb[1] + 1, cx, sb[3] - 1, fill=CURSOR_COLOR,
                                             width=max(2, int(1.5 * self.scale)))
            self._ensure_visible(cx, W, max(total, W))
        if self.model == [""]:
            c.create_text(W / 2, H / 2, text="在这里输入公式：直接打字，或点击上方和右侧的按键",
                          fill="#b9aec0", font=UF(9))
        self._blink_on = True
        if self.blink_job:
            self.root.after_cancel(self.blink_job)
        self.blink_job = self.root.after(530, self._blink)
        self._update_export()

    def _blink(self):
        self.blink_job = None
        if self.cursor_item is not None and self.root.focus_get() is self.canvas:
            self._blink_on = not self._blink_on
            self.canvas.itemconfigure(self.cursor_item, state="normal" if self._blink_on else "hidden")
        self.blink_job = self.root.after(530, self._blink)

    def _ensure_visible(self, cx, W, total):
        left = self.canvas.canvasx(0)
        m = 24 * self.scale
        if cx > left + W - m:
            self.canvas.xview_moveto(max(0.0, (cx + m - W) / total))
        elif cx < left + m:
            self.canvas.xview_moveto(max(0.0, (cx - m) / total))

    # ---------------- 键盘与鼠标 ----------------
    def _on_key(self, ev):
        k, st = ev.keysym, ev.state
        ctrl, shift = st & 4, st & 1
        if ctrl and k.lower() == "z":
            self.undo()
        elif ctrl and k.lower() == "y":
            self.redo()
        elif ctrl and k.lower() == "a":
            s = self._text()
            self.sel, self.sel_anchor = (0, len(s)), 0
            self.refresh()
        elif ctrl and k.lower() == "v":
            self._paste()
        elif ctrl and k.lower() == "c":
            self._copy_sel()
        elif ctrl and k.lower() == "x":
            if self._copy_sel():
                self._delete_sel()
        elif ctrl:
            pass
        elif k == "Left":
            self.move(-1, bool(shift))
        elif k == "Right":
            self.move(1, bool(shift))
        elif k == "Up":
            self.move_v(-1)
        elif k == "Down":
            self.move_v(1)
        elif k == "BackSpace":
            self.backspace()
        elif k == "Delete":
            self.delete()
        elif k == "Tab":
            self.next_empty(-1 if shift else 1)
        elif k == "Home":
            self.cur = [(), 0, 0]
            self._coalesce_key = None
            self.refresh()
        elif k == "End":
            p, i = self.leaves[-1] if self.leaves else ((), 0)
            self.cur = [p, i, len(self._resolve(p)[i])]
            self._coalesce_key = None
            self.refresh()
        elif k in ("Return", "Escape"):
            pass
        else:
            ch = ev.char
            if ch and len(ch) == 1 and ord(ch) >= 32 and ord(ch) != 127:
                if ch == "^":
                    self.apply("sup")
                elif ch == "_":
                    self.apply("sub")
                else:
                    self.type_char(ch)
        return "break"

    def _hit(self, x, y):
        best = None
        for key, (x1, y1, x2, y2, xs) in self.slot_boxes.items():
            if x1 - 3 <= x <= x2 + 3 and y1 - 3 <= y <= y2 + 3:
                pos = min(range(len(xs)), key=lambda p: abs(xs[p] - x))
                return key, pos
            dx = max(x1 - x, 0, x - x2)
            dy = max(y1 - y, 0, y - y2)
            d = dx + dy * 3
            if best is None or d < best[0]:
                best = (d, key, xs)
        if best is None:
            return None, 0
        xs = best[2]
        return best[1], (0 if x < xs[0] else len(xs) - 1)

    def _on_click(self, ev):
        self.canvas.focus_set()
        key, pos = self._hit(self.canvas.canvasx(ev.x), self.canvas.canvasy(ev.y))
        if key is None:
            return
        self.cur = [key[0], key[1], pos]
        self.sel = self.sel_anchor = None
        self._coalesce_key = None
        self.refresh()

    def _on_drag(self, ev):
        key, pos = self._hit(self.canvas.canvasx(ev.x), self.canvas.canvasy(ev.y))
        if key is None or (key[0], key[1]) != (self.cur[0], self.cur[1]):
            return
        if self.sel_anchor is None:
            self.sel_anchor = self.cur[2]
        self.cur[2] = pos
        self.sel = (min(self.sel_anchor, pos), max(self.sel_anchor, pos))
        self.sel = self.sel if self.sel[0] != self.sel[1] else None
        self.refresh()

    def _on_dclick(self, ev):
        s = self._text()
        self.sel, self.sel_anchor = (0, len(s)), 0
        self.refresh()

    # ---------------- 编辑动作 ----------------
    def move(self, d, extend=False):
        path, idx, pos = self.cur
        s = self._text()
        if extend:
            anchor = self.sel_anchor if self.sel_anchor is not None else pos
            new = max(0, min(len(s), pos + d))
            if new == anchor:
                self.sel = None
            else:
                self.sel = (min(anchor, new), max(anchor, new))
            self.sel_anchor = anchor
            self.cur[2] = new
            self.refresh()
            return
        if self.sel:
            self.cur[2] = self.sel[0] if d < 0 else self.sel[1]
            self.sel = self.sel_anchor = None
            self._coalesce_key = None
            self.refresh()
            return
        if d < 0 and pos > 0:
            self.cur[2] = pos - 1
        elif d > 0 and pos < len(s):
            self.cur[2] = pos + 1
        else:
            j = self._leaf_index() + d
            if 0 <= j < len(self.leaves):
                p, i = self.leaves[j]
                self.cur = [p, i, len(self._resolve(p)[i]) if d < 0 else 0]
        self._coalesce_key = None
        self.refresh()

    UP = {("frac", "den"): "num", ("sum", "lo"): "hi", ("int", "lo"): "hi", ("prod", "lo"): "hi",
          ("lim", "sub"): "body", ("sup", "base"): "sup", ("sub", "base"): "sub",
          ("subsup", "base"): "sup", ("subsup", "sub"): "base", ("func", "arg"): "base"}
    DOWN = {("frac", "num"): "den", ("sum", "hi"): "lo", ("int", "hi"): "lo", ("prod", "hi"): "lo",
            ("lim", "body"): "sub", ("sup", "sup"): "base", ("sub", "sub"): "base",
            ("subsup", "sup"): "base", ("subsup", "base"): "sub", ("func", "base"): "arg"}

    def move_v(self, d):
        path = self.cur[0]
        if not path:
            return
        i, key = path[-1]
        parent = self._resolve(path[:-1])[i]
        if parent["t"] == "matrix" and key.startswith("c"):
            r_s, c_s = key[1:].split("_")
            nr = int(r_s) + d
            if not (0 <= nr < parent["rows"]):
                return
            target = f"c{nr}_{c_s}"
        else:
            target = (self.UP if d < 0 else self.DOWN).get((parent["t"], key))
        if target is None or parent.get(target) is None:
            return
        first_s = parent[target][0] if isinstance(parent[target][0], str) else ""
        self.cur = [path[:-1] + ((i, target),), 0, min(self.cur[2], len(first_s))]
        self.sel = self.sel_anchor = None
        self._coalesce_key = None
        self.refresh()

    def next_empty(self, d):
        n = len(self.leaves)
        for step in range(1, n + 1):
            j = (self._leaf_index() + d * step) % n
            p, i = self.leaves[j]
            if _is_ph(self._resolve(p)):
                self.cur = [p, i, 0]
                self.sel = self.sel_anchor = None
                self._coalesce_key = None
                self.refresh()
                return

    def _delete_sel(self):
        a, b = self.sel
        cont = self._resolve(self.cur[0])
        cont[self.cur[1]] = self._text()[:a] + self._text()[b:]
        self.cur[2] = a
        self.sel = self.sel_anchor = None

    def type_char(self, ch):
        path, idx, pos = self.cur
        cont = self._resolve(path)
        s = cont[idx]
        self._snapshot(coalesce=ch.isalnum() and ch.isascii())
        self._coalesce_key = (path, idx)
        if self.sel:
            a, b = self.sel
            s = s[:a] + ch + s[b:]
            pos = a + 1
        else:
            s = s[:pos] + ch + s[pos:]
            pos += 1
        cont[idx] = s
        self.sel = self.sel_anchor = None
        self.cur = [path, idx, pos]
        self._after_edit()

    def insert_text(self, s):
        """插入一整段文字（符号面板），算一步撤销。"""
        s = s.replace("\n", " ")
        if not s:
            return
        self._snapshot()
        self._coalesce_key = None
        path, idx, pos = self.cur
        cont = self._resolve(path)
        t = cont[idx]
        if self.sel:
            a, b = self.sel
            t, pos = t[:a] + t[b:], a
            self.sel = self.sel_anchor = None
        cont[idx] = t[:pos] + s + t[pos:]
        self.cur = [path, idx, pos + len(s)]
        self._after_edit()

    def backspace(self):
        if self.sel:
            self._snapshot()
            self._delete_sel()
            self._coalesce_key = None
            self._after_edit()
            return
        path, idx, pos = self.cur
        cont = self._resolve(path)
        s = cont[idx]
        if pos > 0:
            self._snapshot(coalesce=True)
            self._coalesce_key = (path, idx)
            cont[idx] = s[:pos - 1] + s[pos:]
            self.cur[2] = pos - 1
        elif idx > 0 and isinstance(cont[idx - 1], dict):
            self._snapshot()
            left, right = cont[idx - 2], cont[idx]
            del cont[idx - 2:idx]
            cont[idx - 2] = left + right
            self.cur = [path, idx - 2, len(left)]
            self._coalesce_key = None
        else:
            return
        self._after_edit()

    def delete(self):
        if self.sel:
            self._snapshot()
            self._delete_sel()
            self._after_edit()
            return
        path, idx, pos = self.cur
        cont = self._resolve(path)
        s = cont[idx]
        if pos < len(s):
            self._snapshot(coalesce=True)
            self._coalesce_key = (path, idx)
            cont[idx] = s[:pos] + s[pos + 1:]
        elif idx + 1 < len(cont) and isinstance(cont[idx + 1], dict):
            self._snapshot()
            cont[idx:idx + 3] = [s + cont[idx + 2]]
            self._coalesce_key = None
        else:
            return
        self._after_edit()

    def _first_ph(self, node, path, ni):
        for key in node_keys(node):
            sub = node.get(key)
            if sub is not None and _is_ph(sub):
                return path + ((ni, key),)
        return None

    def _insert(self, node, a, b):
        """在当前段 [a,b) 处插入节点，光标进入节点里第一个空位（没有空位则到节点后面）。"""
        path, idx = self.cur[0], self.cur[1]
        cont = self._resolve(path)
        s = cont[idx]
        cont[idx:idx + 1] = [s[:a], node, s[b:]]
        target = self._first_ph(node, path, idx + 1)
        self.cur = [target, 0, 0] if target else [path, idx + 2, 0]

    def _wrap_prev(self, kind, content):
        """把光标左边的一个字符/结构包成上下标（计算器的 x² 键就是这样）。"""
        path, idx, pos = self.cur
        cont = self._resolve(path)
        s = cont[idx]
        if pos > 0:
            node = _new_node(kind, [s[pos - 1]])
            cont[idx:idx + 1] = [s[:pos - 1], node, s[pos:]]
            ni = idx + 1
        elif idx > 0 and isinstance(cont[idx - 1], dict):
            node = _new_node(kind, [cont[idx - 1]])
            cont[idx - 1] = node
            ni = idx - 1
        else:
            node = _new_node(kind)
            cont[idx:idx + 1] = [s, node, ""]
            self.cur = [path + ((idx + 1, "base"),), 0, 0]
            return
        if content:
            node["sup"] = content
            self.cur = [path, ni + 1, 0]
        else:
            self.cur = [path + ((ni, "sub" if kind in ("sub", "subsup") else "sup"),), 0, 0]

    def apply(self, kind):
        """结构键。选中文字 → 包住它；否则插入空模板，光标进入第一个空位。"""
        path, idx, pos = self.cur
        cont = self._resolve(path)
        s = cont[idx]
        sel = self.sel if self.sel and self.sel[1] > self.sel[0] else None
        a, b = sel if sel else (pos, pos)
        self._snapshot()
        self.sel = self.sel_anchor = None
        self._coalesce_key = None
        if kind in ("sup", "sub", "subsup", "x2", "x3"):
            k2 = "sup" if kind in ("x2", "x3") else kind
            content = {"x2": ["2"], "x3": ["3"]}.get(kind)
            if sel:
                node = _new_node(k2, [s[a:b]])
                if content:
                    node["sup"] = content
                self._insert(node, a, b)
            else:
                self._wrap_prev(k2, content)
        elif kind == "expx":
            self._insert({"t": "sup", "base": ["e"], "sup": [""]}, a, b)
        elif kind == "10x":
            self._insert({"t": "sup", "base": ["10"], "sup": [""]}, a, b)
        elif kind == "lim":
            self._insert(_new_node("lim", [s[a:b]] if sel else None), a, b)
        elif kind in ("matrix", "det"):
            self._open_matrix_picker("vmatrix" if kind == "det" else "bmatrix")
            return
        elif kind == "inv":
            self._insert({"t": "frac", "num": ["1"], "den": [""]}, a, b)
        elif kind == "bracket":
            self._insert({"t": "paren", "l": "[", "r": "]", "body": [s[a:b]] if sel else [""]}, a, b)
        elif kind == "brace":
            self._insert({"t": "paren", "l": "{", "r": "}", "body": [s[a:b]] if sel else [""]}, a, b)
        else:
            self._insert(_new_node(kind, [s[a:b]] if sel else None), a, b)
        self._after_edit()

    def _open_matrix_picker(self, default_env="bmatrix"):
        """弹出轻量矩阵选择器：支持一键常用维度、自定义行列数与括号样式。"""
        dlg = tk.Toplevel(self.root)
        dlg.title(f"{APP_NAME} · 插入矩阵")
        dlg.configure(bg=BG)
        dlg.resizable(False, False)
        dlg.grab_set()
        k = self.scale
        x = self.root.winfo_rootx() + int(160 * k)
        y = self.root.winfo_rooty() + int(60 * k)
        dlg.geometry(f"+{x}+{y}")
        apply_icon(dlg)
        tint_caption(dlg)

        wrap = tk.Frame(dlg, bg=BG)
        wrap.pack(fill="both", expand=True, padx=14, pady=12)

        var_env = tk.StringVar(value=default_env)
        tk.Label(wrap, text="括号样式", bg=BG, fg=TEXT, font=UF(8.5, bold=True)).pack(anchor="w")
        f_env = tk.Frame(wrap, bg=BG)
        f_env.pack(fill="x", pady=(4, 10))
        env_btns = {}

        def pick_env(env):
            var_env.set(env)
            for e_key, b_w in env_btns.items():
                on = (e_key == env)
                b_w.configure(tone="sakura" if on else "blue", fg=SAKURA_TEXT if on else TEXT)

        for label, env in [("[ ] 方括号", "bmatrix"), ("( ) 圆括号", "pmatrix"),
                           ("| | 行列式", "vmatrix"), ("{ } 花括号", "Bmatrix")]:
            on = (env == default_env)
            b = Glass(f_env, label, SAKURA_TEXT if on else TEXT, UF(8.5),
                      tone="sakura" if on else "blue", radius=6, height=int(26 * k))
            b.pack(side="left", padx=3, ipadx=6)
            b.bind("<ButtonRelease-1>", lambda e, ev=env: pick_env(ev))
            b.bind("<Enter>", lambda e, b=b: b.set_hover(True))
            b.bind("<Leave>", lambda e, b=b: b.set_hover(False))
            env_btns[env] = b

        def do_insert(rows, cols):
            rows = max(1, min(6, int(rows)))
            cols = max(1, min(6, int(cols)))
            dlg.destroy()
            pos = self.cur[2]
            self._snapshot()
            self.sel = self.sel_anchor = None
            self._coalesce_key = None
            self._insert(_new_matrix(rows, cols, var_env.get()), pos, pos)
            self._after_edit()
            self.canvas.focus_set()

        tk.Label(wrap, text="快捷维度（点击立即插入）", bg=BG, fg=TEXT, font=UF(8.5, bold=True)).pack(anchor="w")
        f_pre = tk.Frame(wrap, bg=BG)
        f_pre.pack(fill="x", pady=(4, 10))
        for ri, row_presets in enumerate([[(2, 2), (2, 3), (3, 2), (3, 3)],
                                          [(1, 2), (1, 3), (2, 1), (3, 1)]]):
            for ci, (rr, cc) in enumerate(row_presets):
                b = Glass(f_pre, f"{rr} × {cc}", TEXT, UF(9), tone="blue", radius=6,
                          width=int(64 * k), height=int(28 * k))
                b.grid(row=ri, column=ci, padx=3, pady=3)
                b.bind("<ButtonRelease-1>", lambda e, r=rr, c=cc: do_insert(r, c))
                b.bind("<Enter>", lambda e, b=b: b.set_hover(True))
                b.bind("<Leave>", lambda e, b=b: b.set_hover(False))

        tk.Label(wrap, text="自定义行列（1 ~ 6）", bg=BG, fg=TEXT, font=UF(8.5, bold=True)).pack(anchor="w")
        f_cus = tk.Frame(wrap, bg=BG)
        f_cus.pack(fill="x", pady=(4, 2))
        var_r = tk.StringVar(value="2")
        var_c = tk.StringVar(value="2")
        tk.Label(f_cus, text="行", bg=BG, fg=MUTED, font=UF(8.5)).pack(side="left", padx=(0, 4))
        er = tk.Entry(f_cus, textvariable=var_r, width=4, bg=PANEL, fg=TEXT, insertbackground=ACCENT,
                      relief="flat", highlightthickness=1, highlightbackground=BORDER, highlightcolor=ACCENT,
                      font=(CODE_FONT, int(9.5 * k)), justify="center")
        er.pack(side="left", ipady=3)
        tk.Label(f_cus, text="×  列", bg=BG, fg=MUTED, font=UF(8.5)).pack(side="left", padx=(8, 4))
        ec = tk.Entry(f_cus, textvariable=var_c, width=4, bg=PANEL, fg=TEXT, insertbackground=ACCENT,
                      relief="flat", highlightthickness=1, highlightbackground=BORDER, highlightcolor=ACCENT,
                      font=(CODE_FONT, int(9.5 * k)), justify="center")
        ec.pack(side="left", ipady=3)

        def submit_custom(*_):
            try:
                do_insert(int(var_r.get().strip()), int(var_c.get().strip()))
            except ValueError:
                pass

        bok = Glass(f_cus, "插入", ACCENT_TEXT, UF(8.5, bold=True), tone="accent", radius=6, height=int(26 * k))
        bok.pack(side="right", ipadx=12)
        bok.bind("<ButtonRelease-1>", submit_custom)
        bok.bind("<Enter>", lambda e: bok.set_hover(True))
        bok.bind("<Leave>", lambda e: bok.set_hover(False))
        bc = Glass(f_cus, "取消", MUTED, UF(8.5), tone="nav", radius=6, height=int(26 * k))
        bc.pack(side="right", padx=(0, 6), ipadx=8)
        bc.bind("<ButtonRelease-1>", lambda e: dlg.destroy())
        bc.bind("<Enter>", lambda e: bc.set_hover(True))
        bc.bind("<Leave>", lambda e: bc.set_hover(False))
        dlg.bind("<Return>", submit_custom)
        dlg.bind("<Escape>", lambda e: dlg.destroy())
        set_topmost(dlg, bool(self.app.data["topmost"]))
        force_foreground(user32.GetAncestor(dlg.winfo_id(), GA_ROOT))
        er.focus_set()

    def press(self, spec):
        """按键面板：spec 形如 "tpl:frac" / "wrap:sup:2" / "char:7" / "nav:left" / "bksp"。"""
        self.canvas.focus_set()
        parts = spec.split(":")
        if parts[0] == "char":
            self.type_char(parts[1])
        elif parts[0] == "tpl":
            self.apply(parts[1])
        elif parts[0] == "wrap":
            self.apply({"sup": "x2" if parts[2] == "2" else "x3"}[parts[1]])
        elif parts[0] == "nav":
            if parts[1] in ("left", "right"):
                self.move(-1 if parts[1] == "left" else 1)
            else:
                self.move_v(-1 if parts[1] == "up" else 1)
        elif spec == "bksp":
            self.backspace()
        elif spec == "del":
            self.delete()
        elif spec == "clear":
            self._snapshot()
            self.model = [""]
            self.cur = [(), 0, 0]
            self._coalesce_key = None
            self._after_edit()
        self._update_export()

    def _paste(self):
        try:
            txt = self.root.clipboard_get()
        except Exception:
            return
        if isinstance(txt, bytes):
            txt = txt.decode("utf-8", "ignore")
        self.insert_text(txt)

    def _copy_sel(self):
        if self.sel and self.sel[1] > self.sel[0]:
            s = self._text()
            self.root.clipboard_clear()
            self.root.clipboard_append(s[self.sel[0]:self.sel[1]])
            return True
        return False

    def _clear(self):
        self.press("clear")

    def _cycle_mode(self):
        self.img_mode = (self.img_mode + 1) % len(IMG_MODES)
        self.btn_mode.configure(text="图片: " + IMG_MODES[self.img_mode][0])
        self.last_img = None

    def _update_export(self):
        if self.export_job:
            self.root.after_cancel(self.export_job)
        self.export_job = self.root.after(150, self._do_export)

    def _do_export(self):
        self.var_latex.set(container_to_latex(self.model))
        self.last_img = None

    # ---------------- 输出 ----------------
    def _text_all(self):
        return container_to_latex(self.model).strip()

    def _say(self, msg, color=None):
        self.var_status.set(msg)
        self.lbl_status.configure(fg=color or ACCENT)

    def _check_filled(self):
        n = count_placeholders(self.model)
        if n:
            self._say(f"还有 {n} 个虚线空位没填，填好后再复制", WARN)
        return n == 0

    def _copy_text(self):
        text = self._text_all()
        if not text:
            self._say("编辑区是空的", WARN)
            return
        if set_clipboard_text(text):
            self._say("已复制 LaTeX 公式，可直接 Ctrl+V 到聊天框", OK_GREEN)
        else:
            self._say("剪贴板被占用，请重试", WARN)

    def _make_png(self):
        name, color, bg, white = IMG_MODES[self.img_mode]
        text = self._text_all()
        if not text:
            self._say("编辑区是空的，输入任意内容即可导出图片", WARN)
            return None
        if self.last_img is None:
            try:
                self.last_img = render_latex(text, color=color)
            except Exception as e:
                log_error()
                msg = str(e).strip().splitlines()
                self._say("导出图片失败：" + (msg[-1][:80] if msg else ""), WARN)
                return None
        from PIL import Image
        img = self.last_img
        if white:
            base = Image.new("RGBA", img.size, (255, 255, 255, 255))
            base.alpha_composite(img)
            img = base
        return img, bg

    def _copy_png(self):
        r = self._make_png()
        if not r:
            return
        img, bg = r
        if set_clipboard_image(img, bg):
            self._say("已复制为图片，到聊天框 Ctrl+V 即可粘贴成 PNG 图片", OK_GREEN)
        else:
            self._say("剪贴板被占用，请重试", WARN)

    def _paste_png(self):
        r = self._make_png()
        if not r:
            return
        img, bg = r
        if not set_clipboard_image(img, bg):
            self._say("剪贴板被占用，请重试", WARN)
            return
        app = self.app
        target = app.last_target
        if not target or not user32.IsWindow(target):
            self._say("图片已复制。先点一下聊天框，再按 Ctrl+V 粘贴", WARN)
            return
        if user32.GetForegroundWindow() != target:
            force_foreground(target)
            time.sleep(0.2)
        if user32.GetForegroundWindow() != target:
            self._say("图片已复制，无法切换到聊天框，请手动 Ctrl+V", WARN)
            return
        send_paste(bool(app.data.get("shift_insert")))
        self._say(f"已把图片粘贴到「{app.last_title[:30]}」", OK_GREEN)

    def _save_png(self):
        from tkinter import filedialog
        r = self._make_png()
        if not r:
            return
        img, bg = r
        path = filedialog.asksaveasfilename(defaultextension=".png", initialfile="formula.png",
                                            filetypes=[("PNG 图片", "*.png")], parent=self.root, title="保存公式图片")
        if path:
            try:
                img.save(path, "PNG")
                self._say("已保存: " + path, OK_GREEN)
            except Exception as e:
                log_error()
                self._say("保存失败：" + str(e)[:60], WARN)

    # ---------------- 生成图像 ----------------
    def _plot_function(self):
        """式子恰含一个未知数（或 y = 常数）→ 视为 y = f(x) 并画图；否则报错。"""
        from tkinter import messagebox
        latex = container_to_latex(self.model)
        try:
            code, names, dep = formula_to_py(self.model)
            if not names:
                if dep is None:
                    raise ExprError("式子里没有未知数，是一个常数，不是函数")
                var = "x"
            elif len(names) > 1:
                raise ExprError("式子里含有多个未知数（%s），不是一元函数，无法画成 y = f(x)" % "、".join(names))
            else:
                var = names[0]
        except ExprError as ex:
            self._say(str(ex), WARN)
            messagebox.showerror("无法生成图像", str(ex) + "\n\n" + latex, parent=self.root)
            return
        except Exception as ex:
            self._say("无法生成图像", WARN)
            messagebox.showerror("无法生成图像", "这个式子无法当作函数绘图：%s" % ex, parent=self.root)
            return
        dep_label = dep if (dep and len(dep) <= 6) else "y"
        self._say("已生成 %s = f(%s) 的图像：滚轮缩放，拖动平移，悬停查坐标" % (dep_label, var), OK_GREEN)
        GraphWindow(self, latex, code, var, dep_label=dep_label)


class GraphWindow:
    """函数图像窗口：动态重采样 + 丝滑像素平移 + 光标中心缩放 + 悬停十字准星 + 区间控制。"""

    def __init__(self, ed, latex, code, var, dep_label="y"):
        import numpy as np
        import matplotlib
        matplotlib.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
        matplotlib.rcParams["axes.unicode_minus"] = False
        matplotlib.rcParams["mathtext.fontset"] = "cm"
        from matplotlib.figure import Figure
        from matplotlib.ticker import AutoLocator, FuncFormatter, MultipleLocator
        from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg
        self.ed, self.var, self.dep_label, self.np = ed, var, dep_label, np
        self.root = tk.Toplevel(ed.root)
        self.root.title(f"{APP_NAME} · 函数图像  %s = f(%s)" % (dep_label, var))
        self.root.configure(bg=BG)
        k = ed.scale
        w, h = int(800 * k), int(640 * k)
        sh = self.root.winfo_screenheight()
        h = min(h, sh - 80)
        self.root.minsize(int(580 * k), int(440 * k))
        x = max(0, ed.root.winfo_rootx())
        y = max(10, min(ed.root.winfo_rooty(), sh - h - 40))
        self.root.geometry(f"{w}x{h}+{x}+{y}")
        apply_icon(self.root)
        tint_caption(self.root)

        cot, sec, csc = (lambda v: 1 / np.tan(v)), (lambda v: 1 / np.cos(v)), (lambda v: 1 / np.sin(v))
        ns = {"pi": np.pi, "e": np.e, "abs": np.abs, "sqrt": np.sqrt, "cbrt": np.cbrt,
              "sin": np.sin, "cos": np.cos, "tan": np.tan, "cot": cot, "sec": sec, "csc": csc,
              "asin": np.arcsin, "acos": np.arccos, "atan": np.arctan,
              "sinh": np.sinh, "cosh": np.cosh, "tanh": np.tanh,
              "ln": np.log, "log": np.log10, "log10": np.log10, "log2": np.log2, "exp": np.exp,
              "floor": np.floor, "ceil": np.ceil, "sign": np.sign}
        ns["__builtins__"] = {}
        self.f = eval(compile("lambda %s: (%s)" % (var, code), "<formula>", "eval"), ns)

        self._AutoLocator = AutoLocator
        self._MultipleLocator = MultipleLocator
        self.equal_aspect = True
        self.show_grid = True
        self.panning = None
        self._syncing_range = False

        # ---- 顶部控制栏 ----
        top = tk.Frame(self.root, bg=TITLE_BG)
        top.pack(side="top", fill="x")
        tk.Frame(self.root, bg=BORDER, height=1).pack(side="top", fill="x")

        ctrl_l = tk.Frame(top, bg=TITLE_BG)
        ctrl_l.pack(side="left", padx=12, pady=7)
        tk.Label(ctrl_l, text=f"{var} 范围", bg=TITLE_BG, fg=TEXT, font=UF(8.5, bold=True)).pack(side="left", padx=(0, 6))
        self.var_xmin = tk.StringVar(value="-10")
        self.var_xmax = tk.StringVar(value="10")
        e_xmin = tk.Entry(ctrl_l, textvariable=self.var_xmin, width=7, bg=PANEL, fg=TEXT, insertbackground=ACCENT,
                          relief="flat", highlightthickness=1, highlightbackground=BORDER, highlightcolor=ACCENT,
                          font=(CODE_FONT, int(9 * k)), justify="center")
        e_xmin.pack(side="left", ipady=3)
        tk.Label(ctrl_l, text="~", bg=TITLE_BG, fg=MUTED, font=UF(9)).pack(side="left", padx=5)
        e_xmax = tk.Entry(ctrl_l, textvariable=self.var_xmax, width=7, bg=PANEL, fg=TEXT, insertbackground=ACCENT,
                          relief="flat", highlightthickness=1, highlightbackground=BORDER, highlightcolor=ACCENT,
                          font=(CODE_FONT, int(9 * k)), justify="center")
        e_xmax.pack(side="left", ipady=3)
        for ent in (e_xmin, e_xmax):
            ent.bind("<Return>", lambda e: self.apply_x_range())
        self.b_apply = self._mini_btn(ctrl_l, "应用", self.apply_x_range, tone="accent", padx=(6, 0))

        ctrl_r = tk.Frame(top, bg=TITLE_BG)
        ctrl_r.pack(side="right", padx=10, pady=7)
        self.b_autoy = self._mini_btn(ctrl_r, "自适应 Y", self.fit_y, tone="blue")
        self.b_aspect = self._mini_btn(ctrl_r, "1:1 等比: 开", self.toggle_aspect, tone="sakura")
        self.b_grid = self._mini_btn(ctrl_r, "网格: 开", self.toggle_grid, tone="sakura")

        # ---- 底部操作栏 + 坐标读数 + 作者 ----
        foot_wrap = tk.Frame(self.root, bg=BG)
        foot_wrap.pack(side="bottom", fill="x")
        tk.Frame(foot_wrap, bg=BORDER, height=1).pack(fill="x")
        bar = tk.Frame(foot_wrap, bg=BG)
        bar.pack(fill="x", padx=12, pady=(7, 4))
        self.b_reset = ed._btn(bar, "重置视图", self.reset, tone="blue")
        self.b_copy = ed._btn(bar, "复制图像", self.copy_image, tone="blue")
        self.b_save = ed._btn(bar, "保存图像", self.save_image, tone="accent")
        self.var_coord = tk.StringVar(value="滚轮缩放 · 拖动平移 · 双击复位")
        self.lbl_coord = tk.Label(bar, textvariable=self.var_coord, bg=BG, fg=ACCENT,
                                  font=UF(8.5))
        self.lbl_coord.pack(side="right", padx=(6, 0))

        sub_foot = tk.Frame(foot_wrap, bg=BG)
        sub_foot.pack(fill="x", padx=12, pady=(0, 6))
        tk.Label(sub_foot, text="提示：滚轮以光标为中心缩放 · 按住左键自由拖动画布 · 移动鼠标查看函数值",
                 bg=BG, fg=MUTED, font=UF(7.5)).pack(side="left")
        tk.Label(sub_foot, text=AUTHOR, bg=BG, fg="#94a3b8", font=UF(7.5)).pack(side="right")

        # ---- Matplotlib 画布 ----
        self.fig = fig = Figure(figsize=(7.2, 4.6), dpi=int(96 * k))
        fig.patch.set_facecolor(BG)
        fig.subplots_adjust(left=0.14, right=0.96, top=0.88, bottom=0.12)
        self.ax = ax = fig.add_subplot(111)
        ax.set_facecolor("#ffffff")
        for side, spine in ax.spines.items():
            spine.set_color("#dce3f0" if side in ("bottom", "left") else "#edf2f7")
            spine.set_linewidth(1.0)
        ax.grid(True, which="major", color="#e8eef6", linewidth=0.85)
        ax.tick_params(colors=MUTED, labelsize=9, length=4, width=0.8)
        # 禁用角落隐藏的 1e6 / +1e3 偏移倍率，每个刻度直接显示真实数值，确保数轴与数据完全一致
        tick_fmt = FuncFormatter(self._fmt_tick)
        ax.xaxis.set_major_formatter(tick_fmt)
        ax.yaxis.set_major_formatter(tick_fmt)
        ax.set_xlabel(var, color=TEXT, fontsize=11, labelpad=6)
        ax.set_ylabel(dep_label, color=TEXT, fontsize=11, labelpad=6)
        title_tex = "$%s$" % latex if "=" in latex else "$%s = %s$" % (dep_label, latex)
        try:
            ax.set_title(title_tex, color=TEXT, fontsize=13.5, pad=14)
        except Exception:
            ax.set_title(latex if "=" in latex else "%s = %s" % (dep_label, latex), color=TEXT, fontsize=11, pad=12)

        ax.axhline(0, color="#94a3b8", linewidth=1.1, zorder=2)
        ax.axvline(0, color="#94a3b8", linewidth=1.1, zorder=2)
        # 主曲线 + 柔和光晕底线
        (self.halo,) = ax.plot([], [], color="#3b6ef5", linewidth=6.0, alpha=0.14, solid_capstyle="round", zorder=3)
        (self.line,) = ax.plot([], [], color="#3b6ef5", linewidth=2.2, solid_capstyle="round", zorder=4)
        # 悬停十字准星与曲线亮点
        self.cross_v = ax.axvline(0, color="#6366f1", linewidth=0.9, linestyle="--", alpha=0.55, visible=False, zorder=5)
        self.cross_h = ax.axhline(0, color="#6366f1", linewidth=0.9, linestyle="--", alpha=0.55, visible=False, zorder=5)
        (self.dot,) = ax.plot([], [], "o", color="#ffffff", markeredgecolor="#3563e9", markeredgewidth=2.0,
                              markersize=6.5, visible=False, zorder=6)
        self.empty_text = ax.text(0.5, 0.5, "", transform=ax.transAxes, ha="center", va="center",
                                  color=MUTED, fontsize=10.5, visible=False,
                                  bbox=dict(boxstyle="round,pad=0.45", facecolor=BG, edgecolor=BORDER))

        self.canvas = FigureCanvasTkAgg(fig, master=self.root)
        self.canvas.get_tk_widget().configure(bg=BG, highlightthickness=0)
        self.canvas.get_tk_widget().pack(side="top", fill="both", expand=True, padx=6, pady=(4, 2))

        self.canvas.mpl_connect("scroll_event", self.zoom)
        self.canvas.mpl_connect("button_press_event", self.press)
        self.canvas.mpl_connect("motion_notify_event", self.motion)
        self.canvas.mpl_connect("button_release_event", self.release)
        self.canvas.mpl_connect("figure_leave_event", self._on_leave)
        self.canvas.mpl_connect("resize_event", self._on_resize)
        self.canvas.get_tk_widget().bind("<Double-Button-1>", lambda e: self.reset())
        self.root.update_idletasks()
        self.reset()
        self.root.after(60, lambda: set_topmost(self.root, bool(ed.app.data["topmost"])))

    def _mini_btn(self, parent, text, cmd, tone="blue", padx=3):
        is_cta = tone in ("accent", "violet")
        fg = ACCENT_TEXT if is_cta else (SAKURA_TEXT if tone == "sakura" else TEXT)
        b = Glass(parent, text, fg, UF(8, bold=is_cta), tone=tone, radius=6, height=int(24 * self.ed.scale))
        b.pack(side="left", padx=padx, ipadx=6)
        b.bind("<ButtonRelease-1>", lambda e: cmd())
        b.bind("<Enter>", lambda e: b.set_hover(True))
        b.bind("<Leave>", lambda e: b.set_hover(False))
        return b

    # ---- 采样与绘制 ----
    def _eval(self, xs):
        np = self.np
        with np.errstate(all="ignore"):
            raw = self.f(xs)
        if np.isscalar(raw) or getattr(raw, "ndim", 0) == 0:
            ys = np.full_like(xs, float(raw), dtype=float)
        else:
            ys = np.asarray(raw, dtype=float)
            if ys.shape != xs.shape:
                raise ValueError("结果不是与 %s 等长的数组" % self.var)
        ys[~np.isfinite(ys)] = np.nan
        return ys

    def _break_jumps(self, ys, yspan):
        np = self.np
        if ys.size < 2:
            return ys
        ys = ys.copy()
        dy = np.abs(np.diff(ys))
        # 渐近线/跳跃间断点：相邻采样点剧烈跳变且跨度超过可见高度阈值时断开，避免画成竖线
        jump = dy > max(1.6 * yspan, 1e-6)
        # 对反号剧烈跳变（如 tan(x), 1/x）进一步放宽阈值
        sign_flip = (ys[:-1] * ys[1:] < 0) & (dy > 0.55 * yspan)
        ys[:-1][jump | sign_flip] = np.nan
        return ys

    def _sync_range_entries(self, x0, x1):
        self._syncing_range = True
        try:
            self.var_xmin.set(f"{x0:.4g}")
            self.var_xmax.set(f"{x1:.4g}")
        finally:
            self._syncing_range = False

    @staticmethod
    def _fmt_tick(val, _pos=None):
        """将刻度值直接格式化为真实数字（不用角落倍率偏移），大数/小数用 LaTeX 科学计数法。"""
        if abs(val) < 1e-12:
            return "0"
        av = abs(val)
        if 1e-4 <= av < 1e5:
            return f"{val:.6g}"
        s = f"{val:.3e}"
        mant, exp = s.split("e")
        mant = mant.rstrip("0").rstrip(".")
        exp_i = int(exp)
        return r"$%s\times 10^{%d}$" % (mant, exp_i)

    def _nice_step(self, span, target=9):
        """挑选人类易读的刻度步长（1 / 2 / 2.5 / 5 × 10^k）。"""
        import math
        if not math.isfinite(span) or span <= 0:
            return 1.0
        raw = span / max(1, target)
        exp = math.floor(math.log10(raw))
        base = 10.0 ** exp
        for m in (1.0, 2.0, 2.5, 5.0, 10.0):
            if m * base >= raw:
                return m * base
        return 10.0 * base

    def _sync_ticks(self, x0, x1):
        """1:1 等比模式下让 X/Y 使用相同步长（形成正方形网格）；否则自动分配刻度。"""
        if self.equal_aspect:
            step = self._nice_step(x1 - x0, target=9)
            self.ax.xaxis.set_major_locator(self._MultipleLocator(step))
            self.ax.yaxis.set_major_locator(self._MultipleLocator(step))
        else:
            self.ax.xaxis.set_major_locator(self._AutoLocator())
            self.ax.yaxis.set_major_locator(self._AutoLocator())

    def _equal_ylim(self, x0, x1, yc):
        """按画布实际像素宽高比计算与 [x0, x1] 严格 1:1 等比的 [ylo, yhi]。"""
        bbox = self.ax.bbox
        bw = max(1.0, float(bbox.width))
        bh = max(1.0, float(bbox.height))
        if bw <= 10 or bh <= 10:
            ratio = 4.6 / 7.2
        else:
            ratio = bh / bw
        half_y = 0.5 * (x1 - x0) * ratio
        return yc - half_y, yc + half_y

    def redraw(self, x0, x1, auto_y=False, ylim=None, center_origin=False):
        np = self.np
        if x1 <= x0:
            x0, x1 = x0 - 1.0, x0 + 1.0
        xs = np.linspace(x0, x1, 3201)
        ys = self._eval(xs)
        finite = ys[np.isfinite(ys)]

        if finite.size == 0:
            self.halo.set_data([], [])
            self.line.set_data([], [])
            self.empty_text.set_text(f"当前区间 [{x0:.3g}, {x1:.3g}] 内无实数定义域\n可拖动或缩放画布寻找图像")
            self.empty_text.set_visible(True)
            self.ax.set_xlim(x0, x1)
            if ylim is not None:
                ylo, yhi = ylim
            elif auto_y or center_origin:
                ylo, yhi = -10.0, 10.0
            else:
                ylo, yhi = self.ax.get_ylim()
            if self.equal_aspect:
                ylo, yhi = self._equal_ylim(x0, x1, 0.0 if center_origin else 0.5 * (ylo + yhi))
            self.ax.set_ylim(ylo, yhi)
            self._sync_ticks(x0, x1)
            self._sync_range_entries(x0, x1)
            self.canvas.draw_idle()
            return

        self.empty_text.set_visible(False)
        if self.equal_aspect:
            if ylim is not None:
                yc = 0.5 * (ylim[0] + ylim[1])
            elif center_origin:
                ylo0, yhi0 = self._equal_ylim(x0, x1, 0.0)
                in_view = np.any((finite >= ylo0) & (finite <= yhi0))
                yc = 0.0 if in_view else float(np.median(finite))
            else:
                cy0, cy1 = self.ax.get_ylim()
                yc = 0.5 * (cy0 + cy1)
            ylo, yhi = self._equal_ylim(x0, x1, yc)
        elif ylim is not None:
            ylo, yhi = ylim
        elif auto_y:
            lo, hi = np.percentile(finite, [1.5, 98.5])
            span = hi - lo
            if span < 1e-9:
                pad = max(1.0, abs(lo) * 0.25)
                ylo, yhi = lo - pad, hi + pad
            else:
                pad = span * 0.16
                ylo, yhi = lo - pad, hi + pad
        else:
            ylo, yhi = self.ax.get_ylim()

        yspan = max(yhi - ylo, 1e-9)
        ys_plot = self._break_jumps(ys, yspan)
        self.halo.set_data(xs, ys_plot)
        self.line.set_data(xs, ys_plot)
        self.ax.set_xlim(x0, x1)
        self.ax.set_ylim(ylo, yhi)
        self._sync_ticks(x0, x1)
        self._sync_range_entries(x0, x1)
        self.canvas.draw_idle()

    def _on_resize(self, _event):
        if self.equal_aspect:
            x0, x1 = self.ax.get_xlim()
            if x1 > x0:
                self.redraw(x0, x1, auto_y=False)

    def apply_x_range(self):
        try:
            x0 = float(self.var_xmin.get().strip())
            x1 = float(self.var_xmax.get().strip())
            if not (self.np.isfinite(x0) and self.np.isfinite(x1)) or x1 <= x0:
                raise ValueError
        except ValueError:
            self.var_coord.set("请输入有效的区间（左 < 右）")
            return
        self.redraw(x0, x1, auto_y=not self.equal_aspect, center_origin=self.equal_aspect)

    def fit_y(self):
        if self.equal_aspect:
            self.equal_aspect = False
            self.b_aspect.configure(text="1:1 等比: 关", tone="blue", fg=TEXT)
        x0, x1 = self.ax.get_xlim()
        self.redraw(x0, x1, auto_y=True)

    def toggle_aspect(self):
        self.equal_aspect = not self.equal_aspect
        self.b_aspect.configure(text="1:1 等比: 开" if self.equal_aspect else "1:1 等比: 关",
                                tone="sakura" if self.equal_aspect else "blue",
                                fg=SAKURA_TEXT if self.equal_aspect else TEXT)
        x0, x1 = self.ax.get_xlim()
        self.redraw(x0, x1, auto_y=not self.equal_aspect, center_origin=self.equal_aspect)

    def toggle_grid(self):
        self.show_grid = not self.show_grid
        if self.show_grid:
            self.ax.grid(True, which="major", color="#e8eef6", linewidth=0.85)
        else:
            self.ax.grid(False)
        self.b_grid.configure(text="网格: 开" if self.show_grid else "网格: 关",
                              tone="sakura" if self.show_grid else "blue",
                              fg=SAKURA_TEXT if self.show_grid else MUTED)
        self.canvas.draw()

    def reset(self):
        self.equal_aspect = True
        self.ax.set_aspect("auto")
        self.b_aspect.configure(text="1:1 等比: 开", tone="sakura", fg=SAKURA_TEXT)
        self._hide_crosshair()
        try:
            self.redraw(-10.0, 10.0, center_origin=True)
        except Exception as ex:
            from tkinter import messagebox
            messagebox.showerror("无法生成图像", "这个式子无法当作函数绘图：%s" % ex, parent=self.root)

    # ---- 交互：缩放 / 平移 / 悬停准星 ----
    def zoom(self, event):
        if event.inaxes is not self.ax or event.xdata is None or event.ydata is None:
            return
        factor = 1 / 1.22 if event.button == "up" else 1.22
        xa, xb = self.ax.get_xlim()
        ya, yb = self.ax.get_ylim()
        nx0 = event.xdata + (xa - event.xdata) * factor
        nx1 = event.xdata + (xb - event.xdata) * factor
        ny0 = event.ydata + (ya - event.ydata) * factor
        ny1 = event.ydata + (yb - event.ydata) * factor
        if nx1 - nx0 < 1e-12 or nx1 - nx0 > 1e12:
            return
        self.redraw(nx0, nx1, ylim=(ny0, ny1))

    def press(self, event):
        if event.inaxes is not self.ax or event.button != 1:
            return
        bbox = self.ax.bbox
        self.panning = (event.x, event.y, self.ax.get_xlim(), self.ax.get_ylim(),
                        max(1.0, bbox.width), max(1.0, bbox.height))
        self._hide_crosshair()

    def motion(self, event):
        if self.panning:
            x_px, y_px, (xa, xb), (ya, yb), bw, bh = self.panning
            dx = -(event.x - x_px) / bw * (xb - xa)
            dy = -(event.y - y_px) / bh * (yb - ya)
            self.redraw(xa + dx, xb + dx, ylim=(ya + dy, yb + dy))
            return
        if event.inaxes is not self.ax or event.xdata is None:
            self._hide_crosshair()
            return
        x = float(event.xdata)
        try:
            with self.np.errstate(all="ignore"):
                y = float(self.f(x))
        except Exception:
            self._hide_crosshair()
            return
        if self.np.isfinite(y):
            self.cross_v.set_xdata([x, x])
            self.cross_h.set_ydata([y, y])
            self.dot.set_data([x], [y])
            self.cross_v.set_visible(True)
            self.cross_h.set_visible(True)
            self.dot.set_visible(True)
            self.var_coord.set(f"{self.var} = {x:.4g} ,  {self.dep_label} = {y:.4g}")
            self.canvas.draw_idle()
        else:
            self._hide_crosshair()
            self.var_coord.set(f"{self.var} = {x:.4g} ,  无定义")

    def release(self, event):
        self.panning = None

    def _hide_crosshair(self):
        if self.cross_v.get_visible() or self.dot.get_visible():
            self.cross_v.set_visible(False)
            self.cross_h.set_visible(False)
            self.dot.set_visible(False)
            self.canvas.draw_idle()

    def _on_leave(self, event):
        self.panning = None
        self._hide_crosshair()
        self.var_coord.set("滚轮缩放 · 拖动平移 · 双击复位")

    # ---- 导出 ----
    def _rgba(self):
        from PIL import Image
        was_vis = self.cross_v.get_visible()
        if was_vis:
            self.cross_v.set_visible(False)
            self.cross_h.set_visible(False)
            self.dot.set_visible(False)
        self.canvas.draw()
        img = Image.fromarray(self.np.asarray(self.canvas.buffer_rgba()))
        if was_vis:
            self.cross_v.set_visible(True)
            self.cross_h.set_visible(True)
            self.dot.set_visible(True)
            self.canvas.draw_idle()
        return img

    def copy_image(self):
        img = self._rgba()
        set_clipboard_image(img, dib_bg=(245, 247, 251))
        self.ed._say("图像已复制，可直接 Ctrl+V 粘贴到聊天框", OK_GREEN)

    def save_image(self):
        from tkinter import filedialog
        path = filedialog.asksaveasfilename(defaultextension=".png", initialfile="graph.png",
                                            filetypes=[("PNG 图片", "*.png")], parent=self.root, title="保存图像")
        if path:
            self._rgba().save(path, "PNG")
            self.ed._say("已保存: " + path, OK_GREEN)


def app_ch(app):
    return int(CELL_H * app.scale)


def main():
    if "--self-test" in sys.argv:
        out_path = sys.argv[sys.argv.index("--self-test") + 1]
        res = []
        try:
            for t in ("1", r"\frac{1}{}", r"A=\begin{bmatrix}1 & 2 \\ 3 & 4\end{bmatrix}"):
                im = render_latex(t, color=(0, 0, 0))
                assert im.width > 0 and im.height > 0
                res.append(f"PNG_OK:{t}:{im.size}")
            im_w = render_latex("x+1", color=(255, 255, 255))
            assert im_w.width > 0
            res.append(f"PNG_WHITE_OK:{im_w.size}")
            root = tk.Tk()
            app = App(root)
            app.root.withdraw()
            app.open_editor()
            app.editor.root.withdraw()
            gw = GraphWindow(app.editor, "x", "x", "x")
            gw.root.update()
            gim = gw._rgba()
            assert gim.width > 0 and gim.height > 0
            res.append(f"GRAPH_OK:{gim.size}")
            root.destroy()
            res.append("SELF_TEST_PASS")
        except Exception:
            res.append("SELF_TEST_FAIL:\n" + traceback.format_exc())
        with open(out_path, "w", encoding="utf-8") as f:
            f.write("\n".join(res))
        return
    layout_out = None
    if "--dump-layout" in sys.argv:
        layout_out = sys.argv[sys.argv.index("--dump-layout") + 1]
    try:
        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(1)
        except Exception:
            pass
        root = tk.Tk()
        app = App(root, layout_out)
        if "--tab" in sys.argv:
            root.after(100, lambda: app.nb.select(app.tab_names.index(sys.argv[sys.argv.index("--tab") + 1])))
        if "--open-editor" in sys.argv:
            root.after(500, app.open_editor)
        if "--ed-tab" in sys.argv:
            name = sys.argv[sys.argv.index("--ed-tab") + 1]
            root.after(900, lambda: app.editor.nb.select([t[0] for t in app.editor.sym_tabs].index(name)))
        if "--plot" in sys.argv:
            if "--open-editor" not in sys.argv:
                root.after(500, app.open_editor)
            txt = sys.argv[sys.argv.index("--plot") + 1]
            root.after(1200, lambda: (app.editor.insert_text(txt), app.editor._plot_function()))
        root.mainloop()
    except Exception:
        log_error()


if __name__ == "__main__":
    main()
