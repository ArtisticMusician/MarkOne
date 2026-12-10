//! MarkOne — dual-pane Markdown reader/editor with editable preview.
//! Zero crates.io dependencies: built on `o3gui` WebView2 + `o3svg` / `o3com` / `o3error`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod config;
mod json;
mod markdown;
mod ui_assets;

#[cfg(target_os = "windows")]
mod platform;
#[cfg(target_os = "windows")]
mod webview_host;

fn main() {
    let initial_file = std::env::args_os()
        .nth(1)
        .filter(|a| !a.is_empty())
        .map(std::path::PathBuf::from);

    #[cfg(target_os = "windows")]
    {
        if let Err(e) = platform::run(initial_file) {
            eprintln!("MarkOne failed: {e}");
            std::process::exit(1);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial_file;
        let html = ui_assets::build_ui_html();
        println!("MarkOne UI generated ({} bytes).", html.len());
    }
}
