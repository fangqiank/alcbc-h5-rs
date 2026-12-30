//! 数据层：EventOn REST 全量拉取（CF Worker 优先、官网直连回落）+ 宽松解析。
//! 与 H5 parseJSON 同口径：repeats 是权威场次序列，活动级/场次级取消两级。

use std::sync::mpsc::Sender;

use egui::Color32;

const APIS: [&str; 2] = [
    "https://api.livemessenger.win/api/events",
    "https://www.abundantlifecbc.org/wp-json/eventon/events",
];

#[derive(Clone, Debug)]
pub struct Event {
    pub id: String,
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub subtitle: String,
    pub color: Color32,
    pub location: String,
    pub organizer: String,
    pub organizer_desc: String,
    pub mode: String, // "" / 线上 / 线下 / 线下/线上
    pub cancelled: bool,
    pub hide_endtime: bool,
    pub image: String,
    /// 主日敬拜：统一官网渐变主色（90deg #9fccfa→#0976f1），忽略
    /// ri_custom.color 的旧占位灰（2026-12-30）
    pub worship: bool,
    /// 单场「活动细节」（ri_custom.details）：主日敬拜节目单主数据源，
    /// 空 = 回落官网节目单端点（worship map）
    pub rd: String,
}

/// 讲道卡（preach.livemessenger.win clean=1 API 直接给干净字段）
#[derive(Clone, Debug)]
pub struct Sermon {
    pub title: String,
    pub speaker: String,
    pub date: String,
    pub link: String,
    pub excerpt: String,
    pub image: String,
    pub audio: String,
}

#[derive(Debug)]
pub enum FetchMsg {
    Events(Result<Vec<Event>, String>),
    Sermons(Result<Vec<Sermon>, String>),
    Worship(Result<std::collections::HashMap<String, String>, String>),
}

/// 磁盘缓存根目录：%LOCALAPPDATA%/alcbc-h5-rs/cache。
/// SWR 语义：各 spawn_* 先读缓存秒回 UI，再拉新鲜数据覆盖（对齐 H5 Service Worker 体验）。
pub(crate) fn cache_dir() -> Option<std::path::PathBuf> {
    // Windows: %LOCALAPPDATA%；macOS/Linux: ~/.cache
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(base.join("alcbc-h5-rs").join("cache"))
}

pub(crate) fn read_cache(name: &str) -> Option<String> {
    let path = cache_dir()?.join(name);
    std::fs::read_to_string(path).ok().filter(|s| !s.is_empty())
}

/// 原子写：临时文件 + rename，中途崩溃不留半截缓存文件
pub(crate) fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .map_or_else(|| "tmp".to_string(), |n| n.to_string_lossy().into_owned());
    let tmp = path.with_file_name(format!(".{name}.{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// 内嵌资源（include_bytes 编进二进制）落地缓存目录后给 file:// URI——
/// 安装包机器上没有 CARGO_MANIFEST_DIR，编译期路径的 fs::read/file:// 全会失效。
/// 失败返回 None（调用方降级为不显示，仅影响外观）
pub(crate) fn write_cache(name: &str, text: &str) {
    if let Some(dir) = cache_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = atomic_write(&dir.join(name), text.as_bytes());
    }
}

/// 后台线程：先发缓存（秒显），再拉全量覆盖（SWR）。
pub fn spawn_events(sender: Sender<FetchMsg>) {
    std::thread::spawn(move || {
        if let Some(text) = read_cache("events.json") {
            if let Ok(v) = parse(&text) {
                eprintln!("[cache] events 命中 {} 条（后台刷新中）", v.len());
                let _ = sender.send(FetchMsg::Events(Ok(v)));
            }
        }
        let r = fetch_all_text().and_then(|t| {
            write_cache("events.json", &t);
            eprintln!("[events] fetched ok");
            parse(&t)
        });
        if let Err(e) = &r {
            eprintln!("[events] fetch failed: {e}");
        }
        let _ = sender.send(FetchMsg::Events(r));
    });
}

/// 讲道列表：先发缓存（秒显），再拉覆盖（SWR）
pub fn spawn_sermons(sender: Sender<FetchMsg>) {
    std::thread::spawn(move || {
        if let Some(text) = read_cache("sermons.json") {
            if let Ok(j) = serde_json::from_str::<serde_json::Value>(&text) {
                let v = sermons_from_json(&j);
                eprintln!("[cache] sermons 命中 {} 条（后台刷新中）", v.len());
                let _ = sender.send(FetchMsg::Sermons(Ok(v)));
            }
        }
        let r = fetch_sermons_text().and_then(|t| {
            write_cache("sermons.json", &t);
            eprintln!("[sermons] fetched ok");
            serde_json::from_str::<serde_json::Value>(&t)
                .map(|j| sermons_from_json(&j))
                .map_err(|e| format!("bad json: {e}"))
        });
        match &r {
            Ok(v) => eprintln!("[sermons] {} items", v.len()),
            Err(e) => eprintln!("[sermons] fetch failed: {e}"),
        }
        let _ = sender.send(FetchMsg::Sermons(r));
    });
}

fn sermons_from_json(j: &serde_json::Value) -> Vec<Sermon> {
    let arr: Vec<serde_json::Value> = serde_json::from_value(j.clone()).unwrap_or_default();
    arr.iter()
        .map(|p| Sermon {
            title: str_f(p, "title"),
            speaker: str_f(p, "speaker"),
            date: str_f(p, "date"),
            link: str_f(p, "link"),
            excerpt: str_f(p, "excerpt"),
            image: str_f(p, "image"),
            audio: str_f(p, "audio"),
        })
        .filter(|s| !s.title.is_empty())
        .collect()
}

/// 讲道同步版（CLI 直接调用；GUI 走 spawn_sermons）
pub(crate) fn fetch_sermons() -> Result<Vec<Sermon>, String> {
    fetch_sermons_text().and_then(|t| {
        serde_json::from_str::<serde_json::Value>(&t)
            .map(|j| sermons_from_json(&j))
            .map_err(|e| format!("bad json: {e}"))
    })
}

fn fetch_sermons_text() -> Result<String, String> {
    let year = crate::calendar::civil_from_days(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
            / 86_400,
    )
    .0;
    let url = format!(
        "https://preach.livemessenger.win/api/posts?per_page=10&clean=1&category=preaching{year},preaching{}",
        year - 1
    );
    http_get(&url, 20, 10 << 20).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// 主日节目单：官网端点（1h 缓存），map = { 卡尔加里日期: 节目单文本 }；SWR 先缓存后刷新
pub fn spawn_worship(sender: Sender<FetchMsg>) {
    std::thread::spawn(move || {
        if let Some(text) = read_cache("worship.json") {
            if let Ok(m) = serde_json::from_str::<std::collections::HashMap<String, String>>(&text)
            {
                eprintln!("[cache] worship 命中 {} 条（后台刷新中）", m.len());
                let _ = sender.send(FetchMsg::Worship(Ok(m)));
            }
        }
        let r = fetch_worship().inspect(|m| {
            if let Ok(t) = serde_json::to_string(m) {
                write_cache("worship.json", &t);
                eprintln!("[worship] fetched {} 条", m.len());
            }
        });
        let _ = sender.send(FetchMsg::Worship(r));
    });
}

/// 统一 HTTP GET：纯直连（代理回落已删——发布版不依赖开发机环境）。
pub(crate) fn http_get(url: &str, timeout_secs: u64, cap: usize) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(timeout_secs)))
        .build()
        .new_agent();
    match agent.get(url).call() {
        Ok(res) => {
            let body = res.into_body();
            let mut v = Vec::new();
            match body.into_reader().take(cap as u64).read_to_end(&mut v) {
                Ok(_) => Ok(v),
                Err(e) => Err(format!("read: {e}")),
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    let bytes = http_get(url, 20, 10 << 20)?;
    let text = String::from_utf8_lossy(&bytes);
    serde_json::from_str(&text).map_err(|e| format!("bad json: {e}"))
}

fn str_f(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// 节目单 map 同步版（CLI 直接调用；GUI 走 spawn_worship）
pub(crate) fn fetch_worship() -> Result<std::collections::HashMap<String, String>, String> {
    fetch_json("https://www.abundantlifecbc.org/wp-json/eventon/worship").map(|j| {
        let mut map = std::collections::HashMap::new();
        if let Some(m) = j.get("map").and_then(serde_json::Value::as_object) {
            for (k, v) in m {
                if let Some(s) = v.as_str() {
                    map.insert(k.clone(), s.to_owned());
                }
            }
        }
        map
    })
}

/// 全量拉取原始 JSON（逐源回落），成功文本供缓存
pub(crate) fn fetch_all_text() -> Result<String, String> {
    let mut last_err = String::from("no source");
    for url in APIS {
        match http_get(url, 20, 5 << 20) {
            Ok(bytes) => return Ok(String::from_utf8_lossy(&bytes).into_owned()),
            Err(e) => last_err = format!("{url}: {e}"),
        }
    }
    Err(last_err)
}

pub(crate) fn fetch_all() -> Result<Vec<Event>, String> {
    fetch_all_text().and_then(|t| parse(&t))
}

/// H5 parseJSON 的 Rust 版：坏数据逐场跳过，绝不让单条坏记录拖垮整月。
#[must_use]
pub fn parse(text: &str) -> Result<Vec<Event>, String> {
    let j: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("bad json: {e}"))?;
    let evs = j
        .get("events")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "missing events object".to_string())?;
    let mut out = Vec::new();
    for (id, e) in evs {
        let Some(start0) = num_i64(e.get("start")) else {
            continue; // 'No Events' 占位
        };
        let end0 = num_i64(e.get("end")).unwrap_or(start0);

        // 权威场次：repeats 优先，缺省退化成 [start,end]
        let occurrences: Vec<(i64, i64)> =
            match e.get("repeats").and_then(serde_json::Value::as_array) {
                Some(arr) if !arr.is_empty() => arr
                    .iter()
                    .filter_map(|o| {
                        let s = num_i64(o.get(0))?;
                        let t = num_i64(o.get(1))?;
                        (s > 0 && t >= s).then_some((s, t))
                    })
                    .collect(),
                _ => {
                    if start0 > 0 && end0 >= start0 {
                        vec![(start0, end0)]
                    } else {
                        Vec::new()
                    }
                }
            };
        if occurrences.is_empty() {
            continue;
        }

        let subs: Vec<&str> = e
            .get("repeat_subtitles")
            .and_then(serde_json::Value::as_array)
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        let fallback_sub = e
            .get("subtitle")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");

        // 取消两级：event_status（整系列）+ ri_status[场次下标]
        let status = e
            .get("event_status")
            .and_then(serde_json::Value::as_str)
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let cx_all = status == "cancelled" || status == "canceled";
        // hidden（v9 端点新状态）= 该场被其他活动取代：不渲染、不进统计（H5 口径
        // 2026-12-27，与官网进度条同口径）。两级：活动级 hidden 整系列丢弃；
        // 场次级 ri_status[i].status == "hidden" 丢弃该场。cancelled 保留显示。
        let hid_all = status == "hidden";

        let color = e
            .get("color")
            .and_then(serde_json::Value::as_str)
            .and_then(|s| fastframe_theme::parse_color(&format!("#{s}"))) // EventOn 给裸 hex，parse_color 要求带 #
            .unwrap_or_else(|| Color32::from_rgb(0xB5, 0x65, 0x1D)); // H5 safeColor 兜底
        let mode = match e
            .get("_attendance_mode")
            .and_then(serde_json::Value::as_str)
        {
            Some("online") => "线上",
            Some("mixed") => "线下/线上",
            Some("offline") => "线下",
            _ => "",
        };
        let location = ["location_address", "location_name"]
            .iter()
            .find_map(|k| e.get(*k).and_then(serde_json::Value::as_str))
            .unwrap_or_default()
            .to_owned();
        let hide_endtime = e
            .get("evo_hide_endtime")
            .and_then(serde_json::Value::as_str)
            == Some("yes");

        if hid_all {
            continue;
        }
        for (i, &(s, t)) in occurrences.iter().enumerate() {
            // 单场自定义（服务端 _repeat_data 透出）：标题/颜色/海报按场次覆盖
            let rc = e.get("ri_custom").and_then(|m| m.get(&i.to_string()));
            let subtitle = subs
                .get(i)
                .copied()
                .filter(|v| !v.is_empty())
                .unwrap_or(fallback_sub);
            let ri_cancelled = e
                .get("ri_status")
                .and_then(serde_json::Value::as_object)
                .and_then(|m| {
                    m.get(&i.to_string())
                        .and_then(|v| v.get("status"))
                        .and_then(serde_json::Value::as_str)
                })
                == Some("cancelled");
            let ri_hidden = e
                .get("ri_status")
                .and_then(serde_json::Value::as_object)
                .and_then(|m| {
                    m.get(&i.to_string())
                        .and_then(|v| v.get("status"))
                        .and_then(serde_json::Value::as_str)
                })
                == Some("hidden");
            if ri_hidden {
                continue; // hidden 场：不渲染、不进统计（H5 口径）
            }
            let title = rc
                .and_then(|v| v.get("title"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    e.get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .trim()
                        .to_owned()
                });
            // 主日敬拜统一官网渐变主色（H5 同口径 2026-12-30）：忽略 ri_custom
            // 的旧占位灰 858e96；渲染层用渐变 #9fccfa→#0976f1
            let worship = title.contains("主日敬拜");
            // 取消场保留渲染（H5 口径）：徽章+划线+降透明由 UI 层按 cancelled 标记处理，
            // 统计上计入「已结束」（mprog/monthCounts 同口径）
            out.push(Event {
                id: format!("{id}_{i}"),
                start: s,
                end: t,
                title,
                subtitle: subtitle.trim().to_owned(),
                color: if worship {
                    Color32::from_rgb(0x9F, 0xCC, 0xFA)
                } else {
                    rc.and_then(|v| v.get("color"))
                        .and_then(serde_json::Value::as_str)
                        .and_then(|s| fastframe_theme::parse_color(&format!("#{s}")))
                        .unwrap_or(color)
                },
                location: location.clone(),
                organizer: e
                    .get("organizer_name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                organizer_desc: strip_html(
                    e.get("organizer_desc")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default(),
                ),
                mode: mode.to_owned(),
                cancelled: cx_all || ri_cancelled,
                hide_endtime,
                worship,
                image: rc
                    .and_then(|v| v.get("image_url"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        e.get("image_url")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default()
                            .to_owned()
                    }),
                rd: rc
                    .and_then(|v| v.get("details"))
                    .and_then(serde_json::Value::as_str)
                    .map(|s| strip_html(s))
                    .unwrap_or_default(),
            });
        }
    }
    out.sort_by_key(|e| e.start);
    Ok(out)
}

fn num_i64(v: Option<&serde_json::Value>) -> Option<i64> {
    match v? {
        serde_json::Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// H5 stripHtml 同款：剥标签 + HTML 实体解码（WordPress 输出常见 &amp;/&nbsp;/数字实体）
fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(out.trim())
}

/// 最小 HTML 实体解码：常用命名实体 + 数字/十六进制实体。放最后跑，
/// 避免解码出 <tag> 被二次当标签
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    const NAMED: [(&str, char); 12] = [
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&nbsp;", '\u{00A0}'),
        ("&copy;", '\u{00A9}'),
        ("&reg;", '\u{00AE}'),
        ("&hellip;", '\u{2026}'),
        ("&mdash;", '\u{2014}'),
        ("&ndash;", '\u{2013}'),
        ("&middot;", '\u{00B7}'),
    ];
    let mut out = String::with_capacity(s.len());
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '&' {
            let rest: String = cs[i..].iter().collect();
            if let Some((ent, ch)) = NAMED.iter().find(|(e, _)| rest.starts_with(e)) {
                out.push(*ch);
                i += ent.chars().count();
                continue;
            }
            if cs.get(i + 1) == Some(&'#') {
                // &#123; 十进制 / &#x1F; 十六进制，8 字符内必须闭合，防悬空 & 撑爆
                let end = (i + 2..(i + 10).min(cs.len())).find(|&j| cs[j] == ';');
                if let Some(j) = end {
                    let body: String = cs[i + 2..j].iter().collect();
                    let parsed = if let Some(hex) =
                        body.strip_prefix('x').or_else(|| body.strip_prefix('X'))
                    {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        body.parse::<u32>().ok()
                    };
                    if let Some(ch) = parsed.and_then(char::from_u32) {
                        out.push(ch);
                        i = j + 1;
                        continue;
                    }
                }
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

/// RFC3986 query 段编码：unreserved 之外全百分号化（地图 q 参数等）
pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 卡尔加里墙上时间（固定 UTC-6，与 H5 同口径）→ RFC5545 漂浮时间（无 Z 后缀）：
/// 非 MST 时区的设备导入日历不会被换算成当地时间
fn ics_wall(ts: i64) -> String {
    let days = (ts - 6 * 3600).div_euclid(86_400);
    let secs = (ts - 6 * 3600).rem_euclid(86_400);
    let (y, m, d) = crate::calendar::civil_from_days(days);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}",
        y,
        m,
        d,
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// RFC5545 文本值转义：反斜杠 / 分号 / 逗号 / 换行
fn ics_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// RFC5545 长行折叠：超 75 字节按 CRLF+空格 续行（UTF-8 在字符边界切，不劈字）
fn ics_fold(line: &str) -> String {
    let mut out = String::new();
    let mut oct = 0usize;
    for ch in line.chars() {
        if oct > 0 && oct + ch.len_utf8() > 75 {
            out.push_str("\r\n ");
            oct = 1;
        }
        out.push(ch);
        oct += ch.len_utf8();
    }
    out
}

/// 添加到日历：事件 → RFC5545 ICS 文本（服务层函数，GUI「添加到日历」与 CLI export-ics 共用）
#[must_use]
pub fn build_ics(ev: &Event) -> String {
    let utc = |ts: i64| -> String {
        let days = ts.div_euclid(86_400);
        let secs = ts.rem_euclid(86_400);
        let (y, m, d) = crate::calendar::civil_from_days(days);
        format!(
            "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
            y,
            m,
            d,
            secs / 3600,
            secs % 3600 / 60,
            secs % 60
        )
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let mut out = String::new();
    for (k, v) in [
        ("BEGIN", "VCALENDAR"),
        ("VERSION", "2.0"),
        ("PRODID", "-//ALCBC//H5//CN"),
        ("BEGIN", "VEVENT"),
        ("UID", &format!("alcbc-{}@abundantlifecbc.org", ev.id)),
        ("DTSTAMP", &utc(now)), // DTSTAMP 必须 UTC；起止时间用漂浮墙上时间
        ("DTSTART", &ics_wall(ev.start)),
        ("DTEND", &ics_wall(ev.end)),
        ("SUMMARY", &ics_escape(&ev.title)),
        ("LOCATION", &ics_escape(&ev.location)),
        ("END", "VEVENT"),
        ("END", "VCALENDAR"),
    ] {
        out.push_str(&ics_fold(&format!("{k}:{v}")));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_api_dump() {
        let path = "E:/site/tmp-transcribe/ev.json";
        let Ok(text) = std::fs::read_to_string(path) else {
            return; // 无本地 dump 时跳过
        };
        let events = parse(&text).expect("parse");
        assert!(!events.is_empty(), "parse yielded none!");
        let dec = events
            .iter()
            .filter(|e| calendar_key(e).starts_with("2026-12"))
            .count();
        assert!(dec >= 15, "december events = {dec}");
    }

    fn calendar_key(e: &Event) -> String {
        crate::calendar::key_of(e.start)
    }

    #[test]
    fn cancelled_occurrences_keep_rendering_with_flag() {
        // H5 口径：取消场保留渲染（UI 显示徽章/划线/降透明），cancelled 标记透传给统计与 UI
        let text = r#"{"events":{
            "10":{"start":1798158600,"end":1798158600,"name":"整系列取消","event_status":"cancelled",
                  "repeats":[[1798158600,1798191600]]},
            "20":{"start":1798158600,"end":1798158600,"name":"单场取消",
                  "repeats":[[1798158600,1798191600]],
                  "ri_status":{"0":{"status":"cancelled"}}},
            "30":{"start":1798158600,"end":1798158600,"name":"正常活动",
                  "repeats":[[1798158600,1798191600]]}
        }}"#;
        let evs = parse(text).expect("parse");
        let cx10 = evs
            .iter()
            .find(|e| e.id == "10_0")
            .expect("series-cancelled kept");
        let cx20 = evs
            .iter()
            .find(|e| e.id == "20_0")
            .expect("ri-cancelled kept");
        let ok30 = evs.iter().find(|e| e.id == "30_0").expect("normal kept");
        assert!(cx10.cancelled && cx20.cancelled, "cancelled flag set");
        assert!(!ok30.cancelled, "normal event unflagged");
    }

    #[test]
    fn hidden_occurrences_dropped_not_stats() {
        // H5 口径（2026-12-27）：hidden = 该场被其他活动取代，不渲染、不进统计；
        // 两级：event_status=hidden 整系列丢弃，ri_status[i].status=hidden 丢该场
        let text = r#"{"events":{
            "10":{"start":1798158600,"end":1798158600,"name":"整系列隐藏","event_status":"hidden",
                  "repeats":[[1798158600,1798191600]]},
            "20":{"start":1798158600,"end":1798158600,"name":"单场隐藏",
                  "repeats":[[1798158600,1798191600],[1798763400,1798796400]],
                  "ri_status":{"0":{"status":"hidden"}}},
            "30":{"start":1798158600,"end":1798158600,"name":"正常活动",
                  "repeats":[[1798158600,1798191600]]}
        }}"#;
        let evs = parse(text).expect("parse");
        assert!(
            !evs.iter().any(|e| e.id == "10_0"),
            "series-hidden dropped"
        );
        assert!(
            !evs.iter().any(|e| e.id == "20_0"),
            "ri-hidden occurrence dropped"
        );
        assert!(
            evs.iter().any(|e| e.id == "20_1"),
            "non-hidden occurrence of same series kept"
        );
        assert!(evs.iter().any(|e| e.id == "30_0"), "normal kept");
    }

    #[test]
    fn ics_escape_and_fold() {
        assert_eq!(ics_escape("A,B;C\\D\nE"), "A\\,B\\;C\\\\D\\nE");
        // 75 字节上限：折叠续行以 CRLF+空格 开头，且不劈多字节字符
        let long = format!("标{}", "字".repeat(60)); // 3 + 180 字节，全多字节
        let folded = ics_fold(&format!("SUMMARY:{long}"));
        assert!(folded.lines().all(|l| l.len() <= 75 || l.ends_with('\r')));
        for l in folded.split("\r\n") {
            assert!(l.len() <= 76, "folded line over limit: {} bytes", l.len());
            assert!(
                std::str::from_utf8(l.as_bytes()).is_ok(),
                "fold split a char"
            );
        }
    }

    #[test]
    fn sanitize_entities_and_url() {
        // 命名实体 + 数字/十六进制实体 + 悬空 & 原样保留
        assert_eq!(
            decode_entities("A &amp; B&nbsp;&lt;x&gt;&#39;&#x2713;&oops"),
            "A & B\u{00A0}<x>'✓&oops"
        );
        // 剥标签后解码：&#60; 不会被二次当标签
        assert_eq!(strip_html("<p>a&lt;b&gt;</p>"), "a<b>");
        // URL 编码：空格/#/中文
        assert_eq!(
            url_encode("#212, 240 Midpark Way SE"),
            "%23212%2C%20240%20Midpark%20Way%20SE"
        );
        assert_eq!(url_encode("神"), "%E7%A5%9E");
    }

    #[test]
    fn ics_floating_calgary_time() {
        // ts=0 → UTC 1970-01-01T00:00Z → 卡尔加里墙上 1969-12-31T18:00（固定 UTC-6），无 Z
        assert_eq!(ics_wall(0), "19691231T180000");
        let ev = Event {
            id: "x".into(),
            start: 0,
            end: 3600,
            title: "A,B;C\\D\nE".into(),
            subtitle: String::new(),
            color: egui::Color32::BLACK,
            location: String::new(),
            organizer: String::new(),
            organizer_desc: String::new(),
            mode: String::new(),
            cancelled: false,
            hide_endtime: false,
            worship: false,
            image: String::new(),
            rd: String::new(),
        };
        let ics = build_ics(&ev);
        assert!(
            ics.contains("DTSTART:19691231T180000\r\n"),
            "floating DTSTART"
        );
        assert!(
            ics.contains("SUMMARY:A\\,B\\;C\\\\D\\nE"),
            "escaped SUMMARY"
        );
        assert!(ics.ends_with("END:VCALENDAR\r\n"), "CRLF line endings");
        assert!(!ics.contains("DTSTART:1970"), "no UTC-converted start");
    }
}
