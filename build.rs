//! Build script for MarkOne:
//! 1. Locates an x64 `WebView2Loader.dll` and copies it beside the compiled executable.
//! 2. Rasterizes `assets/MarkOne_icon.svg` into a multi-resolution `.ico` and compiles it into
//!    a Windows `.res` resource linked into `markone.exe`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn is_x64_pe(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    if bytes.len() < 64 || &bytes[0..2] != b"MZ" {
        return false;
    }
    let pe_offset = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]) as usize;
    if pe_offset + 6 > bytes.len() || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return false;
    }
    let machine = u16::from_le_bytes([bytes[pe_offset + 4], bytes[pe_offset + 5]]);
    machine == 0x8664
}

fn find_webview2_loader(manifest_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![manifest_dir.join("WebView2Loader.dll")];

    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(&local_app_data)
                .join("PowerToys")
                .join("WebView2Loader.dll"),
        );
        candidates.push(
            PathBuf::from(&local_app_data)
                .join("PowerToys")
                .join("WinUI3Apps")
                .join("WebView2Loader.dll"),
        );
    }

    candidates.push(PathBuf::from(
        r"C:\Program Files\Common Files\Adobe\Microsoft\EdgeWebView\WebView2Loader.dll",
    ));
    candidates.push(PathBuf::from(
        r"C:\Program Files\Logi\LogiPluginService\WebView2Loader.dll",
    ));

    candidates.into_iter().find(|p| p.is_file() && is_x64_pe(p))
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(output) = Command::new("where").arg("rc.exe").output() {
        if output.status.success() {
            if let Some(first) = String::from_utf8_lossy(&output.stdout).lines().next() {
                let p = PathBuf::from(first.trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|d| d.path().join("x64").join("rc.exe")))
            .filter(|p| p.is_file())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest);
        }
    }
    None
}

fn build_dib_entry(svg_xml: &str, size: u32) -> Result<Vec<u8>, String> {
    let mut scene = o3svg::SvgScene::from_svg(svg_xml, size, size)
        .map_err(|e| format!("SvgScene::from_svg({size}) failed: {e:?}"))?;
    scene.render();
    let fb = scene.framebuffer();
    let expected = (size * size) as usize;
    if fb.len() != expected {
        return Err(format!("Unexpected framebuffer size for {size}px icon"));
    }

    let and_row_bytes = ((size as usize + 31) / 32) * 4;
    let and_size = and_row_bytes * size as usize;
    let xor_size = expected * 4;
    let mut buf = Vec::with_capacity(40 + xor_size + and_size);

    // BITMAPINFOHEADER (40 bytes)
    buf.extend_from_slice(&40u32.to_le_bytes()); // biSize
    buf.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    buf.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    buf.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    buf.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    buf.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    buf.extend_from_slice(&((xor_size + and_size) as u32).to_le_bytes()); // biSizeImage
    buf.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    buf.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    buf.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    buf.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // Bottom-up 32-bit BGRA pixel rows
    for y in (0..size as usize).rev() {
        let row_start = y * size as usize;
        for x in 0..size as usize {
            let px = fb[row_start + x];
            let a = ((px >> 24) & 0xFF) as u8;
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            buf.extend_from_slice(&[b, g, r, a]);
        }
    }

    // Zeroed 1-bpp AND mask
    buf.resize(buf.len() + and_size, 0);
    Ok(buf)
}

fn write_ico(svg_xml: &str, out_ico: &Path) -> Result<(), String> {
    let sizes = [16u32, 32, 48, 256];
    let mut images = Vec::with_capacity(sizes.len());
    for s in sizes {
        images.push((s, build_dib_entry(svg_xml, s)?));
    }

    let count = images.len() as u16;
    let mut ico = Vec::new();
    // ICONDIR (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + (count as u32) * 16;
    for (s, data) in &images {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        ico.push(dim); // bWidth
        ico.push(dim); // bHeight
        ico.push(0); // bColorCount
        ico.push(0); // bReserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        ico.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes()); // dwBytesInRes
        ico.extend_from_slice(&offset.to_le_bytes()); // dwImageOffset
        offset += data.len() as u32;
    }

    for (_, data) in images {
        ico.extend_from_slice(&data);
    }

    fs::write(out_ico, ico).map_err(|e| format!("Failed to write {}: {e}", out_ico.display()))
}

fn compile_exe_icon(manifest_dir: &Path, out_dir: &Path) {
    let svg_path = manifest_dir.join("assets").join("MarkOne_icon.svg");
    let Ok(svg_xml) = fs::read_to_string(&svg_path) else {
        println!("cargo:warning=assets/MarkOne_icon.svg not found; skipping exe icon");
        return;
    };

    let ico_path = out_dir.join("markone.ico");
    if let Err(e) = write_ico(&svg_xml, &ico_path) {
        println!("cargo:warning={e}");
        return;
    }

    let rc_path = out_dir.join("markone.rc");
    if let Err(e) = fs::write(&rc_path, "1 ICON \"markone.ico\"\r\n") {
        println!("cargo:warning=failed to write markone.rc: {e}");
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; skipping exe icon resource");
        return;
    };

    let res_path = out_dir.join("markone.res");
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .current_dir(out_dir)
        .status();

    match status {
        Ok(s) if s.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(s) => {
            println!("cargo:warning=rc.exe exited with status {s}");
        }
        Err(e) => {
            println!("cargo:warning=failed to run rc.exe: {e}");
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=assets/MarkOne_icon.svg");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());

    compile_exe_icon(&manifest_dir, &out_dir);

    // OUT_DIR is target/<profile>/build/<pkg>-<hash>/out -> 3 parents up is target/<profile>
    let Some(target_dir) = out_dir.ancestors().nth(3) else {
        return;
    };

    let dest = target_dir.join("WebView2Loader.dll");
    if let Some(src) = find_webview2_loader(&manifest_dir) {
        let should_copy = match (fs::metadata(&src), fs::metadata(&dest)) {
            (Ok(s), Ok(d)) => s.len() != d.len(),
            (Ok(_), Err(_)) => true,
            _ => false,
        };
        if should_copy {
            if let Err(err) = fs::copy(&src, &dest) {
                println!(
                    "cargo:warning=failed to copy WebView2Loader.dll from {} to {}: {}",
                    src.display(),
                    dest.display(),
                    err
                );
            }
        }
    } else {
        println!(
            "cargo:warning=WebView2Loader.dll (x64) not found; ensure WebView2Loader.dll is beside MarkOne.exe at runtime"
        );
    }
}
