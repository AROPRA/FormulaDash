use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr;
use std::thread;
use std::time::Duration;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, GlobalFree, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId, AttachThreadInput};
use windows::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_OVERWRITEPROMPT, OPENFILENAMEW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, keybd_event, KEYEVENTF_KEYUP, VK_CONTROL, VK_INSERT, VK_LEFT, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClassNameW, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, LoadImageW, SendMessageW, SetForegroundWindow, SetWindowLongW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG,
    ICON_SMALL, IMAGE_ICON, LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_MINIMIZE, SW_RESTORE, WM_SETICON, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MINIMIZEBOX, WS_SYSMENU,
};

use crate::ast::build_word_omml_pkg;

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn round_corners(hwnd: HWND) {
    unsafe {
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}

pub fn tint_caption(hwnd: HWND, bg_rgb: u32, fg_rgb: u32) {
    // Convert 0xRRGGBB -> COLORREF 0x00BBGGRR
    let to_cref = |c: u32| ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF);
    unsafe {
        let bg = to_cref(bg_rgb);
        let fg = to_cref(fg_rgb);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &bg as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &fg as *const _ as *const _, 4);
    }
}

pub fn apply_window_icon(hwnd: HWND) {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            let sm_w = GetSystemMetrics(SM_CXSMICON).max(16);
            let sm_h = GetSystemMetrics(SM_CYSMICON).max(16);
            let bg_w = GetSystemMetrics(SM_CXICON).max(48);
            let bg_h = GetSystemMetrics(SM_CYICON).max(48);
            let res_id = PCWSTR(1usize as *const u16);
            if let Ok(h_sm) = LoadImageW(hinst, res_id, IMAGE_ICON, sm_w, sm_h, LR_SHARED) {
                SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(h_sm.0 as isize));
            }
            if let Ok(h_bg) = LoadImageW(hinst, res_id, IMAGE_ICON, bg_w, bg_h, LR_SHARED) {
                SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(h_bg.0 as isize));
            }
        }
    }
}

pub fn enable_taskbar_minimize(hwnd: HWND) {
    unsafe {
        let ws = GetWindowLongW(hwnd, GWL_STYLE);
        SetWindowLongW(hwnd, GWL_STYLE, ws | (WS_MINIMIZEBOX.0 | WS_SYSMENU.0) as i32);
    }
}

pub fn set_noactivate(hwnd: HWND, on: bool, taskbar: bool) {
    unsafe {
        let mut ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if taskbar {
            ex = (ex & !WS_EX_TOOLWINDOW.0) | WS_EX_APPWINDOW.0;
        } else {
            ex = (ex & !WS_EX_APPWINDOW.0) | WS_EX_TOOLWINDOW.0;
        }
        if on {
            ex |= WS_EX_NOACTIVATE.0;
        } else {
            ex &= !WS_EX_NOACTIVATE.0;
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex as i32);
    }
}

pub fn set_topmost(hwnd: HWND, on: bool) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn minimize_window(hwnd: HWND) {
    unsafe { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
}

pub fn restore_window(hwnd: HWND) {
    unsafe { let _ = ShowWindow(hwnd, SW_RESTORE); }
}

pub fn is_iconic(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

pub fn is_valid_window(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && unsafe { IsWindow(hwnd).as_bool() }
}

pub fn window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 { return String::new(); }
        let mut buf = vec![0u16; (len + 1) as usize];
        let n = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

pub fn window_class(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

pub fn is_valid_target(hwnd: HWND) -> bool {
    if !is_valid_window(hwnd) { return false; }
    let cls = window_class(hwnd);
    !matches!(
        cls.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow" | "Xaml_WindowedPopupClass"
            | "ForegroundStaging" | "MultitaskingViewFrame"
    )
}

pub fn foreground_other_window() -> Option<(HWND, String)> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() { return None; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == GetCurrentProcessId() || !is_valid_target(fg) {
            return None;
        }
        Some((fg, window_title(fg)))
    }
}

pub fn force_foreground(hwnd: HWND) -> bool {
    if !is_valid_window(hwnd) { return false; }
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let fg = GetForegroundWindow();
        let t_fg = if !fg.0.is_null() { GetWindowThreadProcessId(fg, None) } else { 0 };
        let t_me = GetCurrentThreadId();
        let attached = t_fg != 0 && t_fg != t_me && AttachThreadInput(t_me, t_fg, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let ok = SetForegroundWindow(hwnd).as_bool();
        if attached {
            let _ = AttachThreadInput(t_me, t_fg, false);
        }
        ok
    }
}

pub fn is_hotkey_ctrl_alt_k() -> bool {
    unsafe {
        (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0
            && (GetAsyncKeyState(0x12) as u16 & 0x8000) != 0
            && (GetAsyncKeyState(0x4B) as u16 & 0x8000) != 0
    }
}

pub fn send_paste(shift_insert: bool) {
    unsafe {
        if shift_insert {
            keybd_event(VK_SHIFT.0 as u8, 0, Default::default(), 0);
            keybd_event(VK_INSERT.0 as u8, 0, Default::default(), 0);
            keybd_event(VK_INSERT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_SHIFT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        } else {
            keybd_event(VK_CONTROL.0 as u8, 0, Default::default(), 0);
            keybd_event(b'V', 0, Default::default(), 0);
            keybd_event(b'V', 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_CONTROL.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

pub fn send_left(count: usize) {
    unsafe {
        for _ in 0..count {
            keybd_event(VK_LEFT.0 as u8, 0, Default::default(), 0);
            keybd_event(VK_LEFT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

unsafe fn set_clip_bytes(fmt: u32, bytes: &[u8]) -> bool {
    let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
    let p = GlobalLock(h);
    if p.is_null() {
        let _ = GlobalFree(h);
        return false;
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
    let _ = GlobalUnlock(h);
    if SetClipboardData(fmt, windows::Win32::Foundation::HANDLE(h.0)).is_err() {
        let _ = GlobalFree(h);
        return false;
    }
    true
}

pub fn set_clipboard_text(text: &str) -> bool {
    let w = to_wide(text);
    let bytes = unsafe { std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2) };
    for _ in 0..5 {
        unsafe {
            if OpenClipboard(HWND::default()).is_ok() {
                let _ = EmptyClipboard();
                let ok = set_clip_bytes(CF_UNICODETEXT, bytes);
                let _ = CloseClipboard();
                return ok;
            }
        }
        thread::sleep(Duration::from_millis(35));
    }
    false
}

/// Writes BOTH CF_DIB (for WeChat/QQ/Word/PPT) and "PNG" (for transparent Electron/browser apps).
pub fn set_clipboard_image(width: u32, height: u32, rgba: &[u8], bg: (u8, u8, u8), png_bytes: &[u8]) -> bool {
    // Build 32-bit bottom-up BGRA BITMAPINFOHEADER + pixels composited on bg for CF_DIB
    let mut dib = Vec::with_capacity(40 + (width * height * 4) as usize);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(width as i32).to_le_bytes());
    dib.extend_from_slice(&(height as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&((width * height * 4) as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height).rev() {
        let row = (y * width * 4) as usize;
        for x in 0..width {
            let i = row + (x * 4) as usize;
            let (r, g, b, a) = (rgba[i] as u32, rgba[i + 1] as u32, rgba[i + 2] as u32, rgba[i + 3] as u32);
            let inv = 255 - a;
            let cr = ((r * a + bg.0 as u32 * inv) / 255) as u8;
            let cg = ((g * a + bg.1 as u32 * inv) / 255) as u8;
            let cb = ((b * a + bg.2 as u32 * inv) / 255) as u8;
            dib.extend_from_slice(&[cb, cg, cr, 255]);
        }
    }

    let png_fmt_name = to_wide("PNG");
    let cf_png = unsafe { RegisterClipboardFormatW(PCWSTR(png_fmt_name.as_ptr())) };

    for _ in 0..5 {
        unsafe {
            if OpenClipboard(HWND::default()).is_ok() {
                let _ = EmptyClipboard();
                let mut ok = set_clip_bytes(CF_DIB, &dib);
                if cf_png != 0 && !png_bytes.is_empty() {
                    ok = set_clip_bytes(cf_png, png_bytes) || ok;
                }
                let _ = CloseClipboard();
                return ok;
            }
        }
        thread::sleep(Duration::from_millis(35));
    }
    false
}

pub fn save_png_dialog(owner: HWND, default_name: &str) -> Option<String> {
    let mut file_buf = vec![0u16; 520];
    let def_w = to_wide(default_name);
    let n = def_w.len().min(file_buf.len());
    file_buf[..n].copy_from_slice(&def_w[..n]);
    let filter = to_wide("PNG 图片 (*.png)\0*.png\0所有文件 (*.*)\0*.*\0");
    let title = to_wide("保存高清公式图片");
    let def_ext = to_wide("png");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT,
        ..Default::default()
    };
    unsafe {
        if GetSaveFileNameW(&mut ofn).as_bool() {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            return Some(String::from_utf16_lossy(&file_buf[..end]));
        }
    }
    None
}

// ============================================================================
// Z-Order Office/WPS Detector + 2-Layer Office Import (Word OMML + PPT/Excel PNG)
// ============================================================================
#[derive(Clone, Debug)]
pub struct OfficeWin {
    pub hwnd: isize,
    pub iconic: bool,
    pub cls: String,
    pub title: String,
}

pub fn list_office_windows_zorder() -> Vec<OfficeWin> {
    struct Ctx {
        my_pid: u32,
        normal: Vec<OfficeWin>,
        iconic: Vec<OfficeWin>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == ctx.my_pid {
            return BOOL(1);
        }
        let title = window_title(hwnd);
        if title.is_empty() {
            return BOOL(1);
        }
        let cls = window_class(hwnd);
        let tl = title.to_ascii_lowercase();
        let cl = cls.to_ascii_lowercase();
        let is_off = matches!(cl.as_str(), "opusapp" | "pptframeclass" | "xlmain")
            || tl.contains("wps") || tl.contains("powerpoint") || tl.contains("microsoft word") || tl.contains("excel")
            || tl.contains(".doc") || tl.contains(".ppt") || tl.contains(".xls")
            || title.contains("演示") || title.contains("文字") || title.contains("表格");
        if is_off {
            let ic = IsIconic(hwnd).as_bool();
            let item = OfficeWin { hwnd: hwnd.0 as isize, iconic: ic, cls, title };
            if ic { ctx.iconic.push(item); } else { ctx.normal.push(item); }
        }
        BOOL(1)
    }
    let mut ctx = Ctx { my_pid: unsafe { GetCurrentProcessId() }, normal: Vec::new(), iconic: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.normal.extend(ctx.iconic);
    ctx.normal
}

fn classify_office_win(w: &OfficeWin) -> Option<&'static str> {
    let tl = w.title.to_ascii_lowercase();
    let cl = w.cls.to_ascii_lowercase();
    if cl == "pptframeclass" || tl.contains(".ppt") || tl.contains("powerpoint") || tl.contains("wpp")
        || w.title.contains("演示") || w.title.contains("幻灯片")
    {
        return Some("ppt");
    }
    if cl == "xlmain" || tl.contains(".xls") || tl.contains("excel") || w.title.contains("工作簿") || w.title.contains("表格") {
        return Some("excel");
    }
    if (cl == "opusapp" && !tl.contains("wps")) || tl.contains(".doc") || tl.contains("microsoft word") || w.title.contains("文字") {
        return Some("word");
    }
    None
}

fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            _ => o.push(ch),
        }
    }
    o
}

pub fn insert_to_office(
    omml_inner: &str,
    png_w: u32,
    png_h: u32,
    rgba: &[u8],
    bg: (u8, u8, u8),
    png_bytes: &[u8],
    shift_insert: bool,
) -> (bool, String) {
    let tmp_dir = std::env::temp_dir();
    let tmp_xml = tmp_dir.join("formuladash_rs_omml.xml");
    let tmp_png = tmp_dir.join("formuladash_rs_office.png");
    let tmp_meta = tmp_dir.join("formuladash_rs_meta.json");

    let z_wins = list_office_windows_zorder();
    let top_win = z_wins.first().cloned();
    let expected = top_win.as_ref().and_then(classify_office_win).unwrap_or("");

    let _ = std::fs::write(&tmp_xml, build_word_omml_pkg(omml_inner));
    let _ = std::fs::write(&tmp_png, png_bytes);

    let mut wins_json = String::from("[");
    for (i, w) in z_wins.iter().enumerate() {
        if i > 0 { wins_json.push(','); }
        wins_json.push_str(&format!(
            "{{\"iconic\":{},\"cls\":\"{}\",\"title\":\"{}\"}}",
            if w.iconic { "true" } else { "false" },
            json_escape(&w.cls),
            json_escape(&w.title)
        ));
    }
    wins_json.push(']');
    let meta_json = format!("{{\"expected\":\"{expected}\",\"wins\":{wins_json}}}");
    let _ = std::fs::write(&tmp_meta, meta_json);

    // Scale 3x supersampled PNG nicely for PPT/Excel
    let mut pw = (png_w as f64 * 0.34).max(24.0);
    let mut ph = (png_h as f64 * 0.34).max(18.0);
    if pw > 540.0 { let s = 540.0 / pw; pw *= s; ph *= s; }
    if ph > 220.0 { let s = 220.0 / ph; pw *= s; ph *= s; }

    let s_xml = tmp_xml.to_string_lossy().replace('\'', "''");
    let s_png = tmp_png.to_string_lossy().replace('\'', "''");
    let s_meta = tmp_meta.to_string_lossy().replace('\'', "''");

    let ps = format!(
        r#"$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$xmlPath='{s_xml}'; $pngPath='{s_png}'; $metaPath='{s_meta}'
$pw={pw:.1}; $ph={ph:.1}
$meta = [IO.File]::ReadAllText($metaPath,[Text.Encoding]::UTF8) | ConvertFrom-Json
$expected = [string]$meta.expected
$cands = @()
foreach($p in @('KWPS.Application','Word.Application')){{
  try {{ $a=[Runtime.InteropServices.Marshal]::GetActiveObject($p); if($a -and $a.Documents.Count -gt 0){{
    $nm=''; try {{ $nm=[string]$a.ActiveDocument.Name }} catch {{}}
    $min=$false; try {{ $min=($a.ActiveWindow.WindowState -eq 2) }} catch {{}}
    $cands += [pscustomobject]@{{ kind='word'; app=$a; name=$nm; min=$min }}; break
  }} }} catch {{}}
}}
foreach($p in @('KWPP.Application','PowerPoint.Application')){{
  try {{ $a=[Runtime.InteropServices.Marshal]::GetActiveObject($p); $slide=$null; try {{ $slide=$a.ActiveWindow.View.Slide }} catch {{}}
    if($slide){{
      $nm=''; try {{ $nm=[string]$a.ActivePresentation.Name }} catch {{}}
      $min=$false; try {{ $min=($a.ActiveWindow.WindowState -eq 2) }} catch {{}}
      $cands += [pscustomobject]@{{ kind='ppt'; app=$a; slide=$slide; name=$nm; min=$min }}; break
    }}
  }} catch {{}}
}}
foreach($p in @('KET.Application','Excel.Application')){{
  try {{ $a=[Runtime.InteropServices.Marshal]::GetActiveObject($p); if($a -and $a.Workbooks.Count -gt 0){{
    $nm=''; try {{ $nm=[string]$a.ActiveWorkbook.Name }} catch {{}}
    $min=$false; try {{ $min=($a.ActiveWindow.WindowState -eq -4140) }} catch {{}}
    $cands += [pscustomobject]@{{ kind='excel'; app=$a; name=$nm; min=$min }}; break
  }} }} catch {{}}
}}
if($expected -in @('ppt','excel')){{
  $m = $cands | Where-Object {{ $_.kind -eq $expected }} | Select-Object -First 1
  if(-not $m){{ Write-Output ('FALLBACK_PASTE:' + $expected); exit 0 }}
  $chosen = $m
}} else {{
  if($cands.Count -eq 0){{ Write-Output 'NO_DOC'; exit 0 }}
  $chosen = $null
  function Match-Win($w, $list) {{
    $t=[string]$w.title; $tl=$t.ToLower(); $cl=([string]$w.cls).ToLower()
    foreach($c in $list){{ if($c.name){{ $base=[IO.Path]::GetFileNameWithoutExtension($c.name); if(($c.name.Length -ge 2 -and $t.Contains($c.name)) -or ($base.Length -ge 2 -and $t.Contains($base))){{ return $c }} }} }}
    if($cl -eq 'pptframeclass' -or $tl -match '(\.pptx?|powerpoint|演示|幻灯片|wpp)'){{ $x=$list|Where-Object{{$_.kind -eq 'ppt'}}|Select-Object -First 1; if($x){{return $x}} }}
    if($cl -eq 'xlmain' -or $tl -match '(\.xlsx?|excel|工作簿|表格)'){{ $x=$list|Where-Object{{$_.kind -eq 'excel'}}|Select-Object -First 1; if($x){{return $x}} }}
    if(($cl -eq 'opusapp' -and -not ($tl -match 'wps')) -or $tl -match '(\.docx?|microsoft word|文字)'){{ $x=$list|Where-Object{{$_.kind -eq 'word'}}|Select-Object -First 1; if($x){{return $x}} }}
    return $null
  }}
  foreach($w in @($meta.wins | Where-Object {{ -not $_.iconic }})){{ $chosen = Match-Win $w $cands; if($chosen){{break}} }}
  if(-not $chosen){{ foreach($w in @($meta.wins | Where-Object {{ $_.iconic }})){{ $chosen = Match-Win $w $cands; if($chosen){{break}} }} }}
  if(-not $chosen){{ $chosen = $cands | Where-Object {{ -not $_.min }} | Select-Object -First 1 }}
  if(-not $chosen){{ $chosen = $cands[0] }}
}}
if($chosen.kind -eq 'word'){{
  $xml=[IO.File]::ReadAllText($xmlPath,[Text.Encoding]::UTF8)
  $sel=$chosen.app.Selection; $sel.Range.InsertXML($xml); $sel.Collapse(0)
  Write-Output ('OK_WORD:' + $(if($chosen.name){{$chosen.name}}else{{'Word/WPS 文档'}}))
}} elseif($chosen.kind -eq 'ppt'){{
  $a=$chosen.app; $slide=$chosen.slide
  $sw=960.0; $sh=540.0; try {{ $sw=[double]$a.ActivePresentation.PageSetup.SlideWidth; $sh=[double]$a.ActivePresentation.PageSetup.SlideHeight }} catch {{}}
  if($sw -le 0){{$sw=960.0}}; if($sh -le 0){{$sh=540.0}}
  $pic=$slide.Shapes.AddPicture($pngPath,0,-1,[math]::Max(20.0,($sw-$pw)/2.0),[math]::Max(20.0,($sh-$ph)/2.0),$pw,$ph)
  try {{ $pic.Select() }} catch {{}}
  Write-Output ('OK_PPT:' + $(if($chosen.name){{$chosen.name}}else{{'PPT 演示文稿'}}))
}} elseif($chosen.kind -eq 'excel'){{
  $a=$chosen.app; $ws=$a.ActiveSheet; $cell=$a.ActiveCell
  $l=if($cell){{[double]$cell.Left}}else{{40.0}}; $t=if($cell){{[double]$cell.Top}}else{{40.0}}
  $null=$ws.Shapes.AddPicture($pngPath,0,-1,$l,$t,$pw,$ph)
  Write-Output ('OK_EXCEL:' + $(if($chosen.name){{$chosen.name}}else{{'Excel/WPS 表格'}}))
}} else {{ Write-Output 'NO_DOC' }}"#
    );

    let out_res = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .creation_flags(0x08000000)
        .output();

    let Ok(output) = out_res else {
        return (false, "无法调用 Office / WPS 接口".into());
    };
    let out = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if let Some(rest) = out.strip_prefix("OK_WORD:") {
        return (true, format!("已导入原生可编辑公式到「{}」", rest.trim()));
    }
    if let Some(rest) = out.strip_prefix("OK_PPT:") {
        return (true, format!("已导入高清公式到 PPT「{}」", rest.trim()));
    }
    if let Some(rest) = out.strip_prefix("OK_EXCEL:") {
        return (true, format!("已导入高清公式到表格「{}」", rest.trim()));
    }
    if out.starts_with("FALLBACK_PASTE:") {
        if let Some(tw) = top_win {
            if set_clipboard_image(png_w, png_h, rgba, bg, png_bytes) {
                let hwnd = HWND(tw.hwnd as *mut _);
                force_foreground(hwnd);
                thread::sleep(Duration::from_millis(220));
                if unsafe { GetForegroundWindow() } == hwnd {
                    send_paste(shift_insert);
                    let kind_cn = if out.ends_with(":ppt") { "PPT" } else { "表格" };
                    let short: String = tw.title.chars().take(26).collect();
                    return (true, format!("已导入高清公式到 {kind_cn}「{short}」"));
                }
            }
            return (false, "已复制高清公式图，切到目标 Office 按 Ctrl+V 即可".into());
        }
    }
    if out == "NO_DOC" {
        return (false, "未检测到已打开的 Word / PPT / Excel（含 WPS）".into());
    }
    let err = String::from_utf8_lossy(&output.stderr);
    let last_line = err.lines().last().unwrap_or("未知错误");
    (false, format!("导入 Office 失败：{}", last_line.chars().take(60).collect::<String>()))
}
