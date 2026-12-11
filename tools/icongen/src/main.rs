//! 从 assets/icon.svg、assets/icon-small.svg 生成全部图标资源：
//!   assets/icon.ico                 多尺寸 ICO（16–256，PNG 编码）→ build.rs 嵌入 exe
//!   ui/icon.png                     窗口图标（256）
//!   package/Assets/*.png            稀疏包（Win11 右键菜单）所需 logo
//!   assets/preview.png              浅色/深色背景下各尺寸预览
//!
//! 运行：cargo run -p icongen --release

use resvg::{tiny_skia, usvg};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn load(path: &Path) -> usvg::Tree {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    usvg::Tree::from_data(&data, &usvg::Options::default(), &usvg::Resolvers::default()).expect("parse svg")
}

fn render(tree: &usvg::Tree, size: u32) -> tiny_skia::Pixmap {
    let mut pm = tiny_skia::Pixmap::new(size, size).unwrap();
    let s = size as f32 / tree.size().width().max(tree.size().height());
    resvg::render(tree, tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    pm
}

/// 在 size×size 透明画布中央以 inner 尺寸绘制（用于带留白的商店 logo）
fn render_padded(tree: &usvg::Tree, size: u32, inner: u32) -> tiny_skia::Pixmap {
    let mut pm = tiny_skia::Pixmap::new(size, size).unwrap();
    let s = inner as f32 / tree.size().width().max(tree.size().height());
    let off = (size - inner) as f32 / 2.0;
    resvg::render(tree, tiny_skia::Transform::from_scale(s, s).post_translate(off, off), &mut pm.as_mut());
    pm
}

fn write_ico(path: &Path, images: &[(u32, Vec<u8>)]) {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        let b = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[b, b, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    std::fs::write(path, out).unwrap();
}

fn main() {
    let root = root();
    let big = load(&root.join("assets/icon.svg"));
    let small = load(&root.join("assets/icon-small.svg"));
    let pick = |s: u32| if s <= 32 { &small } else { &big };

    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let images: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&s| (s, render(pick(s), s).encode_png().unwrap())).collect();
    write_ico(&root.join("assets/icon.ico"), &images);
    std::fs::write(root.join("ui/icon.png"), &images.last().unwrap().1).unwrap();

    let pkg = root.join("package/Assets");
    std::fs::create_dir_all(&pkg).unwrap();
    render(pick(44), 44).save_png(pkg.join("Square44x44Logo.png")).unwrap();
    render_padded(&big, 150, 110).save_png(pkg.join("Square150x150Logo.png")).unwrap();
    render(&big, 50).save_png(pkg.join("StoreLogo.png")).unwrap();

    // 预览图：上排浅色背景，下排深色背景
    let pad = 24u32;
    let width: u32 = sizes.iter().map(|s| s + pad).sum::<u32>() + pad;
    let row_h = 256 + 2 * pad;
    let mut sheet = tiny_skia::Pixmap::new(width, row_h * 2).unwrap();
    for (row, color) in [(0u32, tiny_skia::Color::from_rgba8(243, 243, 243, 255)), (1, tiny_skia::Color::from_rgba8(32, 32, 32, 255))] {
        let rect = tiny_skia::Rect::from_xywh(0.0, (row * row_h) as f32, width as f32, row_h as f32).unwrap();
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(color);
        sheet.fill_rect(rect, &paint, tiny_skia::Transform::identity(), None);
        let mut x = pad;
        for &s in &sizes {
            let icon = render(pick(s), s);
            let y = row * row_h + pad + (256 - s) / 2;
            sheet.draw_pixmap(x as i32, y as i32, icon.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
            x += s + pad;
        }
    }
    sheet.save_png(root.join("assets/preview.png")).unwrap();
    println!("图标已生成：assets/icon.ico, ui/icon.png, package/Assets/*.png, assets/preview.png");
}
