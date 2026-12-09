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
                    scale: 40.0,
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
        let gy: i32 = y0 as i32 - (metrics.ymin + metrics.height as i32); // 位图顶 = 基线 -（ymin+高）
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

// ============ H5 buildCardImage 同款活动卡（720px 白底）============

const CW: u32 = 720;
const PAD: u32 = 48;
const INK: [u8; 3] = [0x3A, 0x2E, 0x26];
const MUT: [u8; 3] = [0x8A, 0x7A, 0x6B];
const SOFT: [u8; 3] = [0xF8, 0xF5, 0xF0];
const LN: [u8; 3] = [0xE8, 0xDF, 0xCB];
const ACC: [u8; 3] = [0x9A, 0x34, 0x12];

/// 量宽（fontdue advance 累加）
fn measure(font: &Font, text: &str, px: f32) -> f32 {
    text.chars()
        .map(|ch| font.rasterize(ch, px).0.advance_width)
        .sum()
}

/// 按宽折行（H5 shareWrap：超行数截断）
fn wrap_line(font: &Font, text: &str, px: f32, maxw: f32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut w = 0.0;
    for ch in text.chars() {
        let cw = font.rasterize(ch, px).0.advance_width;
        if w + cw > maxw && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            w = 0.0;
            if lines.len() == max_lines {
                return lines;
            }
        }
        cur.push(ch);
        w += cw;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// 画布（宽 cw、行 y 为基线）上逐字 blit
fn blit_line(
    canvas: &mut [u8],
    cw: u32,
    ch: u32,
    font: &Font,
    text: &str,
    px: f32,
    x0: u32,
    y0: u32,
    color: [u8; 3],
) {
    let mut pen_x: i32 = x0 as i32;
    for chx in text.chars() {
        let (metrics, bitmap) = font.rasterize(chx, px);
        let gx: i32 = pen_x + metrics.xmin;
        let gy: i32 = y0 as i32 - (metrics.ymin + metrics.height as i32); // 位图顶 = 基线 -（ymin+高）
        let mw = (metrics.width.max(1)) as i32;
        for (i, alpha) in bitmap.iter().enumerate() {
            if *alpha == 0 {
                continue;
            }
            let px_x = gx + i as i32 % mw;
            let px_y = gy + i as i32 / mw;
            if px_x < 0 || px_y < 0 || px_x >= cw as i32 || px_y >= ch as i32 {
                continue;
            }
            let idx = ((px_y as u32 * cw + px_x as u32) * 4) as usize;
            for k in 0..3 {
                canvas[idx + k] = (u16::from(canvas[idx + k]) * (255 - u16::from(*alpha))
                    / 255
                    + u16::from(color[k]) * u16::from(*alpha) / 255)
                    as u8;
            }
            canvas[idx + 3] = canvas[idx + 3].max(*alpha);
        }
        pen_x += metrics.advance_width.round() as i32;
    }
}

/// 圆角矩形填充（含 alpha 混合）
fn rounded_rect(canvas: &mut [u8], cw: u32, chh: u32, r: egui::Rect, rad: f32, color: [u8; 3]) {
    let (x0, y0) = (r.left() as i32, r.top() as i32);
    let (x1, y1) = (r.right() as i32, r.bottom() as i32);
    for py in y0.max(0)..y1.min(chh as i32) {
        for px in x0.max(0)..x1.min(cw as i32) {
            // 圆角判定：四角内切圆外则跳过
            let (qx, qy) = (px as f32, py as f32);
            let corners = [
                (r.left() + rad, r.top() + rad),
                (r.right() - rad, r.top() + rad),
                (r.left() + rad, r.bottom() - rad),
                (r.right() - rad, r.bottom() - rad),
            ];
            let outside = corners.iter().any(|&(ccx, ccy)| {
                let in_corner_zone = (qx < r.left() + rad || qx > r.right() - rad)
                    && (qy < r.top() + rad || qy > r.bottom() - rad);
                let dx = qx - ccx;
                let dy = qy - ccy;
                in_corner_zone && (dx * dx + dy * dy > rad * rad)
            });
            if outside {
                continue;
            }
            let idx = ((py as u32 * cw + px as u32) * 4) as usize;
            for k in 0..3 {
                canvas[idx + k] = color[k];
            }
            canvas[idx + 3] = 255;
        }
    }
}

/// 图片（RGBA）blit，可带圆角半径；等比缩放由调用方先做好
fn blit_img(
    canvas: &mut [u8],
    cw: u32,
    chh: u32,
    img: &image::RgbaImage,
    x0: u32,
    y0: u32,
    rad: f32,
) {
    let (iw, ih) = img.dimensions();
    for py in 0..ih {
        for pxx in 0..iw {
            let tx = x0 + pxx;
            let ty = y0 + py;
            if tx >= cw || ty >= chh {
                continue;
            }
            // 圆角判定
            let rad = rad.min(iw as f32 / 2.0).min(ih as f32 / 2.0);
            let inside_corner = |cond: bool, ccx: f32, ccy: f32| {
                if !cond {
                    return false;
                }
                let dx = pxx as f32 - ccx;
                let dy = py as f32 - ccy;
                dx * dx + dy * dy > rad * rad
            };
            let skip = inside_corner(pxx < rad as u32, rad as f32, rad as f32)
                || inside_corner(pxx >= iw - rad as u32, iw as f32 - rad as f32, rad as f32)
                || inside_corner(py < rad as u32, rad as f32, ih as f32 - rad as f32)
                || inside_corner(py >= ih - rad as u32, iw as f32 - rad as f32, ih as f32 - rad as f32);
            if skip {
                continue;
            }
            let idx = ((ty * cw + tx) * 4) as usize;
            let src = img.get_pixel(pxx, py).0;
            let alpha = src[3];
            for k in 0..3 {
                canvas[idx + k] = (u16::from(canvas[idx + k]) * (255 - u16::from(alpha))
                    / 255
                    + u16::from(src[k]) * u16::from(alpha)
                    / 255)
                    as u8;
            }
            canvas[idx + 3] = canvas[idx + 3].max(alpha);
        }
    }
}

/// SimHei 经 fontdue 的 en-dash/全角逗号基线异常，统一换安全字符
fn sanitize(s: &str) -> String {
    s.replace("\u{2013}", "-")
        .replace("\u{2014}", "-")
        .replace("\u{FF0C}", ", ")
}

fn shade(mut rgb: [u8; 3], f: f32) -> [u8; 3] {
    rgb.iter_mut().for_each(|c| *c = (*c as f32 * f) as u8);
    rgb
}

/// 事件 → H5 buildCardImage 同款活动卡 PNG（720 白底：渐变头带/大日期/双卡/节目单/logo+QR 页脚）
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn card_png(ev: &Event, poster: Option<Vec<u8>>) -> Vec<u8> {
    let Ok(font) = load_font() else {
        return Vec::new();
    };
    let key = calendar::key_of(ev.start);
    let col = [
        ev.color.r(),
        ev.color.g(),
        ev.color.b(),
    ];
    let sub = ev.subtitle.clone();
    let day_num = key[8..].trim_start_matches('0').to_owned();
    let month_num = key[5..7].trim_start_matches('0').to_owned();
    let mon_txt = format!(
        "{}月{}",
        month_num,
        if sub.is_empty() { String::new() } else { format!(" · {sub}") }
    );
    let cw = CW - PAD * 2;
    // hero 文案
    let mut meta_txt = sanitize(&format!(
        "{} {}{}{}",
        key.replace('-', "/"),
        crate::ui::time_span(ev),
        if ev.location.is_empty() { String::new() } else { format!(" · {}", ev.location) },
        crate::ui::mode_suffix(ev),
    ));
    // H5 fitLine：超宽截断加 …
    while measure(&font, &meta_txt, 22.0) > cw as f32 && meta_txt.chars().count() > 4 {
        meta_txt.pop();
        if measure(&font, &format!("{meta_txt}…"), 22.0) <= cw as f32 {
            meta_txt.push('…');
            break;
        }
    }
    let title_lines = wrap_line(&font, &sanitize(&ev.title), 33.0, cw as f32 - 100.0, 2);
    let day_w = measure(&font, &day_num, 66.0);
    let main_h = 66.0f32.max(title_lines.len() as f32 * 44.0);
    let hero_h = 38.0 + 28.0 + 16.0 + main_h + 14.0 + 28.0 + 32.0;
    // 节目单（主日敬拜）
    let prd = if ev.title.contains("主日敬拜") {
        app_worship(&key)
    } else {
        None
    };
    let mut prog_h = 0.0f32;
    let mut prog_first: Vec<String> = Vec::new();
    let mut prog_rows_rendered: Vec<(bool, String, String, String, bool, bool)> = Vec::new(); // (table, t, item, who, hi, ind)
    if let Some((first, rows)) = &prd {
        prog_first = wrap_line(&font, &sanitize(first), 25.0, cw as f32 - 48.0, 2);
        prog_h = 24.0 + prog_first.len() as f32 * 38.0 + 6.0 + 8.0;
        for r in rows {
            match r {
                crate::ui::ProgRow::Table { t, item, who } => {
                    prog_h += 34.0 + 12.0;
                    prog_rows_rendered.push((true, t.clone(), item.clone(), who.clone(), false, false));
                }
                crate::ui::ProgRow::Full { txt, hi, muted, ind } => {
                    let lns = wrap_line(&font, &sanitize(txt), 24.0, cw as f32 - 48.0, 2);
                    prog_h += lns.len() as f32 * 34.0 + 12.0;
                    prog_rows_rendered.push((
                        false,
                        String::new(),
                        sanitize(&txt.clone()),
                        String::new(),
                        *hi,
                        *ind,
                    ));
                    let _ = lns;
                    let _ = muted;
                }
            }
        }
        prog_h += 8.0;
    }
    // 双卡
    let v_time = sanitize(&format!("{} {}", key.replace('-', "/"), crate::ui::time_span(ev)));
    let v_loc = sanitize(&if ev.location.is_empty() { "—".to_owned() } else { ev.location.clone() });
    let ct_w = ((cw - 20) / 2) as f32;
    let t_lines = wrap_line(&font, &v_time, 24.0, ct_w - 44.0, 2);
    let l_lines = wrap_line(&font, &v_loc, 24.0, ct_w - 44.0, 2);
    let card_h = 20.0 + 28.0 + 6.0 + t_lines.len().max(l_lines.len()) as f32 * 34.0 + 20.0;
    // 海报（非节目单活动才有）
    let pic = poster.as_ref().map(|b| image::load_from_memory(b).ok()).flatten();
    let pic = pic.map(|d| d.to_rgba8());
    let (pic_w, pic_h) = pic.as_ref().map_or((0.0, 0.0), |img| {
        let (iw, ih) = img.dimensions();
        let max_w = (CW - PAD * 2).min(624) as f32;
        let max_h = 360.0;
        let sc = (max_w / iw as f32).min(max_h / ih as f32);
        (iw as f32 * sc, ih as f32 * sc)
    });
    let pic_h = if pic_h < 60.0 { 0.0 } else { pic_h };
    let pic_w = if pic_h == 0.0 { 0.0 } else { pic_w };
    let qr_size = 116u32;
    let foot_h = 40.0 + qr_size as f32 + 76.0;
    let total_h = (hero_h
        + if pic_h > 0.0 { pic_h + 24.0 } else { 24.0 }
        + card_h
        + 16.0
        + if prog_h > 0.0 { prog_h + 16.0 } else { 0.0 }
        + foot_h) as u32
        + 16;
    let mut canvas = vec![255u8; (CW * total_h * 4) as usize]; // 白底
    let chh = total_h;
    // 头带渐变（event color → shade .72，135°近似：左上→右下逐行插值）
    let dark = shade(col, 0.72);
    for y in 0..(hero_h as u32) {
        let t = y as f32 / hero_h;
        let row = [0; 2];
        let _ = row;
        for x in 0..CW {
            let tx = x as f32 / CW as f32;
            let k = (tx + t) / 2.0;
            let idx = ((y * CW + x) * 4) as usize;
            for kk in 0..3 {
                canvas[idx + kk] = (col[kk] as f32 * (1.0 - k) + dark[kk] as f32 * k) as u8;
            }
        }
    }
    // hero 文字
    blit_line(&mut canvas, CW, chh, &font, &meta_txt, 22.0, PAD, 38 + 18, [255, 255, 255]);
    let my_top = 38.0 + 28.0 + 16.0;
    blit_line(
        &mut canvas,
        CW,
        chh,
        &font,
        &day_num,
        66.0,
        PAD,
        (my_top + main_h / 2.0 + 14.0) as u32, // 中线基线近似
        [255, 255, 255],
    );
    for (i, ln) in title_lines.iter().enumerate() {
        let yy = my_top + main_h / 2.0 + 14.0 - (title_lines.len() as f32 - 1.0 - i as f32) * 44.0;
        blit_line(
            &mut canvas,
            CW,
            chh,
            &font,
            ln,
            33.0,
            PAD + day_w as u32 + 20,
            yy as u32,
            [255, 255, 255],
        );
    }
    blit_line(
        &mut canvas,
        CW,
        chh,
        &font,
        &mon_txt,
        22.0,
        PAD,
        (hero_h - 32.0 + 8.0) as u32,
        [255, 255, 255],
    );
    let mut y = hero_h + 24.0;
    // 海报：等比缩放进 624×360 框内居中（H5 同款；blit 前必须缩放，原图会盖满整卡）
    if let Some(img) = &pic {
        if pic_h > 0.0 {
            let scaled = image::imageops::resize(
                img,
                pic_w as u32,
                pic_h as u32,
                image::imageops::FilterType::Lanczos3,
            );
            let px = PAD + ((cw as f32 - pic_w) / 2.0) as u32;
            blit_img(&mut canvas, CW, chh, &scaled, px, y as u32, 14.0);
            y += pic_h + 24.0;
        } else {
            y += 24.0;
        }
    } else {
        y += 24.0;
    }
    // 双卡
    let r_time = egui::Rect::from_min_size(egui::pos2(PAD as f32, y), egui::vec2(ct_w, card_h));
    let r_loc = egui::Rect::from_min_size(
        egui::pos2(PAD as f32 + ct_w + 20.0, y),
        egui::vec2(ct_w, card_h),
    );
    rounded_rect(&mut canvas, CW, chh, r_time, 12.0, SOFT);
    rounded_rect(&mut canvas, CW, chh, r_loc, 12.0, SOFT);
    blit_line(&mut canvas, CW, chh, &font, "时间", 22.0, PAD + 22, (y + 40.0) as u32, MUT);
    blit_line(
        &mut canvas,
        CW,
        chh,
        &font,
        "地点",
        22.0,
        PAD + ct_w as u32 + 42,
        (y + 40.0) as u32,
        MUT,
    );
    for (i, ln) in t_lines.iter().enumerate() {
        blit_line(&mut canvas, CW, chh, &font, ln, 24.0, PAD + 22, (y + 74.0) as u32 + (i as f32 * 34.0) as u32, INK);
    }
    for (i, ln) in l_lines.iter().enumerate() {
        blit_line(
            &mut canvas,
            CW,
            chh,
            &font,
            ln,
            24.0,
            PAD + ct_w as u32 + 42,
            (y + 74.0) as u32 + (i as f32 * 34.0) as u32,
            INK,
        );
    }
    y += card_h + 16.0;
    // 节目单
    if prog_h > 0.0 {
        let pr = egui::Rect::from_min_size(egui::pos2(PAD as f32, y), egui::vec2(cw as f32, prog_h));
        rounded_rect(&mut canvas, CW, chh, pr, 12.0, SOFT);
        let px0 = PAD + 24;
        let mut pyy = y + 24.0;
        for (i, ln) in prog_first.iter().enumerate() {
            blit_line(&mut canvas, CW, chh, &font, ln, 25.0, px0, (pyy + 20.0) as u32 + (i as f32 * 38.0) as u32, ACC);
        }
        pyy += prog_first.len() as f32 * 38.0 + 14.0;
        for (ri, r) in prog_rows_rendered.iter().enumerate() {
            if ri > 0 {
                // 行分隔线
                let sy = (pyy - 6.0) as u32;
                for xx in px0..(px0 + cw - 48) {
                    let idx = ((sy * CW + xx) * 4) as usize;
                    for k in 0..3 {
                        canvas[idx + k] = LN[k];
                    }
                }
            }
            let (table, t, item, who, hi, ind) = (r.0, &r.1, &r.2, &r.3, r.4, r.5);
            if table {
                blit_line(&mut canvas, CW, chh, &font, &sanitize(t), 24.0, px0, (pyy + 20.0) as u32, MUT);
                blit_line(&mut canvas, CW, chh, &font, &sanitize(item), 24.0, px0 + 190, (pyy + 20.0) as u32, INK);
                blit_line(&mut canvas, CW, chh, &font, &sanitize(who), 24.0, px0 + 330, (pyy + 20.0) as u32, INK);
                pyy += 34.0 + 12.0;
            } else {
                let ccol = if hi { ACC } else { INK };
                let xx = px0 + if ind { 26 } else { 0 };
                blit_line(&mut canvas, CW, chh, &font, &sanitize(item), 24.0, xx, (pyy + 20.0) as u32, ccol);
                pyy += 34.0 + 12.0;
            }
            let _ = who;
        }
        y += prog_h + 16.0;
    }
    // 页脚：分隔线 + logo 左 + QR 右
    let sy = (y + 10.0) as u32;
    for xx in PAD..(CW - PAD) {
        let idx = ((sy * CW + xx) * 4) as usize;
        for k in 0..3 {
            canvas[idx + k] = 0xEE;
        }
    }
    let fy = y + 30.0;
    if let Ok(logo_bytes) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "\\icons\\logo.png")) {
        if let Ok(img) = image::load_from_memory(&logo_bytes) {
            let img = img.to_rgba8();
            let (iw, ih) = img.dimensions();
            let sc = (230.0 / iw as f32).min(165.0 / ih as f32);
            let nw = (iw as f32 * sc) as u32;
            let nh = (ih as f32 * sc) as u32;
            let resized = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Lanczos3);
            blit_img(
                &mut canvas,
                CW,
                chh,
                &resized,
                PAD + (230 - nw) / 2,
                (fy + 12.0) as u32 + (165 - nh) / 2,
                0.0,
            );
        }
    }
    // QR
    let url = format!("https://cal.livemessenger.win/?ev={}", ev.id);
    if let Ok(code) = qrcode::QrCode::new(url.as_bytes()) {
        let n = code.width();
        let colors = code.to_colors();
        let n = n as u32;
        let q = qr_size / n;
        let off = (qr_size - q * n) / 2;
        let qx = CW - PAD - qr_size - 10;
        let qy = (fy + 12.0) as u32;
        for yy in qy..(qy + qr_size + 20) {
            for xx in qx..(qx + qr_size + 20) {
                let idx = ((yy * CW + xx) * 4) as usize;
                canvas[idx] = 255;
                canvas[idx + 1] = 255;
                canvas[idx + 2] = 255;
            }
        }
        for rr in 0..n {
            for cc in 0..n {
                let dark_m = matches!(colors[(rr * n + cc) as usize], qrcode::Color::Dark);
                if !dark_m {
                    continue;
                }
                let x0m = qx + off + cc * q;
                let y0m = qy + 10 + off + rr * q;
                for yy in y0m..(y0m + q) {
                    for xx in x0m..(x0m + q) {
                        if xx >= CW {
                            continue;
                        }
                        let idx = ((yy * CW + xx) * 4) as usize;
                        for k in 0..3 {
                            canvas[idx + k] = 0x1C;
                        }
                    }
                }
            }
        }
        let tip = "扫码看活动详情";
        let tw2 = measure(&font, tip, 21.0);
        blit_line(
            &mut canvas,
            CW,
            chh,
            &font,
            tip,
            21.0,
            ((CW - PAD) as f32 - tw2).round() as u32,
            (fy + qr_size as f32 + 58.0) as u32,
            MUT,
        );
    }
    let img = image::RgbaImage::from_raw(CW, chh, canvas).expect("canvas size");
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("png encode");
    out.into_inner()
}

/// 主日节目单（ui::prog_rows 需要 Worship map——通过全局静态注入，避免把 app 拉进 share）
static WORSHIP: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();

pub fn set_worship(m: std::collections::HashMap<String, String>) {
    let _ = WORSHIP.set(m);
}

#[allow(clippy::type_complexity)]
fn app_worship(key: &str) -> Option<(String, Vec<crate::ui::ProgRow>)> {
    WORSHIP.get()?.get(key).map(|t| crate::ui::prog_rows(t))
}

/// 分享入口：生成卡片 PNG → 图片进剪贴板（H5 桌面「复制图片去微信粘贴」同路径）
pub fn share_to_clipboard(ev: &Event) -> Result<(), String> {
    // 海报：非主日敬拜且带图时拉取（主日敬拜卡带节目单，无海报，秒出）
    let poster = if !ev.title.contains("主日敬拜") && !ev.image.is_empty() {
        crate::data::http_get(&ev.image, 20, 10 << 20).ok()
    } else {
        None
    };
    let png = card_png(ev, poster);
    if png.is_empty() {
        return Err("no font".into());
    }
    let img = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    let data = arboard::ImageData {
        width: w as usize,
        height: h as usize,
        bytes: std::borrow::Cow::Owned(img.into_raw()),
    };
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_image(data).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn card_png_worship_smoke() {
        // 真 dump + 真节目单 → 生成卡片存盘目视（无 dump 时跳过）
        let Ok(text) = std::fs::read_to_string("E:/site/tmp-transcribe/ev.json") else {
            return;
        };
        let evs = crate::data::parse(&text).expect("parse");
        let ev = evs
            .iter()
            .find(|e| e.title.contains("主日敬拜") && crate::calendar::key_of(e.start) == "2026-12-13")
            .expect("worship event");
        let m = crate::data::fetch_worship().expect("worship");
        super::set_worship(m);
        let png = super::card_png(ev, None);
        std::fs::write("E:/site/tmp-transcribe/card-test.png", &png).expect("write");
    }
}

#[cfg(test)]
mod diag {
    #[test]
    fn glyph_diag() {
        let f = super::load_font().expect("font");
        let s = "A-B A–B A，B A·B 14:00";
        for ch in s.chars() {
            let (m, _) = f.rasterize(ch, 40.0);
            println!("'{}' ymin={} advance={}", ch, m.ymin, m.advance_width);
        }
        let s2 = super::sanitize("A–B，C·D 14:00 – 17:00");
        println!("sanitized: {s2}");
        assert!(s2.contains('-'));
    }
}

#[cfg(test)]
mod poster_test {
    #[test]
    fn card_png_poster_smoke() {
        // 非 worship + 海报：确认缩放不溢出
        let Ok(text) = std::fs::read_to_string("E:/site/tmp-transcribe/ev.json") else {
            return;
        };
        let evs = crate::data::parse(&text).expect("parse");
        let ev = evs
            .iter()
            .find(|e| !e.title.contains("主日敬拜") && !e.image.is_empty() && crate::calendar::key_of(e.start) == "2026-12-03")
            .expect("poster event");
        let poster = crate::data::http_get(&ev.image, 20, 10 << 20).ok();
        let png = super::card_png(ev, poster);
        std::fs::write("E:/site/tmp-transcribe/card-poster.png", &png).expect("write");
    }
}
