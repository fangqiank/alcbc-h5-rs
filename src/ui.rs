//! UI：对齐 alcbc-tauri 壳内 H5 的完整界面（日历/列表/讲道/关于 + dock + 详情弹窗）
//! 三张基准截图：月历视图、列表视图、讲道重温视图。

use egui::{Align2, Color32, FontId, RichText, ScrollArea, Sense, Stroke, StrokeKind};

use crate::calendar;
use crate::data::Event;
use crate::{App, ThemeMode, View, WN};

// ── 小工具 ──────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy)]
enum St {
    Future,
    Live,
    Done,
}

fn status_of(ev: &Event, now: i64) -> St {
    if now < ev.start {
        St::Future
    } else if now <= ev.end {
        St::Live
    } else {
        St::Done
    }
}

fn day_events(app: &App, key: &str) -> Vec<Event> {
    app.events
        .as_ref()
        .map(|v| {
            v.iter()
                .filter(|e| calendar::key_of(e.start) == key)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn month_events(app: &App) -> Vec<Event> {
    let pre = calendar::month_prefix(app.y, app.m);
    app.events
        .as_ref()
        .map(|v| {
            let mut v: Vec<Event> = v
                .iter()
                .filter(|e| calendar::key_of(e.start).starts_with(&pre))
                .cloned()
                .collect();
            v.sort_by_key(|e| e.start);
            v
        })
        .unwrap_or_default()
}

/// 外链走系统浏览器（对齐 alcbc-tauri on_navigation 行为）；https 白名单：
/// 数据源之外的 URL 一律拒开，防协议滥用
fn open_url(url: &str) {
    if !url.starts_with("https://") {
        eprintln!("[open_url] blocked non-https url: {url}");
        return;
    }
    open_system(url);
}

/// 本地文件/系统目标直开默认应用（ics 临时文件等），不经 https 白名单。
/// Windows 用 explorer 而非 cmd /C start——不经过 shell 解析
fn open_system(target: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

fn header(ui: &mut egui::Ui, c: &crate::theme::Colors, text: &str) {
    // 标题统一雅黑族（main.rs 注册；缺雅黑回落 cjk）
    ui.label(
        RichText::new(text)
            .strong()
            .size(17.0)
            .color(c.text)
            .font(FontId::new(17.0, egui::FontFamily::Name("yahei".into()))),
    );
    ui.add_space(10.0);
}

/// 时间段文本（不含参与方式；H5 listTime）
pub(crate) fn time_span(ev: &Event) -> String {
    let same_day = calendar::key_of(ev.start) == calendar::key_of(ev.end);
    if same_day && !ev.hide_endtime {
        format!(
            "{} – {}",
            calendar::time_of(ev.start),
            calendar::time_of(ev.end)
        )
    } else if same_day {
        calendar::time_of(ev.start)
    } else {
        let k = |ts: i64| {
            let key = calendar::key_of(ts);
            format!(
                "{}月{}日",
                key[5..7].parse::<u32>().unwrap_or(0),
                key[8..].parse::<u32>().unwrap_or(0)
            )
        };
        format!(
            "{} {} – {}",
            k(ev.start),
            calendar::time_of(ev.start),
            k(ev.end)
        )
    }
}

/// 参与方式后缀（H5 modeLabel：线下是常态不标）
pub(crate) fn mode_suffix(ev: &Event) -> String {
    if ev.mode.is_empty() || ev.mode == "线下" {
        String::new()
    } else {
        format!(" · {}", ev.mode)
    }
}

fn time_line(ev: &Event) -> String {
    format!("{}{}", time_span(ev), mode_suffix(ev))
}

// ── 入口 ────────────────────────────────────────────────────

/// 标题栏按钮：细线图标（T3 Code 风）。close=true 为 ✕（悬停红底白线），否则 ─ 最小化
fn window_button(ui: &mut egui::Ui, app: &App, rect: egui::Rect, close: bool) {
    let id = ui
        .scope_id()
        .with(if close { "btn_close" } else { "btn_min" });
    let resp = ui.interact(rect, id, egui::Sense::click());
    let icon = if resp.hovered() {
        if close {
            ui.painter().rect_filled(rect, 4.0, app.colors.danger);
            app.colors.on_accent
        } else {
            ui.painter()
                .rect_filled(rect, 4.0, app.colors.surface_hover);
            app.colors.text
        }
    } else {
        app.colors.secondary
    };
    let s = egui::Stroke::new(1.2, icon);
    let c = rect.center();
    let p = ui.painter();
    if close {
        p.line_segment([c - egui::vec2(5.0, 5.0), c + egui::vec2(5.0, 5.0)], s);
        p.line_segment([c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, -5.0)], s);
    } else {
        p.line_segment([c - egui::vec2(6.0, 0.0), c + egui::vec2(6.0, 0.0)], s);
    }
    if resp.clicked() {
        let cmd = if close {
            egui::ViewportCommand::Close
        } else {
            egui::ViewportCommand::Minimized(true)
        };
        ui.ctx().send_viewport_cmd(cmd);
    }
}

pub fn draw(app: &mut App, ui: &mut egui::Ui) {
    // ── 自绘标题栏（无原生条：与页面同色无缝，右侧细线最小化/关闭，空白区可拖动窗口）
    egui::Panel::top("titlebar")
        .show_separator_line(false)
        .exact_size(34.0)
        .frame(
            egui::Frame::new()
                .fill(app.colors.window)
                .inner_margin(egui::Margin::symmetric(4, 0)),
        )
        .show(ui, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            let drag = ui.interact(
                rect,
                ui.scope_id().with("titlebar_drag"),
                egui::Sense::click_and_drag(),
            );
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            // 左侧标题：应用名 + 版本（同 H5 页头口径）
            ui.painter().text(
                egui::pos2(rect.left() + 8.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("丰盛华人浸信会 · 教会动态 v{}", env!("CARGO_PKG_VERSION")),
                egui::FontId::proportional(13.5),
                app.colors.text,
            );
            let bw = 34.0;
            let cy = rect.center().y;
            let close = egui::Rect::from_min_size(
                egui::pos2(rect.right() - bw, cy - 15.0),
                egui::vec2(bw, 30.0),
            );
            let minimize = egui::Rect::from_min_size(
                egui::pos2(close.left() - bw, cy - 15.0),
                egui::vec2(bw, 30.0),
            );
            window_button(ui, app, minimize, false);
            window_button(ui, app, close, true);
        });
    // 迷你播放器（H5 .pplayer：悬浮 dock 上方，有曲目时常驻）；同 dock 填页面色防黑条
    if app
        .audio
        .meta
        .loaded
        .load(std::sync::atomic::Ordering::Acquire)
    {
        egui::Panel::bottom("player")
            .show_separator_line(false) // H5 无分隔线，默认横线去掉
            .exact_size(76.0)
            .frame(
                egui::Frame::new()
                    .fill(app.colors.window)
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 14,
                        top: 0,
                        bottom: 4,
                    }),
            )
            .show(ui, |ui| player_bar(app, ui));
    }
    // 底部 dock（浮动胶囊，居中）；面板底填页面色——透明会露出 eframe 黑清屏（亮色主题黑条）
    egui::Panel::bottom("dock")
        .show_separator_line(false) // 按钮上方横线 = 面板默认 separator
        .exact_size(64.0)
        .frame(
            egui::Frame::new()
                .fill(app.colors.window)
                .inner_margin(egui::Margin::symmetric(0, 8)),
        )
        .show(ui, |ui| dock(app, ui));

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(app.colors.window)
                .inner_margin(egui::Margin::same(14)),
        )
        .show(ui, |ui| match app.view {
            View::Cal => cal_view(app, ui),
            View::List => list_view(app, ui),
            View::Preach => preach_view(app, ui),
            View::About => about_view(app, ui),
        });

    detail_modal(app, ui.ctx());
}

fn player_bar(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();
    let meta = &app.audio.meta;
    let playing = meta.playing.load(std::sync::atomic::Ordering::Acquire);
    let pos = meta.position.load(std::sync::atomic::Ordering::Acquire);
    let dur = meta.duration.load(std::sync::atomic::Ordering::Acquire);
    let fmt = |s: u32| format!("{:02}:{:02}", s / 60, s % 60);
    // H5 .pplayer：surface 圆角 16 卡，42px accent 圆钮 + 标题 + 进度 + 时间 + ✕
    egui::Frame::new()
        .fill(c.surface)
        .stroke(Stroke::new(1.0, c.card_line))
        .corner_radius(16.0)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (br, br_resp) = ui.allocate_exact_size(egui::vec2(42.0, 42.0), Sense::click());
                {
                    let p = ui.painter();
                    p.circle_filled(br.center(), 21.0, c.accent);
                    draw_play_icon(p, br.center(), playing, c.on_accent);
                }
                if br_resp.clicked() {
                    app.audio.toggle_pause();
                }
                ui.add_space(10.0);
                let title = meta.title.lock().unwrap().clone();
                ui.vertical(|ui| {
                    // 标题行 + ✕ 停止（右缘）
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).size(12.5).strong().color(c.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("✕").size(11.0).color(c.secondary),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                app.audio.stop();
                            }
                        });
                    });
                    // 进度细条 + 时间
                    let w = ui.available_width();
                    let (pb, _) = ui.allocate_exact_size(egui::vec2(w, 3.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(pb, 1.5, c.outline);
                    if dur > 0 {
                        p.rect_filled(
                            egui::Rect::from_min_size(
                                pb.min,
                                egui::vec2(pb.width() * (pos as f32 / dur as f32), 3.0),
                            ),
                            1.5,
                            c.accent,
                        );
                    }
                    p.text(
                        egui::pos2(pb.right(), pb.top() - 1.0),
                        Align2::RIGHT_BOTTOM,
                        if dur > 0 {
                            format!("{} / {}", fmt(pos), fmt(dur))
                        } else {
                            fmt(pos)
                        },
                        FontId::proportional(10.0),
                        c.secondary,
                    );
                });
            });
        });
}

/// 播放/暂停图标（painter 矢量，H5 .pplay SVG 同款造型）
fn draw_play_icon(p: &egui::Painter, center: egui::Pos2, playing: bool, color: Color32) {
    if playing {
        // 双竖杠
        for dx in [-4.5_f32, 4.5] {
            let bar = egui::Rect::from_center_size(
                egui::pos2(center.x + dx, center.y),
                egui::vec2(4.0, 16.0),
            );
            p.rect_filled(bar, 1.5, color);
        }
    } else {
        // 三角
        let tri = [
            egui::pos2(center.x - 5.0, center.y - 9.0),
            egui::pos2(center.x - 5.0, center.y + 9.0),
            egui::pos2(center.x + 9.0, center.y),
        ];
        p.add(egui::Shape::convex_polygon(
            tri.to_vec(),
            color,
            Stroke::NONE,
        ));
    }
}

// ── 底部 dock ───────────────────────────────────────────────

/// 近似 CSS box-shadow：向 (dx,dy) 偏移的多层半透明扩张圆角矩形（egui 无原生阴影）
/// 详情卡小图标（官网同款实心风，15px）：实心主形 + 卡底色镂空细节。
/// kind 0=时钟 1=定位标 2=房形（组织者）；c 为图标中心
fn sck_icon(p: &egui::Painter, c: egui::Pos2, kind: u8, ink: egui::Color32, bg: egui::Color32) {
    match kind {
        0 => {
            p.circle_filled(c, 7.5, ink);
            let st = egui::Stroke::new(1.8, bg);
            p.line_segment([c, c + egui::vec2(0.0, -3.8)], st);
            p.line_segment([c, c + egui::vec2(2.9, 1.6)], st);
        }
        1 => {
            p.circle_filled(c + egui::vec2(0.0, -1.6), 5.6, ink);
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(-4.5, -0.4),
                    c + egui::vec2(4.5, -0.4),
                    c + egui::vec2(0.0, 8.2),
                ],
                ink,
                Stroke::NONE,
            ));
            p.circle_filled(c + egui::vec2(0.0, -1.6), 2.2, bg);
        }
        _ => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(-7.0, -0.5),
                    c + egui::vec2(7.0, -0.5),
                    c + egui::vec2(0.0, -7.2),
                ],
                ink,
                Stroke::NONE,
            ));
            p.rect_filled(
                egui::Rect::from_center_size(c + egui::vec2(0.0, 2.6), egui::vec2(10.5, 7.6)),
                0.0,
                ink,
            );
            p.rect_filled(
                egui::Rect::from_center_size(c + egui::vec2(0.0, 4.4), egui::vec2(2.8, 4.4)),
                0.0,
                bg,
            );
        }
    }
}

fn css_shadow(p: &egui::Painter, rect: egui::Rect, radius: f32, dx: f32, dy: f32, rgba: [u8; 4]) {
    let layers = 4;
    for i in 1..=layers {
        let t = i as f32 / layers as f32;
        let grow = 3.0 * t;
        let off = egui::vec2(dx * t, dy * t);
        let a = (rgba[3] as f32 * (1.0 - 0.75 * t)) as u8;
        let col = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], a);
        p.rect_filled(rect.translate(off).expand(grow), radius + grow, col);
    }
}

fn dock(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();
    ui.with_layout(
        egui::Layout::top_down_justified(egui::Align::Center),
        |ui| {
            ui.add_space(2.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(250.0, 46.0), Sense::hover());
            let pill = egui::Rect::from_center_size(rect.center(), egui::vec2(240.0, 44.0));
            let p = ui.painter();
            // H5 .viewsel 新拟态双影：右上深影 + 左上亮影（明暗两套值照抄 CSS 变量）
            let (nd_dark, nd_light): ([u8; 4], [u8; 4]) = if c.dark {
                ([0, 0, 0, 128], [255, 255, 255, 13]) // rgba(0,0,0,.5) / rgba(255,255,255,.05)
            } else {
                ([148, 160, 181, 92], [255, 255, 255, 102]) // rgba(148,160,181,.36) / rgba(255,255,255,.4)
            };
            css_shadow(p, pill, 22.0, 5.0, 5.0, nd_dark);
            css_shadow(p, pill, 22.0, -5.0, -5.0, nd_light);
            p.rect_filled(pill, 22.0, c.surface);
            p.rect_stroke(
                pill,
                22.0,
                Stroke::new(1.0, c.card_line),
                egui::StrokeKind::Inside,
            );

            let tabs = [
                (View::Cal, Icon::Cal, "日历"),
                (View::List, Icon::List, "列表"),
                (View::Preach, Icon::Mic, "讲道"),
                (View::About, Icon::Info, "关于"),
            ];
            let w = pill.width() / 4.0;
            for (i, (v, icon, _tip)) in tabs.iter().enumerate() {
                let center = egui::pos2(pill.left() + w * (i as f32 + 0.5), pill.center().y);
                let cell = egui::Rect::from_center_size(center, egui::vec2(w - 6.0, 36.0));
                let selected = app.view == *v;
                if selected {
                    // H5 .vind：滑动浮块自身也有双影（浮出 dock 一层）+ accent-soft 底 + 顶部内高光
                    css_shadow(p, cell, 18.0, 6.0, 6.0, nd_dark);
                    css_shadow(p, cell, 18.0, -6.0, -6.0, nd_light);
                    p.rect_filled(cell, 18.0, c.accent_soft);
                    let gloss_a = if c.dark { 36 } else { 117 }; // --vind-gloss .14 / .46
                    p.hline(
                        (cell.left() + 12.0)..=(cell.right() - 12.0),
                        cell.top() + 1.5,
                        (1.5, Color32::from_rgba_unmultiplied(255, 255, 255, gloss_a)),
                    );
                }
                let resp = ui.interact(cell, egui::Id::unique("dock").with(i), Sense::click());
                if resp.clicked() {
                    app.view = *v;
                    if *v == View::Preach {
                        app.start_sermons();
                    }
                }
                if resp.hovered() && !selected {
                    ui.painter()
                        .rect_filled(cell, 18.0, c.surface_hover.gamma_multiply(0.6));
                }
                draw_icon(
                    ui,
                    cell.center(),
                    *icon,
                    if selected { c.accent } else { c.dim },
                );
            }
        },
    );
}

#[derive(Clone, Copy)]
enum Icon {
    Cal,
    List,
    Mic,
    Info,
}

/// dock 图标：逐笔复刻 H5 index.html 的四个 24-viewBox SVG（20px 绘制，stroke 2→1.7）
fn draw_icon(ui: &egui::Ui, center: egui::Pos2, icon: Icon, color: Color32) {
    let p = ui.painter();
    let s = 20.0 / 24.0;
    let m = |vx: f32, vy: f32| egui::pos2(center.x + (vx - 12.0) * s, center.y + (vy - 12.0) * s);
    let st = Stroke::new(1.7, color);
    match icon {
        Icon::Cal => {
            // <rect x="3" y="5" width="18" height="16" rx="3"/>
            p.rect_stroke(
                egui::Rect::from_min_size(m(3.0, 5.0), egui::vec2(18.0 * s, 16.0 * s)),
                2.5,
                st,
                egui::StrokeKind::Inside,
            );
            p.line_segment([m(3.0, 10.0), m(21.0, 10.0)], st); // M3 10h18
            p.line_segment([m(8.0, 3.0), m(8.0, 7.0)], st); // M8 3v4
            p.line_segment([m(16.0, 3.0), m(16.0, 7.0)], st); // M16 3v4
        }
        Icon::List => {
            // 三个圆点 + 三条右横线
            for i in 0..3 {
                let y = 6.0 + i as f32 * 6.0;
                p.circle_filled(m(4.5, y), 1.3, color); // circle r1.6
                p.line_segment([m(9.5, y), m(19.5, y)], st); // M9.5 yh10
            }
        }
        Icon::Mic => {
            // <rect x="9" y="3" width="6" height="11" rx="3"/> 麦克风头
            p.rect_stroke(
                egui::Rect::from_min_size(m(9.0, 3.0), egui::vec2(6.0 * s, 11.0 * s)),
                2.5,
                st,
                egui::StrokeKind::Inside,
            );
            // 弧形支架 M5 11 a7 7 0 0 0 14 0（圆心 (12,11) r7 的下半圆）
            let c0 = m(12.0, 11.0);
            let r = 7.0 * s;
            let n = 14;
            for k in 0..n {
                let a0 = std::f32::consts::PI * k as f32 / n as f32;
                let a1 = std::f32::consts::PI * (k + 1) as f32 / n as f32;
                p.line_segment(
                    [
                        c0 + egui::vec2(r * a0.cos(), r * a0.sin()),
                        c0 + egui::vec2(r * a1.cos(), r * a1.sin()),
                    ],
                    st,
                );
            }
            p.line_segment([m(12.0, 18.0), m(12.0, 21.0)], st); // M12 18v3
        }
        Icon::Info => {
            p.circle_stroke(center, 9.0 * s, st); // circle r9
            p.line_segment([m(12.0, 11.0), m(12.0, 17.0)], st); // M12 11v6
            p.circle_filled(m(12.0, 7.5), 0.8, color); // M12 7.5h.01（i 的点）
        }
    }
}

// ── 日历视图（基准截图 1）─────────────────────────────────

fn cal_view(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();
    header(ui, &c, "活动月历");

    // 月份行（对齐 H5：月历固定显示当月，无翻月导航；跨月只经周条点击）
    ui.label(
        RichText::new(format!("{}年{}月", app.y, app.m))
            .strong()
            .size(21.0)
            .color(c.text)
            .font(FontId::new(21.0, egui::FontFamily::Name("yahei".into()))),
    );
    ui.add_space(8.0);

    let today_key = calendar::key_of(app.now_ts());
    let now = app.now_ts();

    // 本周卡（H5 .weekstrip：surface + 1px line 边 + 圆角 16）
    let wk = calendar::week_keys(&today_key);
    let wk_count: usize = wk.iter().map(|k| day_events(app, k).len()).sum();
    egui::Frame::new()
        .fill(c.surface)
        .stroke(Stroke::new(1.0, c.outline))
        .corner_radius(16.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("本周").strong().size(14.0).color(c.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("本周 {wk_count} 个活动"))
                            .size(11.5)
                            .color(c.secondary),
                    );
                });
            });
            let wlab = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
            let cell_w = (ui.available_width() - 6.0 * 3.0) / 7.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0; // 与 cell_w 的 3px 间隔预算一致，否则末格被截断
                for (i, k) in wk.iter().enumerate() {
                    let evs = day_events(app, k);
                    let is_today = *k == today_key;
                    let is_sel = app.sel.as_deref() == Some(k.as_str());
                    let mut clicked = false;
                    let live = is_today && evs.iter().any(|e| now >= e.start && now <= e.end);
                    week_cell(
                        ui,
                        &c,
                        wlab[i],
                        k,
                        is_today,
                        is_sel,
                        live,
                        &evs,
                        cell_w,
                        &mut clicked,
                    );
                    if clicked {
                        jump_to_key(app, k);
                    }
                }
            });
        });
    ui.add_space(8.0);

    // 月网格（H5 .calcard：surface + 1px line 边 + 圆角 16）
    let mut clicked: Option<String> = None;
    egui::Frame::new()
        .fill(c.surface)
        .stroke(Stroke::new(1.0, c.outline))
        .corner_radius(16.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            let mcw = (ui.available_width() - 6.0 * 6.0) / 7.0;
            let hw = mcw; // 表头与格同宽，避免把 Grid 列撑爆裁掉「六」列
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0; // 与 Grid spacing.x 一致，表头不撑爆列宽
                for w in WN {
                    ui.add_sized(
                        [hw, 14.0],
                        egui::Label::new(RichText::new(w.to_string()).color(c.dim)),
                    );
                }
            });
            // H5 .weekrow：表头下 1px line 分割线
            let lw = ui.available_width();
            let (lr, _) = ui.allocate_exact_size(egui::vec2(lw, 1.0), Sense::hover());
            ui.painter()
                .hline(lr.left()..=lr.right(), lr.center().y, (1.0, c.outline));
            egui::Grid::new("month_grid")
                .num_columns(7)
                .min_col_width(mcw)
                .spacing([6.0, 4.0])
                .show(ui, |ui| {
                    let mut col = 0;
                    for cell in calendar::month_grid(app.y, app.m) {
                        match cell {
                            None => {
                                ui.label("");
                            }
                            Some(k) => {
                                let is_sel = app.sel.as_deref() == Some(k.as_str());
                                month_cell(
                                    ui,
                                    &c,
                                    &k,
                                    &today_key,
                                    is_sel,
                                    mcw,
                                    &day_events(app, &k),
                                    &mut clicked,
                                );
                            }
                        }
                        col += 1;
                        if col % 7 == 0 {
                            ui.end_row();
                        }
                    }
                });
        });
    if let Some(k) = clicked {
        app.sel = Some(k);
    }
    ui.add_space(8.0);

    // 当日活动
    let sel = app.sel.clone().unwrap_or_else(|| today_key.clone());
    let evs = day_events(app, &sel);
    let w = calendar::weekday_from_key(&sel);
    ui.label(
        RichText::new(format!(
            "{}月{}日 · 周{} · {} 个活动",
            sel[5..7].parse::<u32>().unwrap_or(0),
            sel[8..].parse::<u32>().unwrap_or(0),
            WN[w],
            evs.len()
        ))
        .strong()
        .size(13.5)
        .color(c.secondary),
    );
    ui.add_space(6.0);

    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        if evs.is_empty() {
            ui.label(RichText::new("这一天没有活动。").color(c.dim));
            ui.add_space(6.0);
        } else {
            for ev in &evs {
                let mut open = false;
                cal_card(ui, &c, ev, now, &mut open);
                ui.add_space(0.0); // H5 calmode：相邻卡贴合 -1px 并边，成连续列表
                if open {
                    app.detail = Some((*ev).clone());
                    if ev.title.contains("主日敬拜") {
                        app.start_worship();
                    }
                }
            }
        }
        mprog(app, ui);
    });
}

// ── 列表视图（基准截图 2）─────────────────────────────────

fn list_view(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();
    header(ui, &c, &format!("{}年{}月活动列表", app.y, app.m));
    // 拉取失败/未就绪时如实显示（不能让「暂无活动」掩盖失败）
    if app.events.is_none() {
        match &app.error {
            Some(e) => {
                ui.colored_label(c.danger, RichText::new(format!("加载失败：{e}")));
                if ui.button("重试").clicked() {
                    app.error = None;
                    app.start_events();
                }
            }
            None => {
                ui.label(RichText::new("加载中…").color(c.secondary));
                return;
            }
        }
    }
    let now = app.now_ts();
    let today_key = calendar::key_of(now);
    let evs = month_events(app);

    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        if evs.is_empty() {
            ui.label(RichText::new("本月暂无活动。").color(c.dim));
            return;
        }
        // 时间轴（H5 v302 同日多场终稿）：竖轴居中，天卡按 parity 交替左右；
        // 多场天不左右分列，全部卡堆该天常规一侧，首卡=彩底日期头，
        // 其余卡=同厚纯色带，卡间 12px，共享同一节点
        let mut days: Vec<(String, Vec<&Event>)> = Vec::new();
        for ev in &evs {
            let k = calendar::key_of(ev.start);
            match days.last_mut() {
                Some((lk, v)) if *lk == k => v.push(ev),
                _ => days.push((k, vec![ev])),
            }
        }
        let w = ui.available_width();
        // H5 v313：窗口 420 < 767 → 窄屏档轴距 10px（卡贴轴多留内容宽度）
        const AXIS_GAP: f32 = 14.0;
        let cw = w / 2.0 - AXIS_GAP; // H5 .tl-day width:calc(50% - 24px)（窄屏 10px）
        let axis_x = ui.cursor().left() + w / 2.0;
        // 间距全部显式控制（H5：日期头/色带与卡体连体无缝，卡间 12px，天间 22px）
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut nodes: Vec<(f32, Color32, bool)> = Vec::new(); // (天顶 y，首场色，是否今天)
        let mut heads: Vec<(egui::Rect, bool, Color32)> = Vec::new(); // (日期头 rect，是否在左侧，头色)
        let mut axis_top = 0.0;
        let mut axis_bottom = 0.0;

        for (di, (k, devs)) in days.iter().enumerate() {
            let day_top = ui.cursor().top();
            if di == 0 {
                axis_top = day_top + 8.0; // H5 .tl::before top:8px
            }
            let d: u32 = k[8..].parse().unwrap_or(0);
            // H5 v312/313：分侧按日期奇偶（奇左偶右），不再按出现顺序交替
            let right = d % 2 == 0;
            let first_col = devs[0].color; // H5 .tl-head 用原色（暗色提亮 filter 只在月历缩略图）
            let is_today = k == &today_key;
            // 节点圆心：常规 = 天顶+14（top8+半径6）；今天 = 下移对齐日期头
            // （H5 .tl-day.is-today .tl-node top:30px + 半径10）
            let node_cy = day_top + if is_today { 40.0 } else { 14.0 };
            nodes.push((node_cy, first_col, is_today));
            let m: u32 = k[5..7].parse().unwrap_or(0);
            let wkd = calendar::weekday_from_key(k);

            ui.horizontal(|ui| {
                if right {
                    ui.add_space(w / 2.0 + AXIS_GAP); // H5 even: margin-left:calc(50% + 10px)
                }
                ui.vertical(|ui| {
                    ui.set_min_width(cw);
                    ui.set_max_width(cw);
                    let card_x = ui.cursor().left();
                    // 「今天」pill 在卡外顶部（H5 .tl-today：accent 底白字圆角，
                    // 高 20 + 6 间距；彩底日期头里白字蒙层看不清，v278 迁出）
                    if is_today {
                        let p0 = ui.painter();
                        let pill_g = p0.layout_no_wrap(
                            "今天".to_owned(),
                            FontId::new(11.0, egui::FontFamily::Name("yahei".into())),
                            Color32::WHITE,
                        );
                        let pill_top = ui.cursor().top();
                        let pr = egui::Rect::from_min_size(
                            egui::pos2(card_x, pill_top),
                            egui::vec2(pill_g.size().x + 14.0, 20.0),
                        );
                        p0.rect_filled(pr, 8.0, c.accent);
                        p0.galley(
                            egui::pos2(
                                pr.left() + 7.0,
                                pr.center().y - pill_g.size().y / 2.0,
                            ),
                            pill_g,
                            Color32::WHITE,
                        );
                        ui.add_space(26.0); // 20 + 6
                    }
                    let head_top = ui.cursor().top();
                    // 首卡彩底日期头（H5 .tl-head = 7px padding + 20px 行高 = 34px 定厚，
                    // 满卡宽；painter 画条带 + 单行不折行文本，白字垂直居中）
                    const HEAD_H: f32 = 34.0;
                    let p = ui.painter();
                    let strip = egui::Rect::from_min_size(
                        egui::pos2(card_x, head_top),
                        egui::vec2(cw, HEAD_H),
                    );
                    let first_worship = devs[0].worship;
                    paint_strip(p, strip, first_col, first_worship);
                    let yh = egui::FontFamily::Name("yahei".into());
                    let date_g = p.layout_no_wrap(
                        d.to_string(),
                        FontId::new(20.0, yh.clone()),
                        Color32::WHITE,
                    );
                    let sub_g = p.layout_no_wrap(
                        format!("{m}月 周{}", WN[wkd]),
                        FontId::new(12.0, yh.clone()),
                        Color32::WHITE.gamma_multiply(0.92),
                    );
                    
                    let tx = card_x + 10.0;
                    let ty = head_top + (HEAD_H - date_g.size().y) / 2.0;
                    p.galley(egui::pos2(tx, ty), date_g.clone(), Color32::WHITE);
                    let sx = tx + date_g.size().x + 8.0;
                    let sy = head_top + (HEAD_H - sub_g.size().y) / 2.0;
                    p.galley(egui::pos2(sx, sy), sub_g, Color32::WHITE);
                    ui.add_space(HEAD_H);
                    heads.push((strip, !right, first_col));
                    // 各卡：首卡日期头已画；堆叠卡 = 同厚纯色带（各场自己的色，无日期无箭头）
                    for (j, ev) in devs.iter().enumerate() {
                        if j > 0 {
                            ui.add_space(12.0); // .tl-multi 卡间 gap
                            let by = ui.cursor().top();
                            let band = ev.color; // H5 .tl-band 原色
                            paint_strip(
                                ui.painter(),
                                egui::Rect::from_min_size(
                                    egui::pos2(card_x, by),
                                    egui::vec2(cw, HEAD_H),
                                ),
                                band,
                                ev.worship,
                            );
                            ui.add_space(HEAD_H);
                        }
                        let mut open = false;
                        let body = egui::Frame::new()
                            .fill(c.surface)
                            .inner_margin(egui::Margin { left: 0, right: 0, top: 2, bottom: 2 })
                            .show(ui, |ui| {
                                tev_row(ui, &c, ev, now, &mut open);
                            })
                            .response;
                        // H5 .tl-body border-top:0：只描左右下三边
                        let r = body.rect;
                        let p = ui.painter();
                        p.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0, c.card_line));
                        p.line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, c.card_line));
                        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, c.card_line));
                        if open {
                            app.detail = Some((*ev).clone());
                            if ev.title.contains("主日敬拜") {
                                app.start_worship();
                            }
                        }
                    }
                });
            });
            axis_bottom = ui.cursor().top();
            ui.add_space(22.0); // H5 .tl-day margin-bottom:22px
        }

        // 箭头：贴日期头指向轴（.tl-head::after 9×12，卡缘距轴 24px 不触轴）
        for (hr, on_left, col) in &heads {
            let cy = hr.center().y;
            // 箭头 4px：尖端离轴留 6px，不怼到节点上
            let (bx, ax) = if *on_left {
                (hr.right(), hr.right() + 4.0)
            } else {
                (hr.left(), hr.left() - 4.0)
            };
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(bx, cy - 6.0),
                    egui::pos2(ax, cy),
                    egui::pos2(bx, cy + 6.0),
                ],
                *col,
                Stroke::NONE,
            ));
        }
        // 轴线：容器级一条连续线（.tl::before，top 8 / bottom 16），先画节点盖其上
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(axis_x - 1.0, axis_top),
                egui::pos2(axis_x + 1.0, axis_bottom - 16.0),
            ),
            0.0,
            c.outline,
        );
        // 节点：12px 跨轴居中（圆心=天顶+14），描边随首场色；今天 20px 下移对齐日期头
        for (cy, col, today) in &nodes {
            let (r, sw) = if *today { (10.0, 3.0) } else { (6.0, 2.5) };
            ui.painter().circle(
                egui::pos2(axis_x, *cy),
                r,
                if *today { *col } else { c.surface },
                Stroke::new(sw, *col),
            );
        }
    });
}

/// 颜色向 target 混 t 比例（0=原色 1=target）
fn mix_col(c: Color32, target: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(f(c.r(), target.r()), f(c.g(), target.g()), f(c.b(), target.b()))
}

/// 日期头/色带条带立体感：上亮下暗纵向渐变 + 底缘 2.5px 暗边（H5 平面，桌面版加深轮廓）
/// 主日敬拜：官网同款 90deg 横向渐变 #9fccfa→#0976f1
fn paint_strip(p: &egui::Painter, r: egui::Rect, col: Color32, worship: bool) {
    if worship {
        let mut m = egui::Mesh::default();
        m.colored_vertex(r.left_top(), Color32::from_rgb(0x9F, 0xCC, 0xFA));
        m.colored_vertex(r.right_top(), Color32::from_rgb(0x9F, 0xCC, 0xFA));
        m.colored_vertex(r.right_bottom(), Color32::from_rgb(0x09, 0x76, 0xF1));
        m.colored_vertex(r.left_bottom(), Color32::from_rgb(0x09, 0x76, 0xF1));
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
        return;
    }
    let top = mix_col(col, Color32::WHITE, 0.16);
    let bot = mix_col(col, Color32::BLACK, 0.26);
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bot);
    m.colored_vertex(r.left_bottom(), bot);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    let edge = mix_col(col, Color32::BLACK, 0.38);
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(r.left(), r.bottom() - 2.5),
            egui::pos2(r.right(), r.bottom()),
        ),
        0.0,
        edge,
    );
}

/// 时间轴卡体内的活动行（H5 .tev：色点 + 标题 + 徽章 + 时间/地点，整行可点开详情）
fn tev_row(ui: &mut egui::Ui, c: &crate::theme::Colors, ev: &Event, now: i64, open: &mut bool) {
    let st = status_of(ev, now);
    let dimmed = st == St::Done || ev.cancelled;
    let alpha = if dimmed { 0.55 } else { 1.0 };
    let ec = ev.color; // H5 .tpip 原色
    let resp = egui::Frame::new()
        .inner_margin(egui::Margin { left: 12, right: 12, top: 9, bottom: 9 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal(|ui| {
                    // H5 .tpip：9px 色点，行首区分同日多场
                    let (pr, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), Sense::hover());
                    ui.painter().circle_filled(pr.center(), 4.5, ec.gamma_multiply(alpha));
                    let mut t = RichText::new(ev.title.clone()).size(14.0);
                    t = if ev.cancelled { t.weak().strikethrough() } else { t.strong() };
                    ui.label(t.color(if ev.cancelled {
                        c.secondary
                    } else {
                        c.text.gamma_multiply(alpha)
                    }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        badge(ui, c, ev, st, alpha);
                    });
                });
                let mut meta = time_line(ev);
                if !ev.location.is_empty() {
                    meta.push_str(" · ");
                    meta.push_str(&ev.location);
                }
                ui.label(
                    RichText::new(meta)
                        .size(12.5)
                        .color(c.secondary.gamma_multiply(alpha)),
                );
            });
        })
        .response;
    *open = resp.interact(Sense::click()).clicked();
}

// ── 讲道视图（基准截图 3）─────────────────────────────────

fn preach_view(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();
    app.start_sermons();
    header(ui, &c, "讲道重温");

    let Some(posts) = app.sermons.clone() else {
        if let Some(e) = &app.sermons_error {
            ui.label(RichText::new(format!("讲道加载失败：{e}")).color(c.danger));
            if ui.button("重试").clicked() {
                app.sermons_started = false;
                app.sermons_error = None;
                app.start_sermons();
            }
        } else {
            ui.label(RichText::new("加载中…").color(c.secondary));
        }
        return;
    };
    if posts.is_empty() {
        ui.label(RichText::new("暂无讲道").color(c.dim));
        return;
    }

    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(4.0);
        for (i, s) in posts.iter().enumerate() {
            let mut play = false;
            sermon_card(ui, &c, s, &app.audio, &mut play, i == 0);
            if play {
                if s.audio.is_empty() {
                    open_url(&s.link); // 无音频：退化为打开原帖
                } else {
                    app.audio.play(&s.audio, &s.title, &s.link);
                }
            }
            ui.add_space(10.0);
        }
    });
}

fn sermon_card(
    ui: &mut egui::Ui,
    c: &crate::theme::Colors,
    s: &crate::data::Sermon,
    audio: &crate::audio::AudioHandle,
    play: &mut bool,
    is_new: bool,
) {
    // H5 播放语义：本卡是当前曲目时按钮变 ⏸（暂停/继续），否则开播
    let is_cur = *audio.meta.link.lock().unwrap() == s.link;
    let playing = is_cur
        && audio
            .meta
            .playing
            .load(std::sync::atomic::Ordering::Acquire);
    let (pos, dur) = {
        let m = &audio.meta;
        (
            m.position.load(std::sync::atomic::Ordering::Acquire),
            m.duration.load(std::sync::atomic::Ordering::Acquire),
        )
    };
    let resp = egui::Frame::new()
        .fill(c.surface)
        .stroke(Stroke::new(1.0, c.card_line))
        .corner_radius(0.0) // H5 .pcard：直角、card-line 边
        .show(ui, |ui| {
            // 封面：feature image（http loader 拉取），1200:630 全宽；
            // 播放钮 52px accent 圆位于封面内侧 right:10 bottom:10（H5 .pplay）
            let avail = ui.available_width();
            if !s.image.is_empty() {
                let ch = avail * 630.0 / 1200.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(avail, ch), Sense::hover());
                let img = egui::Image::from_uri(&s.image)
                    .maintain_aspect_ratio(true)
                    .fit_to_exact_size(egui::vec2(avail, ch));
                ui.put(rect, img);
                let br = egui::Rect::from_center_size(
                    egui::pos2(rect.right() - 10.0 - 26.0, rect.bottom() - 10.0 - 26.0),
                    egui::vec2(52.0, 52.0),
                );
                let presp = ui.interact(br, egui::Id::unique("play").with(&s.link), Sense::click());
                let p = ui.painter();
                p.circle_filled(br.center(), 26.0, c.accent);
                draw_play_icon(p, br.center(), playing, c.on_accent);
                if presp.clicked() {
                    if is_cur {
                        audio.toggle_pause(); // 本卡播放中：再点 = 暂停/继续
                    } else {
                        *play = true;
                    }
                }
            } else {
                // H5 .pcover-ph：🎙 占位（GBK 控制台限制，egui 画 ✦ 代替）
                let ch = avail * 630.0 / 1200.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(avail, ch), Sense::hover());
                ui.painter().rect_filled(rect, 0.0, c.accent_soft);
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "✦",
                    FontId::proportional(44.0),
                    c.accent.gamma_multiply(0.55),
                );
            }
            // H5 .pbody：padding 12px 14px 14px
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 14,
                    right: 14,
                    top: 12,
                    bottom: 14,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    // .pmeta：讲员胶囊（accent 字 + accent-soft 底）+ 日期
                    ui.horizontal(|ui| {
                        let speaker = if s.speaker.is_empty() {
                            "讲员待更新"
                        } else {
                            &s.speaker
                        };
                        let (pr, _) =
                            ui.allocate_exact_size(egui::vec2(90.0, 21.0), Sense::hover());
                        ui.painter().rect_filled(pr, 11.0, c.accent_soft);
                        ui.painter().text(
                            pr.center(),
                            Align2::CENTER_CENTER,
                            speaker,
                            FontId::proportional(12.0),
                            c.accent,
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(s.date.clone()).size(12.0).color(c.secondary));
                    });
                    // .ptitle 16.5px（外链）；播放中此卡标题转 accent（.p-active）
                    let title_col = if is_cur { c.accent } else { c.text };
                    let title = ui.add(
                        egui::Label::new(
                            RichText::new(s.title.clone())
                                .strong()
                                .size(16.5)
                                .color(title_col),
                        )
                        .selectable(false),
                    );
                    let tresp = ui.interact(
                        title.rect,
                        egui::Id::unique("stitle").with(&s.link),
                        Sense::click(),
                    );
                    if tresp.clicked() {
                        open_url(&s.link);
                    }
                    // .pex 13.5px muted
                    if !s.excerpt.is_empty() {
                        ui.label(
                            RichText::new(s.excerpt.clone())
                                .size(13.5)
                                .color(c.secondary),
                        );
                    }
                });
            // .pc-prog：播放中的卡，3px 进度条贴卡底
            if is_cur {
                let w = ui.max_rect().width();
                let inner = ui.max_rect();
                let pct = if dur > 0 {
                    (pos as f32 / dur as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(inner.left(), inner.bottom() - 3.0),
                        egui::vec2(w, 3.0),
                    ),
                    0.0,
                    c.outline,
                );
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(inner.left(), inner.bottom() - 3.0),
                        egui::vec2(w * pct, 3.0),
                    ),
                    0.0,
                    c.accent,
                );
            }
        })
        .response;
    // H5 首卡挂角丝带（NEW）：贴 H5 真实 CSS 烘焙的透明贴图（assets/ribbon.png），
    // 渐变/串珠/高光/卷边/字体与线上逐像素一致；egui 手绘模拟版已废弃（块状失真）
    if is_new {
        draw_ribbon(ui, resp.rect);
    }
}

// ── 讲道首卡 NEW 挂角丝带（贴图版）──────────────────────────
// assets/ribbon.png：H5 v267 `.pcorner` 真实 CSS 在透明底 110x110 舞台上的
// 2x 渲染（220x220，容器占 (10,0)-(110,100)）。贴到卡片右上角时容器对齐
// (right-95, top-5)，即整图原点 = (right-105, top-5)。
fn draw_ribbon(ui: &mut egui::Ui, card: egui::Rect) {
    const PNG: &[u8] = include_bytes!("../assets/ribbon.png");
    let handle = ui
        .ctx()
        .data_mut(|d| d.get_temp::<egui::TextureHandle>(egui::Id::unique("ribbon-tex")))
        .unwrap_or_else(|| {
            let img = image::load_from_memory(PNG)
                .expect("assets/ribbon.png")
                .to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
            ui.ctx()
                .load_texture("ribbon", color, egui::TextureOptions::LINEAR)
        });
    let rect = egui::Rect::from_min_size(
        egui::pos2(card.right() - 105.0, card.top() - 5.0),
        egui::vec2(110.0, 110.0),
    );
    ui.painter().image(
        handle.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

// ── 关于视图（基准截图 4）─────────────────────────────────

fn about_view(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();

    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        // 主题三档玻璃胶囊（右对齐 + 当前模式标签在左，H5 .ab-theme）
        // 手动定位：RTL 嵌套 ScrollArea 的 allocate 会右漂 ~125px（截图实测），绕开
        let (row, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::hover());
        eprintln!(
            "[pillrow] row={row:?} avail={:.1} max={:?} clip={:?}",
            ui.available_width(),
            ui.max_rect(),
            ui.clip_rect()
        );
        let pill = egui::Rect::from_min_size(
            egui::pos2(row.right() - 150.0, row.top()),
            egui::vec2(150.0, 40.0),
        );
        ui.painter().text(
            egui::pos2(pill.left() - 10.0, row.center().y),
            Align2::RIGHT_CENTER,
            theme_label(app.theme_mode),
            FontId::proportional(12.5),
            c.secondary,
        );
        theme_pill(app, ui, pill);
        ui.add_space(14.0);

        // 教会信息卡（H5 .aboutcard：surface + card-line 1px 边、直角、padding 22 18、内容居中）
        egui::Frame::new()
            .fill(c.surface)
            .stroke(Stroke::new(1.0, c.card_line))
            .corner_radius(0.0)
            .inner_margin(egui::Margin::symmetric(18, 22))
            .show(ui, |ui| {
                // logo（H5 .ab-logo：宽 min(250px,80%) 居中，下距 16）。内嵌资源走
                // from_bytes（file:// 没有任何 loader 接 → ⚠️ 占位符）
                let avail = ui.available_width();
                let lw = (avail * 0.8).min(250.0);
                let lh = lw * 480.0 / 1947.0;
                let (lrect, _) = ui.allocate_exact_size(egui::vec2(avail, lh), Sense::hover());
                let logo_img = egui::Image::from_bytes(
                    "bytes://logo-midgold.png",
                    include_bytes!("../icons/logo-midgold.png").as_slice(),
                )
                .maintain_aspect_ratio(true)
                .fit_to_exact_size(egui::vec2(lw, lh));
                ui.put(
                    egui::Rect::from_center_size(lrect.center(), egui::vec2(lw, lh)),
                    logo_img,
                );
                ui.add_space(16.0);
                // H5 .ab-rule：6px 高、上下各一条 card-line 细线（双线分隔）
                let (rrect, _) = ui.allocate_exact_size(egui::vec2(avail, 6.0), Sense::hover());
                ui.painter().hline(
                    rrect.left()..=rrect.right(),
                    rrect.top(),
                    (1.0, c.card_line),
                );
                ui.painter().hline(
                    rrect.left()..=rrect.right(),
                    rrect.bottom(),
                    (1.0, c.card_line),
                );
                ui.add_space(20.0);

                // 聚会时间
                section_head(ui, &c, "聚会时间", "Service Times");
                ui.add_space(4.0);
                dotted_row(ui, &c, "主日崇拜", "周日 3:00 PM");
                dotted_row(ui, &c, "祷告会", "周三 7:00 PM");
                dotted_row(ui, &c, "小组", "每月第2个周五/六 7:00 PM");
                ui.add_space(10.0);

                // 联系我们
                section_head(ui, &c, "联系我们", "Contact");
                ui.add_space(4.0);
                contact_row(
                    ui,
                    &c,
                    ContactIcon::Pin,
                    "#212, 240 Midpark Way SE\nCalgary, AB（点击打开地图）",
                    || {
                        open_url(
                            "https://maps.google.com/?q=240+Midpark+Way+SE+%23212,+Calgary,+AB",
                        );
                    },
                );
                contact_row(
                    ui,
                    &c,
                    ContactIcon::Globe,
                    "官网 abundantlifecbc.org",
                    || {
                        open_url("https://www.abundantlifecbc.org/");
                    },
                );
                contact_row(ui, &c, ContactIcon::Phone, "电话：", || {});
            });
    }); // ScrollArea
}

fn theme_label(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Auto => "跟随系统",
        ThemeMode::Light => "明亮",
        ThemeMode::Dark => "暗",
    }
}

/// 三档玻璃胶囊：电脑（跟随系统）/ 太阳（明亮）/ 月亮（暗）。
/// rect 由调用方显式定位（RTL 嵌套 ScrollArea 会漂移，不走 allocate）。
fn theme_pill(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect) {
    let c = app.colors.clone();
    let p = ui.painter();
    // 玻璃变量照抄 .switcher --w*/--b*（明：白高光×1/暗部×1；暗：高光×0.3/暗部×2）
    let (w90, _w80, _w10, _b20, b10, b8): ([u8; 4], [u8; 4], [u8; 4], [u8; 4], [u8; 4], [u8; 4]) =
        if c.dark {
            (
                [255, 255, 255, 69],
                [255, 255, 255, 61],
                [255, 255, 255, 8],
                [0, 0, 0, 102],
                [0, 0, 0, 51],
                [0, 0, 0, 41],
            )
        } else {
            (
                [255, 255, 255, 230],
                [255, 255, 255, 204],
                [255, 255, 255, 26],
                [0, 0, 0, 51],
                [0, 0, 0, 26],
                [0, 0, 0, 20],
            )
        };
    let g = |v: [u8; 4]| Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3]);
    // 外投影（0 1px 5 b10 / 0 6px 16 b8）
    css_shadow(p, rect, 20.0, 0.0, 1.0, [0, 0, 0, b10[3]]);
    css_shadow(p, rect, 20.0, 0.0, 6.0, [0, 0, 0, b8[3]]);
    // css_shadow 各层 expand 后覆盖 pill 内部，玻璃是半透明会叠出深灰——
    // 先垫不透明页面底色再叠玻璃，视觉等效 H5 backdrop-filter 玻璃
    p.rect_filled(rect, 20.0, c.window);
    // 玻璃底 rgba(187,187,188,.12)
    p.rect_filled(
        rect,
        20.0,
        Color32::from_rgba_unmultiplied(187, 187, 188, 31),
    );
    // inset 高光：沿内缘一圈柔和白 rim（H5 无横贯条带；半径 20=半高，收缩后圆角 19 衔接）
    p.rect_stroke(
        rect.shrink(1.2),
        19.0,
        Stroke::new(1.2, g(w90)),
        egui::StrokeKind::Inside,
    );
    let cell_w = 44.0;
    let modes = [ThemeMode::Auto, ThemeMode::Light, ThemeMode::Dark];
    for (i, mode) in modes.iter().enumerate() {
        let center = egui::pos2(
            rect.left() + 14.0 + cell_w * (i as f32 + 0.5),
            rect.center().y,
        );
        let cell = egui::Rect::from_center_size(center, egui::vec2(40.0, 30.0));
        let selected = app.theme_mode == *mode;
        if selected {
            // 选中浮块：玻璃浮雕（::after——外投影 + 浮块底 + 白高光/暗部内缘）
            // 暗色下浮块底降透明度（H5 有 backdrop blur 融底，我们没有，92 灰在暗棕上过白）
            let ind = egui::Rect::from_center_size(center, egui::vec2(44.0, 28.0));
            css_shadow(p, ind, 14.0, 0.0, 3.0, [0, 0, 0, b8[3]]);
            p.rect_filled(ind, 14.0, c.window); // 同玻璃：垫底防阴影层透出
            let ind_a = if c.dark { 34 } else { 150 }; // 亮色更白亮（H5 浮块明显比胶囊亮）
            p.rect_filled(
                ind,
                14.0,
                Color32::from_rgba_unmultiplied(187, 187, 188, ind_a),
            );
            p.rect_stroke(
                ind.shrink(1.0),
                13.0,
                Stroke::new(1.0, g(w90)),
                egui::StrokeKind::Inside,
            );
        }
        let resp = ui.interact(cell, egui::Id::unique("theme").with(i), Sense::click());
        if resp.clicked() {
            app.theme_mode = *mode;
        }
        let col = if selected { c.accent } else { c.text };
        // 图标：逐笔复刻 index.html 三个 36-viewBox 填充 SVG
        let p = ui.painter();
        let s = 0.80f32; // 36 → ~29px（H5 .switcher__icon 实测 ~26px 且满格）
        let m =
            |vx: f32, vy: f32| egui::pos2(center.x + (vx - 18.0) * s, center.y + (vy - 18.0) * s);
        match i {
            0 => {
                // <rect 6,7 24×16 rx2.4 stroke 2.4> 屏 + <rect 16.8,24.6 2.4×2.8> 颈 + <rect 11,27.2 14×2.8 rx1.4> 底座
                p.rect_stroke(
                    egui::Rect::from_min_size(m(6.0, 7.0), egui::vec2(24.0 * s, 16.0 * s)),
                    1.6,
                    Stroke::new(1.6, col),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(m(16.8, 24.6), egui::vec2(2.4 * s, 2.8 * s)),
                    0.0,
                    col,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(m(11.0, 27.2), egui::vec2(14.0 * s, 2.8 * s)),
                    1.0,
                    col,
                );
            }
            1 => {
                // 空心环（evenodd r6/r4 → 中径圆环 stroke）+ 8 根短射线
                p.circle_stroke(center, 5.0 * s, Stroke::new(1.8, col));
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::TAU / 8.0 - std::f32::consts::FRAC_PI_2;
                    let (d0, d1) = (9.4 * s, 13.4 * s);
                    p.line_segment(
                        [
                            center + egui::vec2(a.cos() * d0, a.sin() * d0),
                            center + egui::vec2(a.cos() * d1, a.sin() * d1),
                        ],
                        Stroke::new(2.0, col),
                    );
                }
            }
            _ => {
                // 月牙：正圆 + 背景色圆盖出右上咬口（浮块/胶囊底已垫不透明页色，背景是已知纯色）
                // H5 形态：厚在左、开口朝右上
                let body_r = 7.0;
                let bite = egui::vec2(3.4, -2.8);
                let bite_r = 6.2;
                p.circle_filled(center, body_r, col);
                let t = (if selected {
                    if c.dark { 34 } else { 150 }
                } else {
                    31
                }) as f32
                    / 255.0;
                let mix = |w: u8, g: u8| (w as f32 * (1.0 - t) + g as f32 * t) as u8;
                let cut = Color32::from_rgb(
                    mix(c.window.r(), 187),
                    mix(c.window.g(), 188),
                    mix(c.window.b(), 188),
                );
                p.circle_filled(center + bite, bite_r, cut);
            }
        }
    }
}

fn section_head(ui: &mut egui::Ui, c: &crate::theme::Colors, zh: &str, en: &str) {
    // H5 .ab-sec：11px 加粗 muted、居中；英文 400 权重 70% 透明度
    ui.with_layout(
        egui::Layout::top_down_justified(egui::Align::Center),
        |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(zh).strong().size(11.0).color(c.secondary));
                ui.label(
                    RichText::new(en)
                        .size(11.0)
                        .color(c.secondary.gamma_multiply(0.7)),
                );
            });
        },
    );
}

/// 标签 ⋯⋯ 点线 ⋯⋯ 值（值 accent 加粗，对齐 H5 ab-times 行：
/// .ab-t i{border-bottom:1px dotted var(--card-line);transform:translateY(-3px)}——
/// 细密小点（1px dotted 周期≈2px）、card_line 色、贴基线（行中心下方 ≈1.5px）、两侧 gap 8px）
fn dotted_row(ui: &mut egui::Ui, c: &crate::theme::Colors, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.5).color(c.text));
        // H5 .ab-t i 是 flex:1：点线填满标签与值之间的全部剩余空间（值按实测宽右贴）
        let right = ui.cursor().left() + ui.available_width();
        let vw = ui
            .painter()
            .layout_no_wrap(value.to_owned(), FontId::proportional(13.5), Color32::WHITE)
            .size()
            .x;
        let x0 = ui.cursor().left() + 8.0;
        let x1 = right - vw - 8.0;
        let y = ui.cursor().center().y + 1.5;
        let mut x = x0;
        while x < x1 {
            ui.painter()
                .circle_filled(egui::pos2(x, y), 0.6, c.card_line);
            x += 3.0;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).strong().size(13.5).color(c.accent));
        });
    });
}

enum ContactIcon {
    Pin,
    Globe,
    Phone,
}

fn draw_contact_icon(ui: &egui::Ui, center: egui::Pos2, icon: &ContactIcon, color: Color32) {
    let p = ui.painter();
    match icon {
        ContactIcon::Pin => {
            p.circle_stroke(center - egui::vec2(0.0, 3.0), 5.0, Stroke::new(1.5, color));
            p.line_segment(
                [
                    center - egui::vec2(0.0, -2.0),
                    center + egui::vec2(0.0, 4.0),
                ],
                Stroke::new(1.5, color),
            );
        }
        ContactIcon::Globe => {
            p.circle_stroke(center, 7.0, Stroke::new(1.4, color));
            p.line_segment(
                [
                    egui::pos2(center.x - 7.0, center.y),
                    egui::pos2(center.x + 7.0, center.y),
                ],
                Stroke::new(1.0, color),
            );
            p.line_segment(
                [
                    egui::pos2(center.x, center.y - 7.0),
                    egui::pos2(center.x, center.y + 7.0),
                ],
                Stroke::new(1.0, color),
            );
        }
        ContactIcon::Phone => {
            let r = egui::Rect::from_center_size(center, egui::vec2(10.0, 14.0));
            p.rect_stroke(r, 3.0, Stroke::new(1.5, color), egui::StrokeKind::Inside);
            p.circle_filled(egui::pos2(center.x, center.y + 4.0), 1.2, color);
        }
    }
}

fn contact_row(
    ui: &mut egui::Ui,
    c: &crate::theme::Colors,
    icon: ContactIcon,
    text: &str,
    action: impl FnOnce(),
) {
    ui.horizontal(|ui| {
        let (irect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::hover());
        draw_contact_icon(ui, irect.center(), &icon, c.accent);
        let btn =
            ui.add(egui::Button::new(RichText::new(text).size(12.5).color(c.text)).frame(false));
        if btn.clicked() {
            action();
        }
    });
    ui.add_space(2.0);
}

// ── 本周条 / 月格 ───────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn week_cell(
    ui: &mut egui::Ui,
    c: &crate::theme::Colors,
    lab: &str,
    key: &str,
    is_today: bool,
    is_sel: bool,
    live: bool,
    evs: &[Event],
    cell_w: f32,
    clicked: &mut bool,
) {
    // 对齐 H5 .wdcell：圆角 chip；今天 = 放大 1.14 + accent 边框底色；选中 = accent-soft 底
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell_w, 62.0), Sense::click());
    *clicked = resp.clicked();
    if is_today {
        ui.painter()
            .rect_filled(rect, 10.0, c.accent.gamma_multiply(0.16));
        ui.painter()
            .rect_stroke(rect, 10.0, Stroke::new(1.2, c.accent), StrokeKind::Inside);
    } else if is_sel {
        ui.painter()
            .rect_filled(rect, 10.0, c.accent.gamma_multiply(0.10));
    } else {
        ui.painter()
            .rect_stroke(rect, 10.0, Stroke::new(0.5, c.outline), StrokeKind::Inside);
    }
    let sc = if is_today { 1.14 } else { 1.0 }; // 今天：放大镜
    let cx = rect.center().x;
    ui.painter().text(
        egui::pos2(cx, rect.top() + 13.0),
        Align2::CENTER_CENTER,
        lab,
        FontId::proportional(10.5 * sc),
        c.secondary,
    );
    let day: u32 = key[8..].parse().unwrap_or(0);
    ui.painter().text(
        egui::pos2(cx, rect.center().y + 3.0),
        Align2::CENTER_CENTER,
        day.to_string(),
        FontId::proportional(17.0 * sc),
        if is_today { c.accent } else { c.text },
    );
    // 圆点行：H5 语义 — 最多 2 个圆点，超过 3 个改画 +N
    let dy = rect.bottom() - 11.0;
    let shown = evs.iter().take(2);
    let more = if evs.len() > 3 {
        Some(format!("+{}", evs.len() - 3))
    } else {
        None
    };
    let more_w = more.as_ref().map_or(0.0, |_| 16.0);
    let total_w =
        shown.count() as f32 * 9.0 - 9.0 + if more.is_some() { 4.0 + more_w } else { 0.0 };
    let mut x = cx - total_w / 2.0;
    for e in evs.iter().take(2) {
        let p = egui::pos2(x, dy);
        if e.cancelled {
            // H5 .dot-x：danger 红 ×
            ui.painter().text(
                p,
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(9.0),
                c.danger,
            );
        } else {
            let dot = if c.dark { lift(e.color) } else { e.color };
            ui.painter().circle_filled(p, 3.0, dot);
        }
        x += 9.0;
    }
    if let Some(m) = more {
        ui.painter().text(
            egui::pos2(x + more_w / 2.0, dy),
            Align2::CENTER_CENTER,
            m,
            FontId::proportional(9.5),
            c.secondary,
        );
    }
    if live {
        // broadcast 徽标：贴格角（对齐月历格与 H5）
        live_badge(ui.painter(), rect.right_top() + egui::vec2(-10.5, 7.5), c); // H5: top2px right2px
    }
}

#[allow(clippy::too_many_arguments)]
fn month_cell(
    ui: &mut egui::Ui,
    c: &crate::theme::Colors,
    key: &str,
    today_key: &str,
    is_sel: bool,
    cell_w: f32,
    evs: &[Event],
    clicked: &mut Option<String>,
) {
    let day: u32 = key[8..].parse().unwrap_or(0);
    let is_today = key == today_key;

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell_w, 42.0), Sense::click());
    if resp.clicked() {
        *clicked = Some(key.to_owned());
    }
    if evs.iter().any(|e| e.cancelled) {
        // H5 .day.has-cx：整格柔和警示底
        ui.painter()
            .rect_filled(rect, 8.0, c.danger.gamma_multiply(0.12));
    }
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, c.surface_hover);
    }
    let center_num = rect.center() - egui::vec2(0.0, 6.0);
    if is_sel {
        ui.painter().circle_filled(center_num, 13.0, c.accent);
        ui.painter().text(
            center_num,
            Align2::CENTER_CENTER,
            day.to_string(),
            FontId::proportional(14.0),
            c.on_accent,
        );
    } else if is_today {
        ui.painter()
            .circle_stroke(center_num, 13.0, Stroke::new(1.5, c.accent));
        ui.painter().text(
            center_num,
            Align2::CENTER_CENTER,
            day.to_string(),
            FontId::proportional(14.0),
            c.accent,
        );
    } else {
        ui.painter().text(
            center_num,
            Align2::CENTER_CENTER,
            day.to_string(),
            FontId::proportional(14.0),
            c.text,
        );
    }
    // 圆点：最多 3 个（取消→danger ×），>3 追加 +N（H5 .more）
    let n = evs.len().min(3);
    let more = (evs.len() > 3).then(|| format!("+{}", evs.len() - 3));
    let dots_w = n as f32 * 7.0 + more.as_ref().map_or(0.0, |_| 4.0 + 12.0);
    let dx = rect.center().x - dots_w / 2.0;
    let dy = rect.center().y + 14.0;
    for (i, e) in evs.iter().take(n).enumerate() {
        let p = egui::pos2(dx + i as f32 * 7.0, dy);
        if e.cancelled {
            ui.painter().text(
                p,
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(9.0),
                c.danger,
            );
        } else {
            ui.painter()
                .circle_filled(p, 2.5, if c.dark { lift(e.color) } else { e.color });
        }
    }
    if let Some(m) = more {
        ui.painter().text(
            egui::pos2(dx + n as f32 * 7.0 + 4.0 + 6.0, dy),
            Align2::CENTER_CENTER,
            m,
            FontId::proportional(9.0),
            c.secondary,
        );
    }
}

/// 进行中徽标：live_soft 药丸底 + 绿色 broadcast 声波（仅本周条，月历格不显示），ic 为药丸中心
fn live_badge(p: &egui::Painter, ic: egui::Pos2, c: &crate::theme::Colors) {
    p.rect_filled(
        egui::Rect::from_center_size(ic, egui::vec2(17.0, 11.0)),
        5.0,
        c.live_soft,
    );
    p.circle_filled(ic + egui::vec2(-2.5, 0.0), 1.5, c.live);
    let st = Stroke::new(1.0, c.live);
    let n = 5;
    for r in [3.0, 4.8] {
        for k in 0..n {
            let half = std::f32::consts::FRAC_PI_3;
            let a0 = k as f32 / n as f32 * 2.0 * half - half;
            let a1 = (k + 1) as f32 / n as f32 * 2.0 * half - half;
            // 右弧（声波从中心点向右发出）
            p.line_segment(
                [
                    ic + egui::vec2(-2.5, 0.0) + r * egui::vec2(a0.cos(), a0.sin()),
                    ic + egui::vec2(-2.5, 0.0) + r * egui::vec2(a1.cos(), a1.sin()),
                ],
                st,
            );
        }
    }
}

/// 暗色下提亮活动色（近似 CSS brightness(1.2)）——供 draw_dots 调用方共用
fn lift(x: Color32) -> Color32 {
    let f = |v: u8| -> u8 { (v as f32 * 1.2).min(255.0) as u8 };
    Color32::from_rgb(f(x.r()), f(x.g()), f(x.b()))
}

// ── 活动卡（两个视图共用，逐值对齐 H5 styles.css .card）────

/// 徽章（H5 .badge：done=线底灰字 / live=绿底+红点 / cx=红底白字）
fn badge(ui: &mut egui::Ui, c: &crate::theme::Colors, ev: &Event, st: St, alpha: f32) {
    let (text, bg, fg) = if ev.cancelled {
        ("已取消", c.danger, Color32::WHITE)
    } else {
        match st {
            St::Done => ("已结束", c.outline, c.secondary),
            St::Live => ("进行中", c.live_soft, c.live),
            St::Future => return,
        }
    };
    let galley_bg = bg.gamma_multiply(alpha);
    let galley_fg = fg.gamma_multiply(alpha);
    let (rect, _) = ui.allocate_at_least(egui::vec2(44.0, 18.0), Sense::hover());
    let rect = egui::Rect::from_center_size(rect.center(), egui::vec2(46.0, 18.0));
    ui.painter().rect_filled(rect, 9.0, galley_bg);
    if st == St::Live && !ev.cancelled {
        // H5 .badge.live::before：红色小圆点
        ui.painter().circle_filled(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            3.0,
            c.danger.gamma_multiply(alpha),
        );
    }
    ui.painter().text(
        rect.center()
            + if st == St::Live && !ev.cancelled {
                egui::vec2(4.0, 0.0)
            } else {
                egui::Vec2::ZERO
            },
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        galley_fg,
    );
}
/// 月历视图当天卡（H5 calmode：76px 圆角缩略图替代色条，图盖色块，无图显色块+简写）
fn cal_card(ui: &mut egui::Ui, c: &crate::theme::Colors, ev: &Event, now: i64, open: &mut bool) {
    let st = status_of(ev, now);
    let dimmed = st == St::Done || ev.cancelled;
    let alpha = if dimmed { 0.55 } else { 1.0 };
    let col = |x: Color32| x.gamma_multiply(alpha);
    let ev_col = if c.dark { lift(ev.color) } else { ev.color };
    let resp = egui::Frame::new()
        .fill(col(c.surface))
        .stroke(Stroke::new(1.0, col(c.card_line)))
        .corner_radius(0.0)
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                // 缩略图（H5 .cthumb：76×76 圆角 12）
                let (tr, _) = ui.allocate_exact_size(egui::vec2(76.0, 76.0), Sense::hover());
                ui.painter()
                    .rect_filled(tr, 12.0, ev_col.gamma_multiply(alpha));
                // 简写：括号后缀优先，否则前两字
                let mm = ev.title.trim();
                let short = mm
                    .rfind('（')
                    .and_then(|i| {
                        let tail = &mm[i + '（'.len_utf8()..];
                        tail.strip_suffix('）')
                            .filter(|t| !t.is_empty() && t.chars().count() <= 6)
                    })
                    .map_or_else(|| mm.chars().take(2).collect::<String>(), |t| t.to_owned());
                if ev.image.is_empty() {
                    ui.painter().text(
                        tr.center(),
                        Align2::CENTER_CENTER,
                        short,
                        FontId::proportional(18.0),
                        Color32::WHITE.gamma_multiply(alpha),
                    );
                } else {
                    let img = egui::Image::from_uri(&ev.image)
                        .maintain_aspect_ratio(false)
                        .fit_to_exact_size(egui::vec2(76.0, 76.0));
                    ui.put(tr, img);
                }
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        let mut t = RichText::new(ev.title.clone())
                            .size(15.0)
                            .color(col(c.text));
                        t = if ev.cancelled {
                            t.weak().strikethrough()
                        } else {
                            t.strong()
                        };
                        ui.label(t);
                        badge(ui, c, ev, st, alpha);
                    });
                    if !ev.subtitle.is_empty() {
                        ui.label(
                            RichText::new(ev.subtitle.clone())
                                .size(12.5)
                                .color(col(c.secondary)),
                        );
                    }
                    ui.label(
                        RichText::new(time_line(ev))
                            .size(12.5)
                            .color(col(c.secondary)),
                    );
                    let loc = if !ev.location.is_empty() {
                        ev.location.clone()
                    } else if ev.mode == "线上" {
                        String::new()
                    } else {
                        "地点见详情".to_owned()
                    };
                    if !loc.is_empty() {
                        ui.label(RichText::new(loc).size(12.5).color(col(c.secondary)));
                    }
                });
            });
        })
        .response;
    *open = resp.interact(Sense::click()).clicked();
    // 系统分享：仅 macOS（Windows 无系统分享面板，tauri 版同款 not supported）
    #[cfg(target_os = "macos")]
    ui.horizontal(|ui| {
        if ui.small_button("分享").clicked() {
            let png = crate::share::share_png(ev);
            if let Err(e) = crate::share_image(png) {
                ui.label(
                    RichText::new(format!("分享失败：{e}"))
                        .size(11.0)
                        .color(c.danger),
                );
            }
        }
    });
}

// ── 详情弹窗 ────────────────────────────────────────────────

fn detail_modal(app: &mut App, ctx: &egui::Context) {
    let Some(ev) = app.detail.clone() else { return };
    if ev.title.contains("主日敬拜") {
        app.start_worship();
    }
    let c = app.colors.clone();
    let mut close = false;
    let now = app.now_ts();
    let over = ev.cancelled || now > ev.end;
    let alpha = if over { 0.55 } else { 1.0 };
    let col = |x: Color32| x.gamma_multiply(alpha);
    // H5 shade(color,0.72)：渐变头带深端
    let shade = |f: f32| -> Color32 {
        let g = |v: u8| -> u8 { (v as f32 * f).min(255.0) as u8 };
        Color32::from_rgb(g(ev.color.r()), g(ev.color.g()), g(ev.color.b()))
    };
    let day: u32 = calendar::key_of(ev.start)[8..].parse().unwrap_or(0);
    let month: u32 = calendar::key_of(ev.start)[5..7].parse().unwrap_or(0);
    let date_slash = calendar::key_of(ev.start).replace('-', "/");
    // H5 .sheet 专属配色（弹层内整体调淡，不影响外面列表）：
    // 暗 --surface:#332922 --accent-soft:#30261e；亮 #FFFFFF / #F8F5F0
    let sheet_surface = if c.dark {
        Color32::from_rgb(0x33, 0x29, 0x22)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    };
    let sheet_soft = if c.dark {
        Color32::from_rgb(0x30, 0x26, 0x1E)
    } else {
        Color32::from_rgb(0xF8, 0xF5, 0xF0)
    };
    // H5 .sheetwrap：全屏遮罩 + 贴底全宽 sheet（bottom sheet，盖住 dock）
    let mut backdrop_click = false;
    egui::Area::new(egui::Id::unique("sheet_backdrop"))
        .order(egui::Order::Foreground)
        .interactable(true)
        .show(ctx, |ui| {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, ctx.content_rect().size());
            ui.set_width(screen.width());
            ui.set_height(screen.height());
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(18, 20, 16, 127),
            );
            let resp = ui.allocate_rect(screen, Sense::click());
            if resp.clicked() {
                backdrop_click = true;
            }
        });
    let win_w = ctx.content_rect().width();
    egui::Area::new(egui::Id::unique("sheet"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, 0.0))
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_min_width(win_w); // H5：sheet 左右贴满窗口
            ui.set_max_width(win_w);
            // H5 .sheet：贴底全宽、上圆角 18；内容全部显式坐标绘制，免嵌套布局漂移
            let has_img = !ev.image.is_empty();
            let prog_parsed = if ev.title.contains("主日敬拜") {
                // 单场活动细节（主数据源）优先，官网节目单端点兜底
                let text = if ev.rd.is_empty() {
                    app.worship
                        .as_ref()
                        .and_then(|m| m.get(&calendar::key_of(ev.start)))
                        .cloned()
                } else {
                    Some(ev.rd.clone())
                };
                text.as_deref().map(prog_rows)
            } else {
                None
            };
            let prog_h = prog_parsed.as_ref().map_or(0.0, |(_, rows)| {
                // 首行讲道人：10 顶距 + 26 行高 = 36（原算 20 会把末行挤出卡片）
                36.0 + rows
                    .iter()
                    .map(|r| match r {
                        ProgRow::Table { .. } => 30.0,
                        ProgRow::Full { .. } => 26.0,
                    })
                    .sum::<f32>()
            });
            let w = ui.available_width();
            let org_h = if ev.organizer.is_empty() {
                0.0
            } else {
                let has_row = ev.organizer.replace(' ', "") == "丰盛华人浸信会"
                    || !ev.organizer_desc.is_empty();
                let desc_lines = if ev.organizer_desc.is_empty() {
                    0
                } else {
                    let per = ((w - 40.0 - 24.0 - 44.0 - 12.0) / 13.0) as usize;
                    (ev.organizer_desc.chars().count() + per - 1) / per.max(1)
                };
                let row_h = if has_row {
                    44.0f32.max(desc_lines as f32 * 20.0)
                } else {
                    0.0
                };
                14.0 + 24.0 + 20.0 + if has_row { 6.0 + row_h } else { 0.0 }
            };
            let sheet_h = 120.0
                + if has_img { 356.0 } else { 0.0 }
                + 54.0
                + if prog_parsed.is_some() {
                    14.0 + prog_h
                } else {
                    0.0
                }
                + org_h
                + 14.0
                + 44.0
                + 20.0;
            let (sr, _) = ui.allocate_exact_size(egui::vec2(w, sheet_h), Sense::click());
            let p = ui.painter().clone(); // Painter 是廉价句柄，克隆免借用冲突
            let x0 = sr.left();
            let crn = egui::CornerRadius {
                nw: 18,
                ne: 18,
                sw: 0,
                se: 0,
            };
            p.rect_filled(sr, crn, sheet_surface);
            p.rect_stroke(sr, crn, Stroke::new(1.0, c.card_line), StrokeKind::Inside);
            // 单行文本：超宽按字符裁（painter 不自动省略）
            let fit_line =
                |p: &egui::Painter, text: &str, size: f32, maxw: f32, color: Color32| -> String {
                    let g = p.layout_no_wrap(text.to_owned(), FontId::proportional(size), color);
                    if g.size().x <= maxw {
                        return text.to_owned();
                    }
                    let mut t: String = text.to_owned();
                    while !t.is_empty() {
                        t.pop();
                        let g2 =
                            p.layout_no_wrap(format!("{t}…"), FontId::proportional(size), color);
                        if g2.size().x <= maxw {
                            return format!("{t}…");
                        }
                    }
                    t
                };
            // ── hero 0..120：活动色 135° 渐变 + 白字；顶部两角沿 sheet 圆角（圆顶多边形 Mesh，
            //    方形渐变会盖住 sheet 的上圆角） ──
            let hero = egui::Rect::from_min_size(egui::pos2(x0, sr.top()), egui::vec2(w, 120.0));
            {
                let mid = Color32::from_rgb(
                    ((ev.color.r() as u16 + shade(0.72).r() as u16) / 2) as u8,
                    ((ev.color.g() as u16 + shade(0.72).g() as u16) / 2) as u8,
                    ((ev.color.b() as u16 + shade(0.72).b() as u16) / 2) as u8,
                );
                let dark = shade(0.72);
                // 双线性混色近似 135° 渐变：左上=活动色 右上=mid 左下=mid 右下=dark
                let grad = |x: f32, y: f32| -> Color32 {
                    let r = ((x - x0) / w).clamp(0.0, 1.0);
                    let t = ((y - sr.top()) / 120.0).clamp(0.0, 1.0);
                    let mix = |a: u8, b: u8, c: u8, d: u8| -> u8 {
                        let v = a as f32 * (1.0 - r) * (1.0 - t)
                            + b as f32 * r * (1.0 - t)
                            + c as f32 * (1.0 - r) * t
                            + d as f32 * r * t;
                        v.round() as u8
                    };
                    Color32::from_rgb(
                        mix(ev.color.r(), mid.r(), mid.r(), dark.r()),
                        mix(ev.color.g(), mid.g(), mid.g(), dark.g()),
                        mix(ev.color.b(), mid.b(), mid.b(), dark.b()),
                    )
                };
                // 边界点：左下 → 左上弧(180°→270°) → 顶边 → 右上弧(270°→360°) → 右下 → 底边
                let r = 18.0_f32;
                let n = 10;
                let mut pts: Vec<egui::Pos2> = Vec::new();
                pts.push(egui::pos2(x0, sr.top() + 120.0));
                pts.push(egui::pos2(x0, sr.top() + r));
                for k in 1..=n {
                    let a =
                        std::f32::consts::PI + std::f32::consts::FRAC_PI_2 * (k as f32 / n as f32);
                    pts.push(egui::pos2(x0 + r + r * a.cos(), sr.top() + r + r * a.sin()));
                }
                for k in 1..=n {
                    let a = 1.5 * std::f32::consts::PI
                        + std::f32::consts::FRAC_PI_2 * (k as f32 / n as f32);
                    pts.push(egui::pos2(
                        x0 + w - r + r * a.cos(),
                        sr.top() + r + r * a.sin(),
                    ));
                }
                pts.push(egui::pos2(x0 + w, sr.top() + 120.0));
                // 凸多边形：质心扇形三角化，顶点色按双线性渐变
                let n_pts = pts.len();
                let cen = egui::pos2(x0 + w / 2.0, sr.top() + 60.0);
                let mut mesh = egui::Mesh::default();
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(cen, grad(cen.x, cen.y));
                for (i, pt) in pts.iter().enumerate() {
                    mesh.colored_vertex(*pt, grad(pt.x, pt.y));
                    let j = (i + 1) % n_pts;
                    mesh.add_triangle(base, base + 1 + i as u32, base + 1 + j as u32);
                }
                p.add(egui::Shape::mesh(mesh));
            }
            let ix = x0 + 20.0;
            let iw = w - 40.0;
            // H5 .sh-meta = listTime · 地点 · modeLabel（此顺序）
            let mut meta = time_span(&ev);
            if !ev.location.is_empty() {
                meta.push_str(&format!(" · {}", ev.location));
            }
            meta.push_str(&mode_suffix(&ev));
            p.text(
                egui::pos2(ix, hero.top() + 28.0),
                Align2::LEFT_CENTER,
                fit_line(&p, &meta, 12.0, iw, col(Color32::WHITE)),
                FontId::proportional(12.0),
                col(Color32::WHITE.gamma_multiply(0.92)),
            );
            // 标题用雅黑族（main.rs 注册；缺雅黑的机器回落 cjk）
            let yf = |s: f32| FontId::new(s, egui::FontFamily::Name("yahei".into()));
            let day_g = p.layout_no_wrap(day.to_string(), yf(36.0), col(Color32::WHITE));
            p.text(
                egui::pos2(ix, hero.top() + 66.0),
                Align2::LEFT_CENTER,
                day.to_string(),
                yf(36.0),
                col(Color32::WHITE),
            );
            let mut title_t = ev.title.clone();
            {
                let maxw = iw - day_g.size().x - 10.0;
                if p.layout_no_wrap(title_t.clone(), yf(18.0), col(Color32::WHITE))
                    .size()
                    .x
                    > maxw
                {
                    while !title_t.is_empty() {
                        title_t.pop();
                        if p.layout_no_wrap(format!("{title_t}…"), yf(18.0), col(Color32::WHITE))
                            .size()
                            .x
                            <= maxw
                        {
                            break;
                        }
                    }
                }
            }
            p.text(
                egui::pos2(ix + day_g.size().x + 10.0, hero.top() + 68.0),
                Align2::LEFT_CENTER,
                title_t,
                yf(18.0),
                col(Color32::WHITE),
            );
            let sub = if ev.subtitle.is_empty() {
                format!("{}月", month)
            } else {
                format!("{}月 · {}", month, ev.subtitle)
            };
            p.text(
                egui::pos2(ix, hero.top() + 104.0),
                Align2::LEFT_CENTER,
                fit_line(&p, &sub, 12.0, iw, col(Color32::WHITE)),
                FontId::proportional(12.0),
                col(Color32::WHITE.gamma_multiply(0.85)),
            );
            // ── 活动图（.sh-img：40vh 高度内按比例缩放居中） ──
            let mut y = hero.bottom();
            if has_img {
                let ir = egui::Rect::from_min_size(egui::pos2(x0, y + 2.0), egui::vec2(w, 340.0));
                let img = egui::Image::from_uri(&ev.image)
                    .maintain_aspect_ratio(true)
                    .fit_to_exact_size(egui::vec2(w, 340.0));
                ui.put(ir, img);
                y = ir.bottom() + 16.0;
            }
            // ── 时间 / 地点双卡（.sh-cards：accent-soft 圆角 10） ──
            let chip_w = (w - 50.0) / 2.0;
            let chip_y = y + 4.0;
            let chips = [
                (
                    "时间".to_owned(),
                    format!("{} {}", date_slash, time_span(&ev)), // H5 时间卡不含方式
                    None,
                    0u8,
                ),
                (
                    "地点".to_owned(),
                    if ev.location.is_empty() {
                        "—".to_owned()
                    } else {
                        ev.location.clone()
                    },
                    if ev.location.is_empty() {
                        None
                    } else {
                        Some(format!(
                            "https://maps.google.com/?q={}",
                            crate::data::url_encode(&ev.location)
                        ))
                    },
                    1u8,
                ),
            ];
            for (i, (k, v, url, kind)) in chips.iter().enumerate() {
                let cx = x0 + 20.0 + i as f32 * (chip_w + 10.0);
                let cr =
                    egui::Rect::from_min_size(egui::pos2(cx, chip_y), egui::vec2(chip_w, 54.0));
                p.rect_filled(cr, 16.0, col(sheet_soft));
                // 官网同款实心小图标（镂空细节用卡底色）
                sck_icon(
                    &p,
                    egui::pos2(cx + 19.5, cr.top() + 17.5),
                    *kind,
                    col(c.secondary),
                    col(sheet_soft),
                );
                p.text(
                    egui::pos2(cx + 30.0, cr.top() + 10.0),
                    Align2::LEFT_TOP,
                    k.clone(),
                    FontId::proportional(12.0),
                    col(c.secondary),
                );
                let vt = fit_line(&p, v, 13.0, chip_w - 24.0, col(c.text));
                let vp = egui::pos2(cx + 12.0, cr.top() + 28.0);
                if let Some(u) = url {
                    p.text(
                        vp,
                        Align2::LEFT_TOP,
                        vt.clone(),
                        FontId::proportional(13.0),
                        col(c.text),
                    );
                    let g = p.layout_no_wrap(vt, FontId::proportional(13.0), col(c.text));
                    // 下划线贴文字底部（13px 字高≈17px，画在 +10 会横穿文字）
                    p.hline(
                        vp.x..=vp.x + g.size().x,
                        vp.y + g.size().y + 2.0,
                        (1.0, col(c.text)),
                    );
                    let l = ui.interact(cr, egui::Id::unique("chip").with(i), Sense::click());
                    if l.clicked() {
                        open_url(u);
                    }
                } else {
                    p.text(
                        vp,
                        Align2::LEFT_TOP,
                        vt,
                        FontId::proportional(13.0),
                        col(c.text),
                    );
                }
            }
            let mut y2 = chip_y + 54.0;
            // ── 节目单（.prog 首行 accent + .progt 三列表格）──
            if let Some((first, rows)) = &prog_parsed {
                y2 += 12.0;
                let pr = egui::Rect::from_min_size(
                    egui::pos2(x0 + 20.0, y2),
                    egui::vec2(w - 40.0, prog_h),
                );
                p.rect_filled(pr, 10.0, col(sheet_soft));
                let mut yy = pr.top() + 10.0;
                // 首行讲道人（.prog b：accent 加粗）
                p.text(
                    egui::pos2(pr.left() + 12.0, yy + 13.0),
                    Align2::LEFT_CENTER,
                    fit_line(&p, &**first, 13.5, w - 64.0, col(c.accent)),
                    FontId::proportional(13.5),
                    col(c.accent),
                );
                yy += 26.0;
                for r in rows.iter() {
                    match r {
                        ProgRow::Table { t, item, who } => {
                            p.hline(
                                (pr.left() + 8.0)..=(pr.right() - 8.0),
                                yy,
                                (1.0, col(c.outline)),
                            );
                            p.text(
                                egui::pos2(pr.left() + 12.0, yy + 15.0),
                                Align2::LEFT_CENTER,
                                fit_line(&p, &**t, 13.0, 62.0, col(c.secondary)),
                                FontId::proportional(13.0),
                                col(c.secondary),
                            );
                            p.text(
                                egui::pos2(pr.left() + 82.0, yy + 15.0),
                                Align2::LEFT_CENTER,
                                fit_line(&p, &**item, 13.0, 88.0, col(c.text)),
                                FontId::proportional(13.0),
                                col(c.text),
                            );
                            p.text(
                                egui::pos2(pr.left() + 178.0, yy + 15.0),
                                Align2::LEFT_CENTER,
                                fit_line(&p, &**who, 13.0, pr.width() - 178.0, col(c.text)),
                                FontId::proportional(13.0),
                                col(c.text),
                            );
                            yy += 30.0;
                        }
                        ProgRow::Full {
                            txt,
                            hi,
                            muted,
                            ind,
                        } => {
                            let xx = pr.left() + 12.0 + if *ind { 16.0 } else { 0.0 };
                            let colr = if *hi {
                                col(c.accent)
                            } else if *muted {
                                col(c.secondary)
                            } else {
                                col(c.text)
                            };
                            p.text(
                                egui::pos2(xx, yy + 13.0),
                                Align2::LEFT_CENTER,
                                fit_line(&p, &**txt, 13.5, pr.right() - xx - 12.0, colr),
                                FontId::proportional(13.5),
                                colr,
                            );
                            yy += 26.0;
                        }
                    }
                }
                y2 += prog_h;
            }
            // ── 组织者（H5 .sh-org：accent-soft 卡 + 名称行 + 44px 圆角 logo + 描述）──
            if !ev.organizer.is_empty() {
                y2 += 14.0;
                // ORG_SEED 同款：组织者名 → logo（去空格匹配）；内嵌资源走 from_bytes
                let logo_img = if ev.organizer.replace(' ', "") == "丰盛华人浸信会" {
                    Some(
                        egui::Image::from_bytes(
                            "bytes://logo.png",
                            include_bytes!("../icons/logo.png").as_slice(),
                        )
                        .maintain_aspect_ratio(true)
                        .fit_to_exact_size(egui::vec2(44.0, 44.0)),
                    )
                } else {
                    None
                };
                let has_logo = logo_img.is_some();
                let has_row = has_logo || !ev.organizer_desc.is_empty();
                let desc_lines = if ev.organizer_desc.is_empty() {
                    0
                } else {
                    // 12.5px 描述按宽度估行数（中文≈13px/字符）
                    let per = ((w - 40.0 - 24.0 - 44.0 - 12.0) / 13.0) as usize;
                    (ev.organizer_desc.chars().count() + per - 1).max(1) / per.max(1)
                };
                let row_h = if has_row {
                    44.0f32.max(desc_lines as f32 * 20.0)
                } else {
                    0.0
                };
                let org_card_h = 24.0 + 20.0 + if has_row { 6.0 + row_h } else { 0.0 };
                let or = egui::Rect::from_min_size(
                    egui::pos2(x0 + 20.0, y2),
                    egui::vec2(w - 40.0, org_card_h),
                );
                p.rect_filled(or, 16.0, col(sheet_soft));
                sck_icon(
                    &p,
                    egui::pos2(or.left() + 19.5, or.top() + 20.5),
                    2,
                    col(c.text),
                    col(sheet_soft),
                );
                p.text(
                    egui::pos2(or.left() + 30.0, or.top() + 12.0),
                    Align2::LEFT_TOP,
                    "组织者",
                    FontId::proportional(14.0),
                    col(c.text),
                );
                if has_row {
                    let row_y = or.top() + 38.0;
                    if let Some(img) = logo_img {
                        let logo_ir = egui::Rect::from_min_size(
                            egui::pos2(or.left() + 12.0, row_y),
                            egui::vec2(44.0, 44.0),
                        );
                        ui.put(logo_ir, img);
                    }
                    if !ev.organizer_desc.is_empty() {
                        let dx = or.left() + 12.0 + if has_logo { 56.0 } else { 0.0 };
                        // 简易折行：按估行数逐行绘制
                        let mut rest = ev.organizer_desc.as_str();
                        let mut ly = row_y;
                        let max_chars = ((or.right() - 12.0 - dx) / 13.0) as usize;
                        while !rest.is_empty() && ly < or.bottom() - 8.0 {
                            let take = max_chars.min(rest.chars().count());
                            let cut = take;
                            let line: String = rest.chars().take(cut).collect();
                            let line = line.to_owned();
                            p.text(
                                egui::pos2(dx, ly),
                                Align2::LEFT_TOP,
                                line,
                                FontId::proportional(12.5),
                                col(c.secondary),
                            );
                            let used: usize = rest.chars().take(cut).count();
                            rest = &rest[rest
                                .char_indices()
                                .nth(used)
                                .map(|(i, _)| i)
                                .unwrap_or(rest.len())..];
                            ly += 20.0;
                        }
                    }
                }
                y2 += org_card_h;
            }
            // ── btnrow（H5 .btnrow：两列药丸网格——添加到日历 accent ｜ 分享活动软底）──
            y2 += 14.0;
            let bw2 = (w - 40.0 - 10.0) / 2.0;
            let br_ = egui::Rect::from_min_size(egui::pos2(x0 + 20.0, y2), egui::vec2(bw2, 44.0));
            let bresp = ui.interact(br_, egui::Id::unique("addcal"), Sense::click());
            p.rect_filled(
                br_,
                12.0,
                if over {
                    col(c.accent.gamma_multiply(0.4))
                } else {
                    col(c.accent)
                },
            );
            p.text(
                br_.center(),
                Align2::CENTER_CENTER,
                "📅 添加到日历",
                FontId::proportional(13.5),
                col(Color32::WHITE),
            );
            if bresp.clicked() && !over {
                let ics = crate::data::build_ics(&ev);
                let path = std::env::temp_dir().join("alcbc-event.ics");
                let _ = std::fs::write(&path, ics);
                open_system(&path.to_string_lossy());
            }
            // 分享活动：桌面兜底 = 复制深链到剪贴板（H5 桌面路径同款；按钮文字反馈 2.6s）
            let sr_ = egui::Rect::from_min_size(
                egui::pos2(x0 + 20.0 + bw2 + 10.0, y2),
                egui::vec2(bw2, 44.0),
            );
            let sresp = ui.interact(sr_, egui::Id::unique("sharebtn"), Sense::click());
            let shared = (app.now_ts() as f64) < app.share_msg_until || app.share_working;
            p.rect_filled(sr_, 12.0, col(sheet_soft));
            let share_label = if app.share_working {
                "生成中…"
            } else if shared {
                if app.share_ok {
                    "✓ 已复制，去微信粘贴"
                } else {
                    "✗ 复制失败"
                }
            } else {
                "分享活动"
            };
            let tg = p.layout_no_wrap(
                share_label.to_owned(),
                FontId::proportional(13.5),
                Color32::WHITE,
            );
            let icon_w = if shared || app.share_working {
                0.0
            } else {
                16.0
            };
            let sx = sr_.center().x - (icon_w + 6.0 + tg.size().x) / 2.0;
            let yc = sr_.center().y;
            if !shared {
                // share-nodes 图标（24 viewBox：三圆 r2.9 + 两连线，×0.667）
                let sc = 16.0 / 24.0;
                let pt = |vx: f32, vy: f32| egui::pos2(sx + vx * sc, yc + (vy - 12.0) * sc);
                for (cx2, cy2) in [(6.2f32, 12.0), (17.4, 5.6), (17.4, 18.4)] {
                    p.circle_stroke(pt(cx2, cy2), 2.9 * sc, Stroke::new(1.6, col(c.text)));
                }
                p.line_segment(
                    [pt(8.9, 10.6), pt(14.7, 7.2)],
                    Stroke::new(1.6, col(c.text)),
                );
                p.line_segment(
                    [pt(8.9, 13.4), pt(14.7, 16.8)],
                    Stroke::new(1.6, col(c.text)),
                );
            }
            p.text(
                egui::pos2(sx + icon_w + 6.0 + tg.size().x / 2.0, yc),
                Align2::CENTER_CENTER,
                share_label,
                FontId::proportional(13.5),
                col(if app.share_working || !app.share_ok {
                    c.secondary
                } else if shared {
                    c.accent
                } else {
                    c.text
                }),
            );
            if sresp.clicked() && !app.share_working {
                app.share_working = true;
                let ev2 = ev.clone();
                let tx = app.share_tx.clone();
                std::thread::spawn(move || {
                    let r = crate::share::share_to_clipboard(&ev2);
                    let _ = tx.send(r);
                });
            }
            // H5 .sclose：✕ 圆钮叠在 sheet 右上角
            let xr = egui::Rect::from_center_size(
                egui::pos2(sr.right() - 12.0 - 17.0, sr.top() + 10.0 + 17.0),
                egui::vec2(34.0, 34.0),
            );
            let xresp = ui.interact(xr, egui::Id::unique("sclose"), Sense::click());
            p.circle_filled(xr.center(), 17.0, Color32::from_black_alpha(82));
            p.text(
                xr.center(),
                Align2::CENTER_CENTER,
                "✕",
                FontId::proportional(14.0),
                Color32::WHITE,
            );
            if xresp.clicked() {
                close = true;
            }
        });
    // H5 关闭路径：✕ 钮 / 点遮罩 / Esc
    if close || backdrop_click || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.detail = None;
    }
}

// ── 月份进度条（基准截图 1 底部）───────────────────────────

/// 盘面投影纹理（H5 亮色 box-shadow 的逐像素高斯近似）：
/// 280×280，盘半径 75；双层 box-shadow（dy18 blur36 a.10 + dy4 blur10 a.06）
/// 色值 rgba(34,51,74)。smoothstep 衰减，越出盘缘越透明
fn plate_shadow_image() -> egui::ColorImage {
    const S: usize = 280;
    const R: f32 = 75.0;
    let c = S as f32 / 2.0;
    let fade = |d: f32, blur: f32| {
        let t = ((d - R) / blur).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    };
    let mut pixels = Vec::with_capacity(S * S);
    for y in 0..S {
        for x in 0..S {
            let (fx, fy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d1 = ((fx).powi(2) + (fy - 18.0).powi(2)).sqrt();
            let d2 = ((fx).powi(2) + (fy - 4.0).powi(2)).sqrt();
            let a = (0.10 * fade(d1, 36.0) + 0.06 * fade(d2, 10.0)).min(1.0);
            pixels.push(Color32::from_rgba_unmultiplied(
                34,
                51,
                74,
                (a * 255.0).round() as u8,
            ));
        }
    }
    egui::ColorImage::new([S, S], pixels)
}

fn mprog(app: &mut App, ui: &mut egui::Ui) {
    let c = app.colors.clone();
    let pre = calendar::month_prefix(app.y, app.m);
    let now = app.now_ts();
    let mut tot = 0usize;
    let mut done = 0usize;
    let mut live = 0usize;
    if let Some(v) = &app.events {
        for e in v.iter() {
            if calendar::key_of(e.start).starts_with(&pre) {
                tot += 1;
                // cancelled/hidden 场已在 parse 剔除（2026-12-31 口径），
                // 这里只剩纯时间判定
                if now > e.end {
                    done += 1;
                } else if now >= e.start {
                    live += 1;
                }
            }
        }
    }
    if tot == 0 {
        return;
    }
    // H5 口径 Math.round(done*100/tot)：整数除法会把 20/22 截成 90%（应为 91%）
    let pct = (done as f32 * 100.0 / tot as f32).round();
    // H5 数据唤醒动画：数字 0→目标、弧 0→目标（Ease Out Cubic 1200ms）。
    // 同月只播一次（60s 重渲染/重进视图不重播），月切换重播
    let ym = (app.y, app.m);
    if app.mprog_played != Some(ym) {
        app.mprog_played = Some(ym);
        app.mprog_anim = Some(std::time::Instant::now());
    }
    let (d_done, d_live, d_pct) = if let Some(t0) = app.mprog_anim {
        let t = (t0.elapsed().as_secs_f32() / 1.2).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        if t < 1.0 {
            ui.ctx().request_repaint();
            (
                (done as f32 * e).round() as u32,
                (live as f32 * e).round() as u32,
                pct * e,
            )
        } else {
            app.mprog_anim = None;
            (done as u32, live as u32, pct)
        }
    } else {
        (done as u32, live as u32, pct)
    };
    let done = d_done;
    let live = d_live;
    let pct = d_pct;
    // ── 圆环进度（对齐 H5 v278：拟物盘面 + 珊瑚渐变粗弧 + 中心百分比细字；
    //    12 点偏左 8° 起逆时针，弧厚≈盘径 22%，与参考图同几何）
    ui.add_space(16.0);
    let ring_r = 75.0_f32;
    // 水平居中（H5 .mprog{align-items:center}；egui 默认左对齐）
    let rrect = ui
        .with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.allocate_exact_size(egui::vec2(ring_r * 2.0, ring_r * 2.0), Sense::hover())
                .0
        })
        .inner;
    let ctr = rrect.center();
    let p = ui.painter().clone();

    // 盘面：H5 .ring 盘面 radial-gradient（亮色：#fff 49%→#e8eaee 55%→#ccd0d5 82%
    // →#e4e7ea 92%→#fff 97%）——按渐变分环带近似；旧版把 82% 灰平涂成宽环带，
    // 缺口处露出又宽又深的灰沟（亮色失真根因）
    if c.dark {
        p.circle_filled(ctr, ring_r, c.surface);
        p.circle_filled(ctr, ring_r * 0.92, Color32::from_rgb(0x36, 0x2C, 0x24)); // 55% / 92%
        p.circle_filled(ctr, ring_r * 0.82, Color32::from_rgb(0x46, 0x39, 0x31)); // 82%
        p.circle_filled(ctr, ring_r * 0.55, c.surface);                           // 49% 内圆
        p.circle_filled(ctr, ring_r * 0.49, c.surface);
        // 暗色规则05：阴影失效改细边框承担分区
        p.add(egui::Shape::Circle(egui::epaint::CircleShape {
            center: ctr,
            radius: ring_r - 0.5,
            fill: Color32::TRANSPARENT,
            stroke: Stroke::new(1.0, c.card_line),
        }));
    } else {
        let rgb = |r: u8, g: u8, b: u8| Color32::from_rgb(r, g, b);
        // H5 亮色 .ring box-shadow（暗色为 none）：0 18px 36px rgba(34,51,74,.10)
        // + 0 4px 10px rgba(34,51,74,.06)。真·高斯衰减纹理（逐像素 alpha 预生成，
        // 缓存在 ctx data）：硬边圆叠层无法还原 blur，只会看着像脱节的灰环
        // 稳定字符串缓存键（Id::unique 会导致纹理每帧重建，勿改）
        #[allow(deprecated)]
        let tex_key = egui::Id::new("mprog-plate-shadow");
        let cached = ui
            .ctx()
            .data_mut(|d| d.get_temp::<egui::TextureHandle>(tex_key));
        let tex = cached.unwrap_or_else(|| {
            let tex = ui.ctx().load_texture(
                "mprog-plate-shadow",
                plate_shadow_image(),
                egui::TextureOptions::LINEAR,
            );
            ui.ctx()
                .data_mut(|d| d.insert_temp(tex_key, tex.clone()));
            tex
        });
        let sh_size = ring_r * 2.0 + 130.0; // 纹理设计尺度 280（ring_r=75 时恰为 1:1）
        let sh_rect = egui::Rect::from_center_size(ctr, egui::vec2(sh_size, sh_size));
        p.image(
            tex.id(),
            sh_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        // 盘面 = H5 radial-gradient 真插值（annulus 顶点色，旧版平灰环带太深）
        p.circle_filled(ctr, ring_r, Color32::WHITE);
        let stops = [
            (ring_r * 0.49, rgb(0xFF, 0xFF, 0xFF)),
            (ring_r * 0.55, rgb(0xE8, 0xEA, 0xEE)),
            (ring_r * 0.82, rgb(0xCC, 0xD0, 0xD5)),
            (ring_r * 0.92, rgb(0xE4, 0xE7, 0xEA)),
            (ring_r * 0.97, rgb(0xFF, 0xFF, 0xFF)),
        ];
        let seg = 64usize;
        for w in stops.windows(2) {
            let (r_in, c_in) = w[0];
            let (r_out, c_out) = w[1];
            let mut mesh = egui::Mesh::default();
            for i in 0..=seg {
                let a = i as f32 / seg as f32 * std::f32::consts::TAU;
                let (dx, dy) = (a.cos(), a.sin());
                mesh.colored_vertex(
                    egui::pos2(ctr.x + r_in * dx, ctr.y + r_in * dy),
                    c_in,
                );
                mesh.colored_vertex(
                    egui::pos2(ctr.x + r_out * dx, ctr.y + r_out * dy),
                    c_out,
                );
                if i > 0 {
                    let b = (i * 2) as u32;
                    mesh.add_triangle(b - 2, b - 1, b);
                    mesh.add_triangle(b - 1, b + 1, b);
                }
            }
            p.add(egui::Shape::mesh(mesh));
        }
        p.circle_filled(ctr, ring_r * 0.49, Color32::WHITE); // ≤49% 内盘
    }
    if c.dark {
        // 暗色规则05：阴影失效改细边框承担分区
        p.add(egui::Shape::Circle(egui::epaint::CircleShape {
            center: ctr,
            radius: ring_r - 0.5,
            fill: Color32::TRANSPARENT,
            stroke: Stroke::new(1.0, c.card_line),
        }));
    }

    // 珊瑚弧：渐变沿弧从顶帽(浅)到端帽(深)，圆角端帽；阴影用 3 层偏移低透明副本近似模糊
    if pct > 0.0 {
        let (r_mid, half_w) = (53.75_f32, 16.25_f32); // 弧带中线/半厚（H5 r43±13 ×1.25）
        let a0 = -98.0_f32.to_radians();
        // 圆头端帽视觉外伸补偿（H5 同款 dash = pct*C - 26）：两端各延伸
        // half_w 弧长（角度 = half_w/r_mid ≈ 每端 4.8% 圆周），不减的话
        // ≥91% 视觉就闭环了（95% 时缺口 18° 被两端帽填满）。
        // 100% 例外（H5 v328 同款）：整圆 sweep=TAU 且不补端帽——带缺口
        // 公式在满环留 15.9° 缺口，端帽相接会出一道接口痕
        let full = pct >= 100.0;
        let sweep = if full {
            std::f32::consts::TAU
        } else {
            (pct as f32 / 100.0 * std::f32::consts::TAU
                - 2.0 * half_w / r_mid)
                .max(0.0)
        };
        let (c_light, c_deep) = (
            Color32::from_rgb(0xF8, 0x8E, 0x6C),
            Color32::from_rgb(0xF1, 0x56, 0x52),
        );
        let mix = |a: Color32, b: Color32, t: f32| -> Color32 {
            let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
            Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), 255)
        };
        let shadow_col = |al: f32| {
            // 真·半透明（原写法 alpha=255 把透明度乘进 RGB → 实心暗红条带）
            Color32::from_rgba_unmultiplied(
                0xA8,
                0x44,
                0x3A,
                (al * 255.0).round() as u8,
            )
        };
        // 阴影带宽 = 主带宽 + blur 扩散（模拟 feDropShadow 的 4px 高斯外溢）
        let half_w_s = half_w + 3.0;
        // 取色改为按顶点 x（H5 同款屏幕水平渐变，右浅左深跨整盘）：沿弧渐变
        // （起点浅→终点深）在 100% 整圆时首尾于 12 点位相接，浅色贴深色出
        // 明显色差接口（2026-12-31）；水平渐变处处连续，部分弧也更贴 H5 观感
        let ribbon = |p: &egui::Painter, dy: f32, hw: f32,
                      col_at: &dyn Fn(f32) -> Color32, caps: bool| {
            let mut mesh = egui::Mesh::default();
            let n = 72usize;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let a = a0 - sweep * t; // 逆时针：角度递减
                let (dx, dyv) = (a.cos(), a.sin());
                let col = col_at(ctr.x + r_mid * dx);
                mesh.colored_vertex(
                    egui::pos2(ctr.x + (r_mid + hw) * dx, ctr.y + dy + (r_mid + hw) * dyv),
                    col,
                );
                mesh.colored_vertex(
                    egui::pos2(ctr.x + (r_mid - hw) * dx, ctr.y + dy + (r_mid - hw) * dyv),
                    col,
                );
                if i > 0 {
                    let b = (i * 2) as u32;
                    mesh.add_triangle(b - 2, b - 1, b);
                    mesh.add_triangle(b - 1, b + 1, b);
                }
            }
            p.add(egui::Shape::mesh(mesh));
            if !caps {
                return;
            }
            // 圆角端帽：主弧两端各补一个半径=半厚的圆（阴影层不补，避免帽点叠脏边）
            let a1 = a0 - sweep;
            let (c0, c1) = (
                col_at(ctr.x + r_mid * a0.cos()),
                col_at(ctr.x + r_mid * a1.cos()),
            );
            p.circle_filled(
                egui::pos2(ctr.x + r_mid * a0.cos(), ctr.y + dy + r_mid * a0.sin()),
                hw,
                c0,
            );
            p.circle_filled(
                egui::pos2(ctr.x + r_mid * a1.cos(), ctr.y + dy + r_mid * a1.sin()),
                hw,
                c1,
            );
        };
        // 弧影（H5 feDropShadow dy=7 blur=4 #a8443a 22%）：亮色收敛成 2 层
        // 低透明微偏移（缺口里不再糊出灰斑），暗色保留 5 层高斯（暗底融合好）
        if c.dark {
            let gauss = |dy: f32| (-(dy - 7.0).powi(2) / (2.0 * 4.0_f32.powi(2))).exp();
            let w_sum: f32 = [3.0, 5.0, 7.0, 9.0, 11.0].iter().map(|&d| gauss(d)).sum();
            for dy in [3.0, 5.0, 7.0, 9.0, 11.0] {
                let al = 0.22 * gauss(dy) / w_sum;
                let s = shadow_col(al);
                ribbon(&p, dy, half_w_s, &|_| s, false);
            }
        } else {
            // 亮色：单层贴弧微影（H5 blur4 在亮底上只有贴边一点点，
            // 外扩大了会在缺口里糊出灰斑）
            let s = shadow_col(0.05);
            ribbon(&p, 4.0, half_w + 1.0, &|_| s, false);
        }
        ribbon(&p, 0.0, half_w, &|x| {
            // H5 linearGradient x1=1→x2=0：跨整盘右浅左深，连续无接口
            let t = ((ctr.x + ring_r - x) / (2.0 * ring_r)).clamp(0.0, 1.0);
            mix(c_light, c_deep, t)
        }, !full);
    }

    // 中心百分比（H5 v278：21px 细体灰）
    let pct_col = if c.dark {
        c.secondary
    } else {
        Color32::from_rgb(0x7F, 0x83, 0x88)
    };
    p.text(
        ctr,
        Align2::CENTER_CENTER,
        format!("{}%", pct as i32),
        FontId::proportional(21.0),
        pct_col,
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("已结束: ").size(12.0).color(c.secondary));
        ui.label(
            RichText::new(done.to_string())
                .strong()
                .size(12.0)
                .color(c.accent),
        );
        if live > 0 {
            ui.label(
                RichText::new(format!(" · 进行中: "))
                    .size(12.0)
                    .color(c.secondary),
            );
            ui.label(
                RichText::new(live.to_string())
                    .strong()
                    .size(12.0)
                    .color(c.accent),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(tot.to_string())
                    .strong()
                    .size(12.0)
                    .color(c.accent),
            );
            ui.label(RichText::new("本月: ").size(12.0).color(c.secondary));
        });
    });
}

// ── 导航 ────────────────────────────────────────────────────

fn jump_to_key(app: &mut App, key: &str) {
    let y: i64 = key[0..4].parse().unwrap_or(2026);
    let m: u32 = key[5..7].parse().unwrap_or(1);
    app.y = y;
    app.m = m;
    app.sel = Some(key.to_owned());
}

// ── 节目单解析（H5 progRows 同款）───────────────────────────

#[derive(Clone, Debug)]
pub(crate) enum ProgRow {
    /// 表格行：时间 | 事项 | 人员
    Table {
        t: String,
        item: String,
        who: String,
    },
    /// 整行：cls = hi(accent) / muted(圣餐) / ink(正文)；ind = 缩进 16px
    Full {
        txt: String,
        hi: bool,
        muted: bool,
        ind: bool,
    },
}

/// H5 progRows：首行=讲道人；「事项 时间 · 角色 人员」拆表；场地及预备拆条缩进；
/// 题目行 accent；圣餐行 muted。
/// 容错（2026-12-27 Leah 事故）：wp-admin 文本框把软换行固化成硬折行，
/// 以空白开头的续行拼回上一条，人名/半截事项不再散架成新行。
pub(crate) fn prog_rows(prog: &str) -> (String, Vec<ProgRow>) {
    let mut merged: Vec<String> = Vec::new();
    for ln in prog.lines() {
        let cont = ln.starts_with(' ') || ln.starts_with('\t');
        if cont && !merged.is_empty() {
            let last = merged.last_mut().expect("checked non-empty");
            last.push(' ');
            last.push_str(ln.trim());
        } else {
            merged.push(ln.to_owned());
        }
    }
    let mut lines = merged.into_iter();
    let first = lines.next().unwrap_or_default().trim().to_owned();
    let mut rows = Vec::new();
    for raw in lines {
        let ln = raw.trim();
        if ln.is_empty() {
            continue;
        }
        // 找「H:MM - H:MM」时间段（支持 - 与 –；H:MM 与 HH:MM 都认，对齐 H5 正则 \d{1,2}）
        let b = ln.as_bytes();
        // i 处是否是时间开头，返回该时间字节数（1-2 位小时 + : + 2 位分）
        let time_len = |i: usize| -> Option<usize> {
            if i >= b.len() || !b[i].is_ascii_digit() {
                return None;
            }
            if i > 0 && b[i - 1].is_ascii_digit() {
                return None; // 不吃 HH 的后半
            }
            let mut h = i;
            while h < b.len() && b[h].is_ascii_digit() && h - i < 2 {
                h += 1;
            }
            if h == i || h >= b.len() || b[h] != b':' {
                return None;
            }
            let m = h + 1;
            if m + 2 <= b.len() && b[m].is_ascii_digit() && b[m + 1].is_ascii_digit() {
                Some(h + 3 - i)
            } else {
                None
            }
        };
        let mut span: Option<(usize, usize)> = None;
        for i in 1..b.len() {
            // H5 正则要求事项非空（(.+?)\s+），行首直接是时间不成表
            if let Some(l1) = time_len(i) {
                let mut j = i + l1;
                while j < b.len() && b[j] == b' ' {
                    j += 1;
                }
                // 分隔符：'-' 或 '–'(E2 80 93)
                let dash = j < b.len()
                    && (b[j] == b'-'
                        || (b[j] == 0xE2
                            && j + 2 < b.len()
                            && b[j + 1] == 0x80
                            && b[j + 2] == 0x93));
                if !dash {
                    continue;
                }
                j += if b[j] == b'-' { 1 } else { 3 };
                while j < b.len() && b[j] == b' ' {
                    j += 1;
                }
                if let Some(l2) = time_len(j) {
                    span = Some((i, j + l2));
                    break;
                }
            }
        }
        if let Some((s, e)) = span {
            let t = ln[s..e].trim().to_owned();
            let item = ln[..s].trim().to_owned();
            let rest = ln[e..].trim();
            let parts: Vec<&str> = if rest.is_empty() {
                vec![""]
            } else {
                rest.split('·').collect()
            };
            for px in parts {
                let px = px.trim();
                if px.is_empty() {
                    rows.push(ProgRow::Table {
                        t: t.clone(),
                        item: item.clone(),
                        who: String::new(),
                    });
                    continue;
                }
                // 只认已知角色词，避免人名被拆
                let role = ["带领", "读经", "讲员", "主讲"]
                    .iter()
                    .find(|r| {
                        px.starts_with(**r)
                            && px[r.len()..].chars().next().map_or(false, |c| c == ' ')
                    })
                    .copied();
                if let Some(r) = role {
                    rows.push(ProgRow::Table {
                        t: t.clone(),
                        item: r.to_owned(),
                        who: px[r.len()..].trim().to_owned(),
                    });
                } else {
                    rows.push(ProgRow::Table {
                        t: t.clone(),
                        item: item.clone(),
                        who: px.to_owned(),
                    });
                }
            }
        } else if let Some(prep) = ln
            .strip_prefix("场地及预备：")
            .or(ln.strip_prefix("场地及预备:"))
        {
            rows.push(ProgRow::Full {
                txt: "场地及预备：".to_owned(),
                hi: false,
                muted: false,
                ind: false,
            });
            for px in prep.split('·') {
                let px = px.trim();
                if !px.is_empty() {
                    rows.push(ProgRow::Full {
                        txt: px.to_owned(),
                        hi: false,
                        muted: false,
                        ind: true,
                    });
                }
            }
        } else if ln.starts_with("题目") {
            rows.push(ProgRow::Full {
                txt: ln.to_owned(),
                hi: true,
                muted: false,
                ind: false,
            });
        } else {
            rows.push(ProgRow::Full {
                txt: ln.to_owned(),
                hi: false,
                muted: ln.contains("圣餐"),
                ind: false,
            });
        }
    }
    (first, rows)
}

// H5 buildICS 桌面等价：已上提为服务层 data::build_ics（GUI 与 CLI 共用）

#[cfg(test)]
mod prog_tests {
    use super::*;

    #[test]
    fn prog_rows_joins_wrapped_continuation_lines() {
        // 2026-12-27 Leah 事故：wp-admin 粘贴固化软换行，续行以空格开头
        let prog = "讲道 Allan 牧师\n题目《待定》\n儿童主日学\n 14:15-16:30 · Judy\n\
                    成人主日学 14:00-15:00 ·\n Frank\n\
                    场地及预备：竖牌 Jerry · 清洁 车弟兄 / 晓红 /\n Leah · 茶歇 June / Leah";
        let (first, rows) = prog_rows(prog);
        assert_eq!(first, "讲道 Allan 牧师");
        assert!(
            rows.iter().any(|r| matches!(r,
                ProgRow::Table { item, who, .. } if item == "儿童主日学" && who == "Judy")),
            "儿童主日学行拼回：Judy 归位"
        );
        assert!(
            rows.iter()
                .any(|r| matches!(r, ProgRow::Table { who, .. } if who == "Frank")),
            "Frank 拼回上一条"
        );
        let fulls: Vec<&str> = rows
            .iter()
            .filter_map(|r| match r {
                ProgRow::Full { txt, .. } => Some(txt.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            fulls
                .iter()
                .any(|t| t.contains("清洁 车弟兄 / 晓红 / Leah")),
            "Leah 归清洁"
        );
        assert!(
            fulls.iter().all(|t| !t.starts_with("Leah ·")),
            "无散架的 Leah 行"
        );
    }
}
