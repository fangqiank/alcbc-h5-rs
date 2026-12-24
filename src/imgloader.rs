//! 图片磁盘缓存 http loader（对齐 H5 Service Worker 的图片缓存体验）。
//! 接管默认 EhttpLoader：内存缓存（本次会话）+ 磁盘缓存（跨启动，
//! %LOCALAPPDATA%/alcbc-h5-rs/cache/img/<uri 哈希>），下载走 data::http_get（含代理回落）。
//! 字节仍交给 egui 自带的 ImageCrateLoader/WebPLoader 解码（注册顺序见 main.rs）。

use core::task::Poll;
use egui::load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError};
use egui::mutex::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
struct File {
    bytes: Arc<[u8]>,
    mime: Option<String>,
}

type Entry = Poll<Result<File, String>>;

#[derive(Default)]
pub struct DiskHttpLoader {
    /// 会话内存缓存（uri → 字节/错误）
    cache: Arc<Mutex<HashMap<String, Entry>>>,
}

const PROTOCOLS: &[&str] = &["http://", "https://"];

/// uri → 磁盘缓存文件名（DefaultHasher 零 key SipHash，跨启动稳定）
fn hash_uri(uri: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    uri.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn img_dir() -> Option<std::path::PathBuf> {
    let dir = crate::data::cache_dir().map(|d| d.join("img"))?;
    sweep_orphans(&dir);
    Some(dir)
}

/// 首次访问清一次孤儿缓存（>180 天未修改；换 Rust 版 DefaultHasher 失效的旧图）
fn sweep_orphans(dir: &std::path::Path) {
    use std::sync::OnceLock;
    static DONE: OnceLock<()> = OnceLock::new();
    if DONE.set(()).is_err() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(180 * 86_400);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .map(|t| t < cutoff)
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn read_disk(uri: &str) -> Option<Vec<u8>> {
    std::fs::read(img_dir()?.join(hash_uri(uri)))
        .ok()
        .filter(|b| !b.is_empty())
}

fn write_disk(uri: &str, bytes: &[u8]) {
    if let Some(dir) = img_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = crate::data::atomic_write(&dir.join(hash_uri(uri)), bytes);
    }
}

impl BytesLoader for DiskHttpLoader {
    fn id(&self) -> &str {
        egui::generate_loader_id!(DiskHttpLoader)
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !PROTOCOLS.iter().any(|p| uri.starts_with(p)) {
            return Err(LoadError::NotSupported); // file:// 等留给自带 FileLoader
        }

        let mut cache = self.cache.lock();
        if let Some(entry) = cache.get(uri).cloned() {
            return match entry {
                Poll::Ready(Ok(f)) => Ok(BytesPoll::Ready {
                    size: None,
                    bytes: Bytes::Shared(f.bytes),
                    mime: f.mime,
                }),
                Poll::Ready(Err(err)) => Err(LoadError::Loading(err)),
                Poll::Pending => Ok(BytesPoll::Pending { size: None }),
            };
        }

        // 磁盘命中：秒出，且写进内存缓存
        if let Some(bytes) = read_disk(uri) {
            eprintln!("[imgcache] 磁盘命中 {uri}");
            let f = File {
                bytes: bytes.into(),
                mime: None,
            };
            cache.insert(uri.to_owned(), Poll::Ready(Ok(f.clone())));
            return Ok(BytesPoll::Ready {
                size: None,
                bytes: Bytes::Shared(f.bytes),
                mime: f.mime,
            });
        }

        eprintln!("[imgcache] 下载 {uri}");
        cache.insert(uri.to_owned(), Poll::Pending);
        drop(cache);

        let ctx = ctx.clone();
        let cache = Arc::clone(&self.cache);
        let uri = uri.to_owned();
        std::thread::spawn(move || {
            let result = crate::data::http_get(&uri, 30, 20 << 20).map(|v| {
                write_disk(&uri, &v);
                File {
                    bytes: v.into(),
                    mime: None,
                }
            });
            let repaint = {
                let mut cache = cache.lock();
                if let std::collections::hash_map::Entry::Occupied(mut e) = cache.entry(uri.clone())
                {
                    *e.get_mut() = Poll::Ready(match result {
                        Ok(f) => Ok(f),
                        Err(e) => Err(e),
                    });
                    true
                } else {
                    false // 期间被 forget_image 清掉
                }
            };
            if repaint {
                ctx.request_repaint();
            }
        });

        Ok(BytesPoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().remove(uri);
    }

    fn forget_all(&self) {
        self.cache.lock().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .values()
            .map(|e| match e {
                Poll::Ready(Ok(f)) => f.bytes.len() + f.mime.as_ref().map_or(0, |m| m.len()),
                Poll::Ready(Err(err)) => err.len(),
                _ => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        self.cache.lock().values().any(Poll::is_pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_stable_across_instances() {
        assert_eq!(hash_uri("https://a/b.png"), hash_uri("https://a/b.png"));
        assert_ne!(hash_uri("https://a/b.png"), hash_uri("https://a/c.png"));
    }

    #[test]
    fn disk_roundtrip() {
        let uri = "https://cache-test.invalid/x.png";
        write_disk(uri, b"hello");
        assert_eq!(read_disk(uri).as_deref(), Some(b"hello".as_slice()));
    }

    #[test]
    fn non_http_rejected() {
        let l = DiskHttpLoader::default();
        let ctx = egui::Context::default();
        assert!(matches!(
            BytesLoader::load(&l, &ctx, "file:///c:/x.png"),
            Err(LoadError::NotSupported)
        ));
    }
}
