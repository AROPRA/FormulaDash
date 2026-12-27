#![windows_subsystem = "windows"]

mod ast;
mod autocomplete;
mod d2d;
mod expr_eval;
mod math_layout;
mod symbols;
mod ui_editor;
mod ui_graph;
mod ui_main;
mod ui_orb;
mod win32_ops;

use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, TranslateMessage, MSG};

fn run_self_test(out_path: &str) -> Result<(), String> {
    let gfx = d2d::Gfx::new();
    let mut log = Vec::new();
    log.push(format!("UI_FONT={}", gfx.ui_font));
    log.push(format!("MATH_FONT={}", gfx.math_font));

    // 1. Test AST -> LaTeX + OMML + Direct2D WIC PNG export (single digit, empty frac, matrix, cases, physics/EE)
    let samples: Vec<(&str, ast::Container)> = vec![
        ("digit1", ast::text_cont("1")),
        ("empty_frac", vec![ast::Elem::Text(String::new()), ast::Elem::Node(Box::new(ast::Node::Frac { num: ast::text_cont("1"), den: ast::empty_cont() })), ast::Elem::Text(String::new())]),
        ("matrix2x2", vec![ast::Elem::Text("A=".into()), ast::Elem::Node(Box::new(ast::Node::new_matrix(2, 2, ast::MatrixEnv::BMatrix))), ast::Elem::Text(String::new())]),
        ("cases2", vec![ast::Elem::Text(String::new()), ast::Elem::Node(Box::new(ast::Node::new_cases(2, Some(ast::text_cont("x + y = 3"))))), ast::Elem::Text(String::new())]),
        ("phys_ee", ast::text_cont("ℏω + R₁∥R₂ + U∠φ")),
    ];
    for (name, cont) in samples {
        let tex = ast::container_to_latex(&cont);
        let omml = ast::container_to_omml(&cont);
        let (w, h, _rgba, png, _bg) = math_layout::render_formula_png(&gfx, &cont, 0)
            .ok_or_else(|| format!("PNG failed for {name}"))?;
        if png.len() < 100 || omml.is_empty() || tex.is_empty() {
            return Err(format!("Bad render for {name}"));
        }
        if let Some(dir) = std::path::Path::new(out_path).parent() {
            if name == "phys_ee" || name == "cases2" {
                let _ = std::fs::write(dir.join(format!("rs_{name}.png")), &png);
            }
        }
        log.push(format!("OK:{name}:png={w}x{h}({}B):tex={tex}", png.len()));
    }

    // 2. Test autocomplete
    for tok in ["fx", "x2", "sin", "cases", "mat", "hbar", "jw", "pi"] {
        let items = autocomplete::suggest_formulas(tok, 8);
        if items.is_empty() {
            return Err(format!("Empty autocomplete for {tok}"));
        }
        log.push(format!("AC:{tok}->{}", items[0].preview));
    }

    // 3. Test expression evaluator (semicircle + sinc)
    let e1 = expr_eval::Expr::parse("sqrt(9 - x^2)")?;
    if (e1.eval(0.0) - 3.0).abs() > 1e-6 {
        return Err("Eval sqrt(9-x^2) failed".into());
    }
    let e2 = expr_eval::Expr::parse("2sin(x)/x")?;
    if !e2.eval(1.0).is_finite() {
        return Err("Eval 2sin(x)/x failed".into());
    }
    if let Some(dir) = std::path::Path::new(out_path).parent() {
        if let Some(png) = ui_main::render_templates_preview_png(&gfx) {
            let _ = std::fs::write(dir.join("rs_main_templates.png"), png);
        }
    }
    log.push("EXPR_OK".into());
    log.push("SELF_TEST_PASS".into());
    std::fs::write(out_path, log.join("\n")).map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--self-test") {
        let out = args.get(i + 1).map(|s| s.as_str()).unwrap_or("self_test_rs.txt");
        if let Err(e) = run_self_test(out) {
            let _ = std::fs::write(out, format!("SELF_TEST_FAIL: {e}"));
            std::process::exit(1);
        }
        return;
    }

    let gfx = d2d::Gfx::new();
    let _main_hwnd = ui_main::create_main_window(&gfx);

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
