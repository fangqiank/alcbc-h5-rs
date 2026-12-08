//! 音频管线探针：真实拉一首讲道 MP3 → symphonia 解码 → fastframe-audio 出声 3 秒。
//! 判定：frames_played 持续增长且样本非全零 = 设备打开 + 解码 + 回调消费全通。

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use fastframe_audio::{Output, OutputOptions, Render};

fn main() {
    let url = "https://preach.livemessenger.win/media/wp-content/uploads/preach/ALCBC_20261206.MP3";
    eprintln!("[probe] downloading {url}");
    let bytes = {
        use std::io::Read as _;
        let mut last = String::new();
        let mut got = None;
        for px in [None, Some("http://127.0.0.1:7897")] {
            let mut cb = ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(120)));
            if let Some(p) = px {
                let Ok(proxy) = ureq::Proxy::new(p) else { continue };
                cb = cb.proxy(Some(proxy));
            }
            let agent = cb.build().new_agent();
            match agent.get(url).call() {
                Ok(mut res) => {
                    let mut body = res.into_body();
                    let mut v = Vec::new();
                    match body.into_reader().take(80 << 20).read_to_end(&mut v) {
                        Ok(_) => {
                            got = Some(v);
                            break;
                        }
                        Err(e) => last = format!("read: {e}"),
                    }
                }
                Err(e) => last = e.to_string(),
            }
        }
        got.expect(&last)
    };
    eprintln!("[probe] got {} bytes", bytes.len());

    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default())
        .expect("probe")
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .expect("audio track")
        .clone();
    eprintln!(
        "[probe] codec={:?} rate={:?} n_frames={:?}",
        track.codec_params.codec, track.codec_params.sample_rate, track.codec_params.n_frames
    );
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .expect("decoder");

    let ring: Arc<atom_ring::Ring> = Arc::new(Default::default());
    let frames = Arc::new(AtomicU64::new(0));
    let rate = Arc::new(AtomicU32::new(44_100));
    let mut output = Output::open(
        OutputOptions::default(),
        ProbeRender {
            ring: ring.clone(),
            frames: frames.clone(),
            rate: rate.clone(),
            channels: AtomicUsize::new(2),
        },
    )
    .expect("open output");
    eprintln!("[probe] output open, resuming");
    output.resume();

    // 解码前 ~30 个包（几秒钟音频），最近邻重采样到设备速率
    let dst = rate.load(Ordering::Acquire) as f64;
    let src = f64::from(track.codec_params.sample_rate.unwrap_or(44_100));
    let ratio = src / dst;
    let mut src_pos = 0.0f64;
    let mut pending: std::collections::VecDeque<Vec<f32>> = Default::default();
    let mut packets = 0;
    while packets < 200 {
        let Ok(packet) = format.next_packet() else { break };
        if packet.track_id() != track.id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else { continue };
        packets += 1;
        let spec = *decoded.spec();
        let mut sb = symphonia::core::audio::SampleBuffer::<f32>::new(
            decoded.capacity() as u64,
            spec,
        );
        sb.copy_interleaved_ref(decoded);
        let s = sb.samples();
        let ch = spec.channels.count();
        for f in 0..s.len() / ch {
            pending.push_back((0..ch).map(|c| s[f * ch + c]).collect());
        }
        while src_pos < pending.len() as f64 {
            let fr = &pending[src_pos.floor() as usize];
            ring.push(fr.first().copied().unwrap_or(0.0));
            ring.push(fr.get(1).copied().unwrap_or(fr[0]));
            src_pos += ratio;
        }
        let drop_n = (src_pos.floor() as usize).min(pending.len());
        for _ in 0..drop_n {
            pending.pop_front();
        }
        src_pos -= drop_n as f64;
    }
    eprintln!("[probe] decoded {packets} packets, ring len={}", ring.len());

    // 听 3 秒：帧数应增长且样本非全零
    let mut last = 0u64;
    let mut peak = 0f32;
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        last = frames.load(Ordering::Relaxed);
        peak = peak.max(ring.peak_recent());
    }
    let r = rate.load(Ordering::Acquire);
    eprintln!(
        "[probe] frames_played={last} (~{}s @ {r}Hz), peak_sample={peak}",
        last / u64::from(r)
    );
    assert!(last > r as u64 * 2, "device consumed too few frames");
    assert!(peak > 0.001, "samples are all silence");
    eprintln!("[probe] PASS — device open + decode + callback consumption all OK");
}

/// 极简 SPSC 环（探针专用）
mod atom_ring {
    use std::cell::UnsafeCell;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    pub struct Ring {
        buf: UnsafeCell<Vec<f32>>,
        w: AtomicUsize,
        r: AtomicUsize,
        probe: Mutex<VecDeque<f32>>, // 探针侧看最近样本（仅测试用）
    }
    unsafe impl Sync for Ring {}
    impl Default for Ring {
        fn default() -> Self {
            Self {
                buf: UnsafeCell::new(vec![0.0; 1 << 18]),
                w: AtomicUsize::new(0),
                r: AtomicUsize::new(0),
                probe: Mutex::new(VecDeque::with_capacity(64)),
            }
        }
    }
    impl Ring {
        pub fn len(&self) -> usize {
            self.w.load(Ordering::Acquire).wrapping_sub(self.r.load(Ordering::Acquire))
        }
        pub fn push(&self, s: f32) {
            while self.len() >= (1 << 18) - 1 {
                std::hint::spin_loop();
            }
            let w = self.w.load(Ordering::Relaxed);
            unsafe {
                *(*self.buf.get()).as_mut_ptr().add(w & ((1 << 18) - 1)) = s;
            }
            if let Ok(mut q) = self.probe.try_lock() {
                if q.len() > 256 {
                    q.pop_front();
                }
                q.push_back(s);
            }
            self.w.store(w.wrapping_add(1), Ordering::Release);
        }
        pub fn pop(&self) -> Option<f32> {
            let r = self.r.load(Ordering::Relaxed);
            if r == self.w.load(Ordering::Acquire) {
                return None;
            }
            let s = unsafe { *(*self.buf.get()).as_ptr().add(r & ((1 << 18) - 1)) };
            self.r.store(r.wrapping_add(1), Ordering::Release);
            Some(s)
        }
        pub fn peak_recent(&self) -> f32 {
            self.probe
                .lock()
                .map(|q| q.iter().fold(0.0f32, |m, v| m.max(v.abs())))
                .unwrap_or(0.0)
        }
    }
}

struct ProbeRender {
    ring: Arc<atom_ring::Ring>,
    frames: Arc<AtomicU64>,
    rate: Arc<AtomicU32>,
    channels: AtomicUsize,
}
impl Render for ProbeRender {
    fn configure(&mut self, sample_rate: u32, channels: u16) {
        self.rate.store(sample_rate.max(1), Ordering::Release);
        self.channels.store(channels.max(1) as usize, Ordering::Release);
        eprintln!("[probe] configure: {sample_rate}Hz x {channels}ch");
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
                        self.frames.fetch_add(1, Ordering::Relaxed);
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
