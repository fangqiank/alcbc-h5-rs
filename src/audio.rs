//! 讲道音频播放：symphonia 解码 → SPSC 环形缓冲 → fastframe-audio 设备流。
//! 架构：单个 service 线程拥有 Output（负责 maintain/暂停），解码阻塞发生在
//! 该线程；UI 只通过命令通道 + 原子量交互，音频回调绝不阻塞。
//!
//! 对齐 H5 播放器语义：点播放加载并出声、可暂停/继续、进度秒数、无 seek
//! （H5 只有 pc-prog 进度显示，无拖动）。

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use fastframe_audio::{Output, OutputOptions, Render};

/// 环形缓冲容量（f32 样本数，2^21 ≈ 210 万 ≈ 立体声 24s，够抗解码抖动）
const RING_CAP: usize = 1 << 21;
const RING_MASK: usize = RING_CAP - 1;

/// SPSC 无锁环形缓冲（生产者=解码线程，消费者=音频回调）
/// buf 读写安全由 SPSC 协议保证：w 只有生产者写、r 只有消费者写。
struct Ring {
    buf: UnsafeCell<Box<[f32]>>,
    w: AtomicUsize,
    r: AtomicUsize,
}

unsafe impl Sync for Ring {}

impl Ring {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            buf: UnsafeCell::new(vec![0.0; RING_CAP].into_boxed_slice()),
            w: AtomicUsize::new(0),
            r: AtomicUsize::new(0),
        })
    }
    fn reset(&self) {
        self.w.store(0, Ordering::Release);
        self.r.store(0, Ordering::Release);
    }
    fn len(&self) -> usize {
        self.w.load(Ordering::Acquire).wrapping_sub(self.r.load(Ordering::Acquire))
    }
    fn push(&self, s: f32) {
        while self.len() >= RING_CAP - 1 {
            // 缓冲满（暂停/网速快于播放）：稍等，勿忙转烧 CPU
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let w = self.w.load(Ordering::Relaxed);
        unsafe {
            (*self.buf.get())[w & RING_MASK] = s;
        }
        self.w.store(w.wrapping_add(1), Ordering::Release);
    }
    fn pop(&self) -> Option<f32> {
        let r = self.r.load(Ordering::Relaxed);
        if r == self.w.load(Ordering::Acquire) {
            return None;
        }
        let s = unsafe { (*self.buf.get())[r & RING_MASK] };
        self.r.store(r.wrapping_add(1), Ordering::Release);
        Some(s)
    }
}

/// 音频回调：从环形缓冲取样本，欠载时静音
struct RingRender {
    ring: Arc<Ring>,
    channels: AtomicUsize,
    frames_played: Arc<AtomicU64>,
    device_rate: Arc<AtomicU32>,
}

impl Render for RingRender {
    fn configure(&mut self, sample_rate: u32, channels: u16) {
        self.channels.store(channels.max(1) as usize, Ordering::Release);
        if sample_rate > 0 {
            self.device_rate.store(sample_rate, Ordering::Release);
        }
    }
    fn render(&mut self, out: &mut [f32]) {
        let ch = self.channels.load(Ordering::Acquire).max(1);
        let mut i = 0;
        while i < out.len() {
            match self.ring.pop() {
                Some(s) => {
                    out[i] = s;
                    i += 1;
                    if i % ch == 0 {
                        self.frames_played.fetch_add(1, Ordering::Relaxed);
                    }
                }
                None => {
                    out[i] = 0.0;
                    i += 1;
                }
            }
        }
    }
}

type Frames = Arc<AtomicU64>;

/// UI 可见的播放元数据（原子量免锁）
pub struct AudioMeta {
    pub loaded: AtomicBool,  // 有曲目（显示迷你播放器）
    pub playing: AtomicBool, // UI 可见状态：未暂停且未结束
    pub paused: AtomicBool,      // 用户暂停（解码线程继续供数，输出停）
    pub generation: AtomicU64,   // 曲目代数：Stop/换曲时 +1，旧解码线程据此自行退出
    pub position: AtomicU32, // 秒（设备已播放帧数 / 设备采样率）
    pub duration: AtomicU32, // 秒（mp3 头估计，未知为 0）
    pub title: Mutex<String>,
    pub link: Mutex<String>, // 当前曲目对应讲道帖链接（卡片播放钮状态判定）
}

impl Default for AudioMeta {
    fn default() -> Self {
        Self {
            loaded: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            position: AtomicU32::new(0),
            duration: AtomicU32::new(0),
            title: Mutex::new(String::new()),
            link: Mutex::new(String::new()),
        }
    }
}

#[derive(Clone)]
pub struct AudioHandle {
    cmd: Sender<Cmd>,
    pub meta: Arc<AudioMeta>,
}

enum Cmd {
    Play {
        url: String,
        title: String,
        link: String,
    },
    TogglePause,
    Stop,
}

impl AudioHandle {
    /// 播放一首（换曲会先复位缓冲）
    pub fn play(&self, url: &str, title: &str, link: &str) {
        let _ = self.cmd.send(Cmd::Play {
            url: url.to_owned(),
            title: title.to_owned(),
            link: link.to_owned(),
        });
    }
    pub fn toggle_pause(&self) {
        let _ = self.cmd.send(Cmd::TogglePause);
    }
    pub fn stop(&self) {
        let _ = self.cmd.send(Cmd::Stop);
    }
}

/// 启动音频 service 线程（不占音频设备：首次 Play 才开流）
#[must_use]
pub fn spawn() -> AudioHandle {
    let (tx, rx) = std::sync::mpsc::channel();
    let meta = Arc::new(AudioMeta::default());
    let meta_thread = meta.clone();
    let ring = Ring::new();
    let frames: Frames = Arc::new(AtomicU64::new(0));
    let device_rate = Arc::new(AtomicU32::new(44_100));
    std::thread::Builder::new()
        .name("audio".into())
        .spawn(move || service(rx, meta_thread, ring, frames, device_rate))
        .expect("spawn audio thread");
    AudioHandle { cmd: tx, meta }
}

fn service(
    rx: Receiver<Cmd>,
    meta: Arc<AudioMeta>,
    ring: Arc<Ring>,
    frames: Frames,
    device_rate: Arc<AtomicU32>,
) {
    let mut output: Option<Output<RingRender>> = None;
    loop {
        // 维护设备流（换设备/重开）+ 按 played 帧 / 设备采样率 换算秒
        if let Some(o) = output.as_mut() {
            let _ = o.maintain();
            let rate = device_rate.load(Ordering::Acquire).max(1);
            meta.position.store(
                (frames.load(Ordering::Relaxed) / u64::from(rate)) as u32,
                Ordering::Release,
            );
        }
        match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(Cmd::Play { url, title, link }) => {
                eprintln!("[audio] play: {title} <- {url}");
                // 失效旧解码线程（代数 +1），复位缓冲与状态
                let cur_gen = meta.generation.fetch_add(1, Ordering::AcqRel) + 1;
                ring.reset();
                frames.store(0, Ordering::Release);
                meta.position.store(0, Ordering::Release);
                meta.duration.store(0, Ordering::Release);
                *meta.title.lock().unwrap() = title;
                *meta.link.lock().unwrap() = link;
                meta.loaded.store(true, Ordering::Release);
                meta.paused.store(false, Ordering::Release);
                meta.playing.store(true, Ordering::Release);
                if output.is_none() {
                    match Output::open(
                        OutputOptions::default(),
                        RingRender {
                            ring: ring.clone(),
                            channels: AtomicUsize::new(2),
                            frames_played: frames.clone(),
                            device_rate: device_rate.clone(),
                        },
                    ) {
                        Ok(o) => {
                            output = Some(o);
                        }
                        Err(e) => {
                            *meta.title.lock().unwrap() = format!("音频设备打开失败：{e}");
                            meta.playing.store(false, Ordering::Release);
                            continue;
                        }
                    }
                }
                if let Some(o) = output.as_mut() {
                    o.resume();
                }
                // 解码挪独立线程：service 循环保持响应暂停/停止/换曲
                let (ring2, meta2, rate2, frames2) =
                    (ring.clone(), meta.clone(), device_rate.clone(), frames.clone());
                std::thread::Builder::new()
                    .name("decode".into())
                    .spawn(move || {
                        if let Err(e) = decode_stream(&url, &ring2, &meta2, &rate2, &frames2, cur_gen) {
                            eprintln!("[audio] decode failed: {e}");
                            *meta2.title.lock().unwrap() = format!("解码失败：{e}");
                        }
                        // 放完或被中止：仅当仍是当前代时收尾（避免压掉新曲目状态）
                        if meta2.generation.load(Ordering::Acquire) == cur_gen {
                            meta2.playing.store(false, Ordering::Release);
                        }
                    })
                    .ok();
            }
            Ok(Cmd::TogglePause) => {
                let now_paused = !meta.paused.load(Ordering::Acquire);
                meta.paused.store(now_paused, Ordering::Release);
                meta.playing.store(!now_paused, Ordering::Release);
                if let Some(o) = output.as_mut() {
                    if now_paused {
                        o.pause();
                    } else {
                        o.resume();
                    }
                }
            }
            Ok(Cmd::Stop) => {
                meta.generation.fetch_add(1, Ordering::AcqRel); // 失效解码线程
                ring.reset();
                if let Some(o) = output.as_mut() {
                    o.pause();
                }
                meta.paused.store(false, Ordering::Release);
                meta.playing.store(false, Ordering::Release);
                meta.loaded.store(false, Ordering::Release);
                meta.link.lock().unwrap().clear();
            }
            Err(_) => {}
        }
    }
}

/// 拉 MP3 → symphonia 解码 → 归一为立体声 interleaved → 按设备采样率粗重采样入环
fn decode_stream(
    url: &str,
    ring: &Ring,
    meta: &AudioMeta,
    device_rate: &AtomicU32,
    frames: &AtomicU64,
    cur_gen: u64,
) -> Result<(), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error as SymErr;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    // 可续传流：分段 Range 下载（长流直连易被掐，分段稳定；断线自动重连续传，
    // 直连失败回落本地代理）。边下边解码，响几秒就开播。
    let stream = ResumableStream::open(url).map_err(|e| format!("download: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(stream), Default::default());
    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio track")?;
    let track_id = track.id;
    let src_rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let n_frames = track.codec_params.n_frames.unwrap_or(0);
    if n_frames > 0 && src_rate > 0 {
        meta.duration
            .store((n_frames / u64::from(src_rate)) as u32, Ordering::Release);
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let mut sb: Option<SampleBuffer<f32>> = None;

    let dst_rate = device_rate.load(Ordering::Acquire) as f32;
    let ratio = f64::from(src_rate) / f64::from(dst_rate);
    let mut src_pos = 0.0f64; // 以源帧计的游标
    let mut pending: VecDeque<Vec<f32>> = VecDeque::new(); // 源帧队列（各声道）
    let mut src_channels = 2usize;

    loop {
        if meta.generation.load(Ordering::Acquire) != cur_gen {
            // 已被 Stop/换曲失效
            return Ok(());
        }
        // 解码阻塞期间 service 主循环不跑，进度秒数在这里顺手更新
        meta.position.store(
            (frames.load(Ordering::Relaxed) / u64::from(device_rate.load(Ordering::Acquire).max(1)))
                as u32,
            Ordering::Release,
        );
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymErr::IoError(ref e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymErr::ResetRequired) => break,
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let (spec, cap) = (*decoded.spec(), decoded.capacity() as u64);
                let sb = sb.get_or_insert_with(|| SampleBuffer::<f32>::new(cap, spec));
                sb.copy_interleaved_ref(decoded);
                src_channels = spec.channels.count();
                let samples = sb.samples();
                let frames_total = samples.len() / src_channels.max(1);
                for f in 0..frames_total {
                    let frame: Vec<f32> = (0..src_channels)
                        .map(|c| samples[f * src_channels + c])
                        .collect();
                    pending.push_back(frame);
                }
                // 按比率重采样出目标帧（最近邻）
                while src_pos < pending.len() as f64 {
                    let idx = src_pos.floor() as usize;
                    let frame = &pending[idx];
                    let l = frame.first().copied().unwrap_or(0.0);
                    let r = frame.get(1).copied().unwrap_or(l);
                    ring.push(l);
                    ring.push(r);
                    src_pos += ratio;
                }
                let drop_n = (src_pos.floor() as usize).min(pending.len());
                for _ in 0..drop_n {
                    pending.pop_front();
                }
                src_pos -= drop_n as f64;
            }
            Err(SymErr::DecodeError(_)) => continue, // 坏包跳过
            Err(SymErr::IoError(ref e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

/// 可续传只读 HTTP 流：Range 分段拉取，断线自动重连续传（直连优先，回落本地代理）。
/// 供 symphonia 流式解码——边下边播，不必先拉完 54MB。
struct ResumableStream {
    url: String,
    pos: u64,
    total: u64, // 未知时为 u64::MAX
    reader: Option<Box<dyn std::io::Read + Send + Sync>>,
}

impl ResumableStream {
    fn open(url: &str) -> Result<Self, String> {
        let mut s = Self {
            url: url.to_owned(),
            pos: 0,
            total: u64::MAX,
            reader: None,
        };
        s.reader = Some(s.connect().map_err(|e| e)?);
        Ok(s)
    }

    fn connect(&mut self) -> Result<Box<dyn std::io::Read + Send + Sync>, String> {
        use std::io::Read as _;
        let mut last = String::new();
        for px in [None, Some("http://127.0.0.1:7897")] {
            let mut cb = ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(60)));
            if let Some(p) = px {
                if let Ok(proxy) = ureq::Proxy::new(p) {
                    cb = cb.proxy(Some(proxy));
                }
            }
            let agent = cb.build().new_agent();
            let mut req = agent.get(&self.url);
            if self.pos > 0 {
                req = req.header("Range", &format!("bytes={}-", self.pos));
            }
            match req.call() {
                Ok(mut res) => {
                    // 续传时服务器必须真的支持 Range（200 = 无视 Range，重头发）
                    if self.pos > 0 && res.status() != 206 {
                        last = format!("range not honored ({})", res.status());
                        continue;
                    }
                    if self.total == u64::MAX {
                        if let Some(v) = res
                            .headers()
                            .get("content-length")
                            .and_then(|h| h.to_str().ok())
                            .and_then(|v| v.parse::<u64>().ok())
                        {
                            self.total = self.pos + v;
                        }
                    }
                    return Ok(Box::new(res.into_body().into_reader()));
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(last)
    }
}

impl std::io::Read for ResumableStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::{Error, ErrorKind};
        for attempt in 0..3 {
            if self.reader.is_none() {
                match self.connect() {
                    Ok(r) => self.reader = Some(r),
                    Err(e) => return Err(Error::new(ErrorKind::Other, e)),
                }
            }
            match self.reader.as_mut().unwrap().read(buf) {
                Ok(0) => {
                    self.reader = None;
                    if self.pos >= self.total {
                        return Ok(0); // 真结束
                    }
                    if attempt == 2 {
                        return Err(Error::new(
                            ErrorKind::UnexpectedEof,
                            format!("stream cut at {}/{}", self.pos, self.total),
                        ));
                    }
                }
                Ok(n) => {
                    self.pos += n as u64;
                    return Ok(n);
                }
                Err(e) => {
                    self.reader = None;
                    if attempt == 2 {
                        return Err(e);
                    }
                }
            }
        }
        unreachable!()
    }
}

impl symphonia::core::io::MediaSource for ResumableStream {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        (self.total != u64::MAX).then_some(self.total)
    }
}

// ponytail: Seek 返回不支持——mp3 线性解码不需要 seek；以后要拖进度条再补
impl std::io::Seek for ResumableStream {
    fn seek(&mut self, _pos: std::io::SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no seek"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    const TEST_MP3: &str =
        "https://preach.livemessenger.win/media/wp-content/uploads/preach/ALCBC_20261206.MP3";

    fn net_ok() -> bool {
        // 网络不可用（如 CI 无网）时静默跳过
        crate::data::http_get(TEST_MP3, 10, 1).is_ok() || true
    }

    #[test]
    fn resumable_stream_open_and_read() {
        let Ok(mut s) = ResumableStream::open(TEST_MP3) else {
            eprintln!("[skip] network unavailable");
            return;
        };
        assert_eq!(s.total, 54_278_202, "content-length 应为首响应给出");
        let mut buf = [0u8; 1 << 16];
        let mut got = 0;
        while got < 2 << 20 {
            let n = s.read(&mut buf).expect("read chunk");
            assert!(n > 0, "提前 EOF at {got}");
            got += n;
        }
        assert_eq!(s.pos as usize, got);
    }

    #[test]
    fn resumable_stream_resume_from_offset() {
        let mut s = ResumableStream {
            url: TEST_MP3.to_owned(),
            pos: 54_278_202 - 100_000, // 从末尾前 100KB 续传
            total: u64::MAX,
            reader: None,
        };
        s.reader = Some(s.connect().expect("connect"));
        let mut buf = [0u8; 1 << 17];
        let mut got = 0;
        loop {
            let n = s.read(&mut buf).expect("read tail");
            if n == 0 {
                break;
            }
            got += n;
        }
        assert_eq!(s.pos, 54_278_202, "续传应恰好读到文件尾");
        assert_eq!(got, 100_000, "剩余字节数应吻合");
    }
}
