//! ALCBC 教会动态 · 桌面对照原型（egui + fastframe-theme）
//! 数据：EventOn REST 全量 → 客户端按月过滤（与 H5 同口径，固定卡尔加里 UTC-6）
// 正式版编译为 GUI 子系统（双击不开黑框）；debug 保留控制台方便看日志
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod audio;
mod calendar;
mod cli;
mod data;
mod imgloader;
mod share; // 分享卡 PNG 生成（macOS 分享面板 / Windows 剪贴板共用）
mod theme;
mod ui;

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use data::FetchMsg;

pub const WN: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

/// 底部 dock 四视图（对齐 H5：日历/列表/讲道/关于；语音搜索为网页端专属）
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Cal,
    List,
    Preach,
    About,
}

/// 主题三档（对齐 H5 关于页开关：跟随系统/明亮/暗）
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThemeMode {
    Auto,
    Light,
    Dark,
}

pub struct App {
    tx: Sender<FetchMsg>,
    rx: Receiver<FetchMsg>,
    pub view: View,
    /// 进度环唤醒动画起点（H5 wakeKey：同月只播一次，月切换重播）
    pub mprog_anim: Option<std::time::Instant>,
    pub mprog_played: Option<(i64, u32)>,
    pub theme_mode: ThemeMode,
    pub events: Option<std::sync::Arc<Vec<data::Event>>>,
    pub error: Option<String>,
    pub sermons: Option<std::sync::Arc<Vec<data::Sermon>>>,
    pub sermons_error: Option<String>,
    pub sermons_started: bool,
    pub worship: Option<std::collections::HashMap<String, String>>,
    pub detail: Option<data::Event>,
    pub audio: audio::AudioHandle,
    pub y: i64,
    pub m: u32,
    pub sel: Option<String>,
    pub colors: theme::Colors,
    /// CLI 注入：启动后打开指定活动详情（events 到达时兑现一次）
    pending_open: Option<String>,
    /// CLI 注入：启动后播放指定讲道（sermons 到达时兑现一次；序号 1 起或标题子串）
    pending_play: Option<String>,
    /// CLI --date 注入的选中日期不被 resel() 覆盖
    skip_resel: bool,
    /// 分享反馈：文案显示到该时间戳为止
    pub share_msg_until: f64,
    /// 分享反馈正/误（✓ 已复制 / ✗ 失败）
    pub share_ok: bool,
    /// 分享卡生成中（后台线程拉海报/画图/进剪贴板）
    pub share_working: bool,
    share_tx: Sender<Result<(), String>>,
    share_rx: Receiver<Result<(), String>>,
    fonts_done: bool,
}

impl App {
    fn new(opts: cli::GuiOpts) -> Self {
        let today = calendar::key_of(Self::now_ts_static());
        let (y, m, sel, skip_resel) = match opts.date.as_deref() {
            Some(d) => (
                d[0..4].parse().unwrap_or(2026),
                d[5..7].parse().unwrap_or(1),
                Some(d.to_owned()),
                true,
            ),
            None => (
                today[0..4].parse().unwrap_or(2026),
                today[5..7].parse().unwrap_or(1),
                Some(today.clone()),
                false,
            ),
        };
        let (tx, rx) = mpsc::channel();
        let (share_tx, share_rx) = mpsc::channel();
        let mut app = Self {
            tx: tx.clone(),
            rx,
            view: opts.view.unwrap_or(View::Cal),
            theme_mode: opts.theme.unwrap_or(ThemeMode::Auto),
            mprog_anim: None,
            mprog_played: None,
            events: None,
            error: None,
            sermons: None,
            sermons_error: None,
            sermons_started: false,
            worship: None,
            detail: None,
            audio: audio::spawn(),
            y,
            m,
            sel,
            colors: theme::DARK,
            pending_open: opts.open_event,
            pending_play: opts.play,
            skip_resel,
            share_msg_until: 0.0,
            share_ok: true,
            share_working: false,
            share_tx,
            share_rx,
            fonts_done: false,
        };
        app.start_events();
        app.start_sermons(); // 启动即预取，讲道 tab 秒开
        app.start_worship(); // 节目单也启动并发拉（详情弹窗秒开）
        app
    }

    pub fn start_events(&mut self) {
        data::spawn_events(self.tx.clone());
    }

    pub fn start_sermons(&mut self) {
        if self.sermons_started {
            return;
        }
        self.sermons_started = true;
        data::spawn_sermons(self.tx.clone());
    }

    pub fn start_worship(&mut self) {
        if self.worship.is_some() {
            return;
        }
        data::spawn_worship(self.tx.clone());
    }

    /// UI 层要「现在」：启动时定格即可（原型不做分钟级刷新）
    pub fn now_ts(&self) -> i64 {
        Self::now_ts_static()
    }

    fn now_ts_static() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
    }

    /// H5 pickSelected 语义：今天在本月选今天，否则选本月第一个有活动的日子
    pub fn resel(&mut self) {
        let today = calendar::key_of(self.now_ts());
        if calendar::month_prefix(self.y, self.m) == today[..7] {
            self.sel = Some(today);
            return;
        }
        let pre = calendar::month_prefix(self.y, self.m);
        self.sel = self.events.as_ref().and_then(|v| {
            v.iter()
                .map(|e| calendar::key_of(e.start))
                .find(|k| k.starts_with(&pre))
        });
    }

    fn poll(&mut self) {
        // 分享卡后台生成结果（独立通道）
        while let Ok(r) = self.share_rx.try_recv() {
            self.share_working = false;
            self.share_ok = r.is_ok();
            self.share_msg_until = Self::now_ts_static() as f64 + 2.6;
        }
        loop {
            match self.rx.try_recv() {
                Ok(FetchMsg::Events(Ok(v))) => {
                    let arc = std::sync::Arc::new(v);
                    self.events = Some(arc.clone());
                    self.error = None;
                    if let Some(id) = self.pending_open.take() {
                        match arc.iter().find(|e| e.id == id) {
                            Some(ev) => self.detail = Some(ev.clone()),
                            None => eprintln!("[cli] --open-event: 未找到活动 {id}"),
                        }
                    } else if !self.skip_resel {
                        self.resel();
                    }
                }
                Ok(FetchMsg::Events(Err(e))) => self.error = Some(e),
                Ok(FetchMsg::Sermons(Ok(v))) => {
                    let arc = std::sync::Arc::new(v);
                    self.sermons = Some(arc.clone());
                    self.sermons_error = None;
                    if let Some(spec) = self.pending_play.take() {
                        let found = spec
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=arc.len()).contains(n))
                            .map(|n| arc[n - 1].clone())
                            .or_else(|| arc.iter().find(|s| s.title.contains(&spec)).cloned());
                        match found {
                            Some(s) => {
                                eprintln!("[cli] --play: {}", s.title);
                                self.audio.play(&s.audio, &s.title, &s.link);
                            }
                            None => eprintln!("[cli] --play: 未匹配讲道 {spec}"),
                        }
                    }
                }
                Ok(FetchMsg::Sermons(Err(e))) => self.sermons_error = Some(e),
                Ok(FetchMsg::Worship(Ok(m))) => {
                    crate::share::set_worship(m.clone());
                    self.worship = Some(m);
                }
                Ok(FetchMsg::Worship(Err(_))) => {} // 节目单取不到就不显示，不影响其他
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    /// 中文字体：egui 默认字体无 CJK 字形，按候选顺序加载本机字体
    fn install_fonts(ctx: &egui::Context) {
        // 单字体 TTF 优先（TTC 集合 ab_glyph 解析不稳，会 panic；仅作末位兜底）
        const CANDIDATES: [&str; 5] = [
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\Deng.ttf",
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simsun.ttc",
            r"C:\Windows\Fonts\msyhbd.ttc",
        ];
        for path in CANDIDATES {
            if let Ok(bytes) = std::fs::read(path) {
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "cjk".to_owned(),
                    std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                );
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    fam.push("cjk".to_owned());
                }
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                    fam.push("cjk".to_owned());
                }
                // 标题字体族「yahei」：微软雅黑**粗体**（egui 的 strong() 只变色不加粗，
                // 对齐 tauri/浏览器的粗体标题渲染）；逐级回落 cjk
                let yahei_src = [r"C:\Windows\Fonts\msyhbd.ttc", r"C:\Windows\Fonts\msyh.ttc"]
                    .iter()
                    .find_map(|p| std::fs::read(p).ok());
                if let Some(b) = yahei_src {
                    fonts.font_data.insert(
                        "yahei".to_owned(),
                        std::sync::Arc::new(egui::FontData::from_owned(b)),
                    );
                }
                let yahei_fam = if fonts.font_data.contains_key("yahei") {
                    vec!["yahei".to_owned(), "cjk".to_owned()]
                } else {
                    vec!["cjk".to_owned()]
                };
                fonts
                    .families
                    .insert(egui::FontFamily::Name("yahei".into()), yahei_fam);
                ctx.set_fonts(fonts);
                return;
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        capture_ns_view(_frame);
        if !self.fonts_done {
            Self::install_fonts(ui.ctx());
            egui_extras::install_image_loaders(ui.ctx());
            // 自定义 http(s) loader（后注册先尝试）：磁盘缓存 + 代理回落，接管默认 EhttpLoader
            ui.ctx()
                .add_bytes_loader(std::sync::Arc::new(imgloader::DiskHttpLoader::default()));
            self.fonts_done = true;
        }
        self.poll();
        // 主题三档：跟随系统（两套 visuals 各归各位）/ 明亮 / 暗。
        // FollowSystem 时 egui 自动按系统选槽位，两个槽位都套好调色板即可。
        match self.theme_mode {
            ThemeMode::Auto => {
                ui.ctx().set_theme(egui::ThemePreference::System);
                theme::LIGHT.apply_of(ui.ctx(), egui::Theme::Light);
                theme::DARK.apply_of(ui.ctx(), egui::Theme::Dark);
                self.colors = theme::Colors::of_theme(ui.ctx().theme() == egui::Theme::Dark);
            }
            ThemeMode::Light => {
                ui.ctx().set_theme(egui::Theme::Light);
                theme::LIGHT.apply_of(ui.ctx(), egui::Theme::Light);
                self.colors = theme::LIGHT;
            }
            ThemeMode::Dark => {
                ui.ctx().set_theme(egui::Theme::Dark);
                theme::DARK.apply_of(ui.ctx(), egui::Theme::Dark);
                self.colors = theme::DARK;
            }
        }
        ui::draw(self, ui);
    }
}

/// 从内嵌 128x128.png 解码窗口图标（失败返回 None，仅影响外观）
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../icons/128x128.png"))
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        width: w,
        height: h,
        rgba: img.into_raw(),
    })
}

/// 系统分享面板：与 alcbc-tauri share_image 同语义——NSImage 交给
/// NSSharingServicePicker，锚在窗口底部正中（对齐 Safari 右键分享行为，
/// 2026-11 Mac Tauri 真机实测：临时文件 URL 会让微信扩展「发送失败」，
/// 必须走 NSImage）。
#[cfg(target_os = "macos")]
static NS_VIEW_PTR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// 启动后第一帧把 winit NSView 指针存下（tauri 的 window.ns_view() 等价物）
#[cfg(target_os = "macos")]
fn capture_ns_view(frame: &eframe::Frame) {
    use raw_window_handle::{HasRawWindowHandle, HasWindowHandle, RawWindowHandle};
    if NS_VIEW_PTR.get().is_some() {
        return;
    }
    if let Some(win) = frame.winit_window() {
        if let Ok(h) = win.window_handle() {
            // rwh 0.6：raw_window_handle 挂在弃用的 HasRawWindowHandle 上，返回 Result
            #[allow(deprecated)]
            if let Ok(RawWindowHandle::AppKit(akh)) = h.raw_window_handle() {
                let _ = NS_VIEW_PTR.set(akh.ns_view.as_ptr() as usize);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn share_image(png: Vec<u8>) -> Result<(), String> {
    use objc2::AnyThread;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSImage, NSSharingServicePicker, NSView};
    use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSRectEdge, NSSize};

    let ptr = *NS_VIEW_PTR.get().ok_or("window not ready")? as *mut NSView;
    // update() 本就运行在 macOS 主线程，直接弹（tauri 版 run_on_main_thread 同理）
    unsafe {
        let view = &*ptr;
        let data = NSData::with_bytes(&png);
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            return Err("分享图解码失败".into());
        };
        let items = NSArray::from_retained_slice(&[Retained::cast_unchecked::<AnyObject>(image)]);
        let picker = NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items);
        let rect = NSRect::new(
            NSPoint::new(view.frame().size.width / 2.0, 0.0),
            NSSize::new(1.0, 1.0),
        );
        picker.showRelativeToRect_ofView_preferredEdge(
            rect,
            view,
            NSRectEdge(NSRectEdge::MinY.0 | NSRectEdge::MinX.0),
        );
    }
    Ok(())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[cfg(not(target_os = "macos"))]
fn share_image(_png: Vec<u8>) -> Result<(), String> {
    Err("not supported".into()) // Windows 没有系统分享面板（与 alcbc-tauri 一致）
}

fn main() -> eframe::Result<()> {
    // GUI 子系统下 CLI 子命令要把 stdout/stderr 挂回调用方终端
    //（Rust std 惰性取 GetStdHandle，附加在首次打印前即可）；双击启动时无父控制台，静默失败无害
    #[cfg(all(target_os = "windows", not(debug_assertions)))]
    if std::env::args().len() > 1 {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(dw_process_id: u32) -> i32;
        }
        unsafe { AttachConsole(u32::MAX) }; // ATTACH_PARENT_PROCESS
    }
    match cli::dispatch(std::env::args().skip(1).collect()) {
        cli::Launch::Cli(code) => std::process::exit(code),
        cli::Launch::Gui(opts) => run_gui(opts),
    }
}

/// Windows 单实例守卫：创建命名互斥量，已存在 = 已有实例在跑 → false。
/// 互斥量句柄故意不关，随进程存活到退出。
#[cfg(target_os = "windows")]
fn single_instance_guard() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attrs: *const u32, initial_owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
    }
    let name: Vec<u16> = "alcbc-h5-rs-single-instance\0".encode_utf16().collect();
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    unsafe { GetLastError() != 183 } // ERROR_ALREADY_EXISTS
}

/// 已有实例时弹系统消息框（比静默退出友好）
#[cfg(target_os = "windows")]
fn notify_already_running() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let text: Vec<u16> = "丰盛教会动态已在运行\0".encode_utf16().collect();
    let cap: Vec<u16> = "丰盛教会动态\0".encode_utf16().collect();
    unsafe { MessageBoxW(0, text.as_ptr(), cap.as_ptr(), 0x40) }; // MB_ICONINFORMATION
}

fn run_gui(opts: cli::GuiOpts) -> eframe::Result<()> {
    // 单实例：命名互斥量已被占 → 弹提示退出（CLI 子命令不受影响）
    #[cfg(target_os = "windows")]
    if !single_instance_guard() {
        notify_already_running();
        return Ok(());
    }
    let options = eframe::NativeOptions {
        // 对齐 alcbc-tauri：420×900 固定竖窗、不可缩放、不可最大化
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("丰盛教会动态 v", env!("CARGO_PKG_VERSION")))
            .with_decorations(false) // 无原生标题条：自绘同色标题栏（ui.rs titlebar）
            .with_inner_size([420.0, 900.0])
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false) // 只保留关闭按钮（对齐手机竖窗形态）
            .with_icon(window_icon().unwrap_or_else(|| {
                // 兜底 1×1 透明图标，绝不因图标缺席 panic
                egui::IconData {
                    width: 1,
                    height: 1,
                    rgba: vec![0, 0, 0, 0],
                }
            })),
        ..Default::default()
    };
    eframe::run_native(
        "alcbc-h5-rs",
        options,
        Box::new(|cc| {
            let _ = cc;
            Ok(Box::new(App::new(opts)))
        }),
    )
}
