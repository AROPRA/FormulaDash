# -*- mode: python ; coding: utf-8 -*-

EXCLUDES = [
    # 仅排除确定未使用的其他 GUI 框架与重型第三方包（保留全部 Python 标准库避免依赖缺失）
    'PyQt5', 'PyQt6', 'PySide2', 'PySide6', 'wx', 'gi', 'gtk',
    'IPython', 'jupyter', 'scipy', 'pandas', 'sympy', 'cv2', 'torch',
    'yaml', 'tzdata', 'idlelib', 'turtledemo',
    # matplotlib / numpy / PIL 未使用的重型子模块
    'matplotlib.tests', 'matplotlib.testing', 'matplotlib.backends.backend_pdf',
    'matplotlib.backends.backend_ps', 'matplotlib.backends.backend_svg',
    'matplotlib.backends.backend_pgf', 'matplotlib.backends.backend_cairo',
    'matplotlib.backends.backend_webagg', 'matplotlib.backends.backend_nbagg',
    'matplotlib.backends.backend_qt', 'matplotlib.backends.backend_qtagg',
    'matplotlib.backends.backend_wx', 'matplotlib.backends.backend_gtk3',
    'matplotlib.backends.backend_gtk4',
    'numpy.tests', 'numpy.testing', 'numpy.f2py', 'numpy.distutils',
    'PIL._avif', 'PIL.AvifImagePlugin', 'PIL._webp', 'PIL.WebPImagePlugin',
    'PIL._imagingft', 'PIL._imagingcms', 'PIL._imagingmorph', 'PIL._imagingmath',
]

a = Analysis(
    ['../formula_pad.py'],
    pathex=[],
    binaries=[],
    datas=[('app.ico', '.')],
    hiddenimports=[],
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=EXCLUDES,
    noarchive=False,
    optimize=1,
)

# 过滤未使用的二进制插件（AVIF / WebP / PIL FreeType / qhull）
DROP_BIN = ('_avif', '_webp', '_imagingft', '_imagingcms', '_imagingmorph', '_qhull')
a.binaries = [b for b in a.binaries if not any(k in b[0].lower() for k in DROP_BIN)]

# 过滤未使用的 matplotlib 字体（保留 cm* 数学字体与 DejaVuSans.ttf）及示例/多余资源
def _keep_data(entry):
    dst = entry[0].replace('\\', '/').lower()
    if dst.startswith('matplotlib/mpl-data/sample_data/'):
        return False
    if dst.startswith('matplotlib/mpl-data/images/'):
        return False
    if dst.startswith('matplotlib/mpl-data/fonts/ttf/'):
        fname = dst.rsplit('/', 1)[-1]
        if fname.startswith('cm') or fname in ('dejavusans.ttf', 'lastresorthe-regular.ttf'):
            return True
        return False
    if dst.startswith('matplotlib/mpl-data/fonts/afm/') or dst.startswith('matplotlib/mpl-data/fonts/pdfcorefonts/'):
        return False
    if dst.startswith('_tcl_data/tzdata/') or dst.startswith('_tcl_data/msgs/') or dst.startswith('_tk_data/demos/') or dst.startswith('_tk_data/msgs/'):
        return False
    return True

a.datas = [d for d in a.datas if _keep_data(d)]

pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    a.binaries,
    a.datas,
    [],
    name='FormulaDash',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=True,
    upx_exclude=[],
    runtime_tmpdir=None,
    console=False,
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
    icon=['app.ico'],
)
