//! 分享卡 PNG 生成（macOS 分享面板用）：事件摘要光栅化为图片，
//! 对应 H5 里 canvas→PNG 的那份卡片图——微信扩展读不了临时文件 URL，
//! 必须给 NSImage 喂内存里的完整 PNG。

use fontdue::Font;

use crate::calendar;
use crate::data::Event;

const W: u32 = 900;
const H: u32 = 420;
const BG: [u8; 3] = [0x12, 0x14, 0x1B];
const ACCENT: [u8; 3] = [0xC9, 0x55, 0x3F];
const TEXT: [u8; 3] = [0xE8, 0xE6, 0xE1];
const SECONDARY: [u8; 3] = [0xA8, 0xA4, 0x9B];

/// 按候选路径找带 CJK 的单字体 TTF
fn load_font() -> Result<Font, String> {
    const CANDIDATES: [&str; 3] = [
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "/System/Library/Fonts/Supplemental/Songti.ttc", // fontdue 不支持 ttc，仅占位报错
    ];
    for path in CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(f) = Font::from_bytes(
                bytes,
                fontdue::FontSettings {
                    collection_index: 0,
                    load_substitutions: true,
                },
            ) {
                return Ok(f);
            }
        }
    }
    Err("no CJK font found".into())
}

/// 逐字符光栅化一行文字，blit 到画布；返回新 x 起点
fn draw_line(
    canvas: &mut [u8],
    font: &Font,
    text: &str,
    px: f32,
    x0: u32,
    y0: u32,
    color: [u8; 3],
) {
    let mut pen_x: i32 = x0 as i32;
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, px);
        let gx: i32 = pen_x + metrics.xmin;
        let gy: i32 = y0 as i32 - metrics.ymin; // ymin 常为负，字形自基线向上
        let mw = (metrics.width.max(1)) as i32;
        for (i, alpha) in bitmap.iter().enumerate() {
            if *alpha == 0 {
                continue;
            }
            let px_x = gx + i as i32 % mw;
            let px_y = gy + i as i32 / mw;
            if px_x < 0 || px_y < 0 || px_x >= W as i32 || px_y >= H as i32 {
                continue;
            }
            let idx = ((px_y as u32 * W + px_x as u32) * 4) as usize;
            for k in 0..3 {
                canvas[idx + k] = (u16::from(canvas[idx + k])
                    * (255 - u16::from(*alpha))
                    / 255
                    + u16::from(color[k]) * u16::from(*alpha) / 255)
                    as u8;
            }
            canvas[idx + 3] = canvas[idx + 3].max(*alpha);
        }
        pen_x += metrics.advance_width.round() as i32;
    }
}

/// 事件 → 分享卡 PNG（RGBA bytes）
#[must_use]
pub fn share_png(ev: &Event) -> Vec<u8> {
    let mut canvas = vec![0u8; (W * H * 4) as usize];
    for px in canvas.chunks_exact_mut(4) {
        px[0] = BG[0];
        px[1] = BG[1];
        px[2] = BG[2];
        px[3] = 255;
    }
    let Ok(font) = load_font() else {
        // 无字体也要出图：纯色卡（含 logo 色条），微信至少能收到一张图
        return canvas_to_png(&canvas);
    };
    // 左侧强调竖条
    for y in 0..H {
        for x in 0..14 {
            let idx = ((y * W + x) * 4) as usize;
            canvas[idx] = ACCENT[0];
            canvas[idx + 1] = ACCENT[1];
            canvas[idx + 2] = ACCENT[2];
        }
    }
    // 顶部 kicker
    draw_line(&mut canvas, &font, "丰盛华人浸信会 · 主日讲道", 26.0, 56, 70, SECONDARY);
    // 标题（超长截断）
    let mut title = ev.title.clone();
    while title.chars().count() > 18 {
        title.pop();
    }
    draw_line(&mut canvas, &font, &title, 58.0, 56, 140, TEXT);
    // 时间行
    let same_day = calendar::key_of(ev.start) == calendar::key_of(ev.end);
    let time_text = if same_day {
        format!(
            "{}月{}日（{}）{}",
            &calendar::key_of(ev.start)[5..7].parse::<u32>().unwrap_or(0),
            &calendar::key_of(ev.start)[8..].parse::<u32>().unwrap_or(0),
            ["日", "一", "二", "三", "四", "五", "六"]
                [calendar::weekday_from_key(&calendar::key_of(ev.start))],
            calendar::time_of(ev.start)
        )
    } else {
        format!(
            "{}月{}日 – {}月{}日",
            &calendar::key_of(ev.start)[5..7].parse::<u32>().unwrap_or(0),
            &calendar::key_of(ev.start)[8..].parse::<u32>().unwrap_or(0),
            &calendar::key_of(ev.end)[5..7].parse::<u32>().unwrap_or(0),
            &calendar::key_of(ev.end)[8..].parse::<u32>().unwrap_or(0)
        )
    };
    draw_line(&mut canvas, &font, &time_text, 32.0, 56, 240, ACCENT);
    if !ev.subtitle.is_empty() {
        draw_line(&mut canvas, &font, &ev.subtitle, 28.0, 56, 296, SECONDARY);
    }
    if !ev.location.is_empty() {
        draw_line(&mut canvas, &font, &ev.location, 28.0, 56, 348, SECONDARY);
    }
    canvas_to_png(&canvas)
}

fn canvas_to_png(rgba: &[u8]) -> Vec<u8> {
    let img = image::RgbaImage::from_raw(W, H, rgba.to_vec()).expect("canvas size");
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("png encode");
    out.into_inner()
}
