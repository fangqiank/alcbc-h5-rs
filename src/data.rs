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

pub(crate) fn write_cache(name: &str, text: &str) {
    if let Some(dir) = cache_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(name), text);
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
            serde_json::from_str::<serde_json::Value>(&t).map(|j| sermons_from_json(&j)).map_err(|e| format!("bad json: {e}"))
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
            if let Ok(m) = serde_json::from_str::<std::collections::HashMap<String, String>>(&text) {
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

/// 统一 HTTP GET：直连失败时回落本地代理（开发机 Clash 惯例端口；未监听则秒失败，
/// 返回直连原错误，发布机上等价于纯直连）。
pub(crate) fn http_get(url: &str, timeout_secs: u64, cap: usize) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let mut last = String::new();
    let proxies: [Option<&str>; 2] = [None, Some("http://127.0.0.1:7897")];
    for px in proxies {
        let mut cb = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(timeout_secs)));
        if let Some(p) = px {
            match ureq::Proxy::new(p) {
                Ok(proxy) => cb = cb.proxy(Some(proxy)),
                Err(_) => continue,
            }
        }
        let agent = cb.build().new_agent();
        match agent.get(url).call() {
            Ok(mut res) => {
                let mut body = res.into_body();
                let mut v = Vec::new();
                match body.into_reader().take(cap as u64).read_to_end(&mut v) {
                    Ok(_) => return Ok(v),
                    Err(e) => last = format!("read: {e}"),
                }
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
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
    let j: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("bad json: {e}"))?;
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
        let hide_endtime = e.get("evo_hide_endtime").and_then(serde_json::Value::as_str)
            == Some("yes");

        for (i, (s, t)) in occurrences.iter().enumerate() {
            // 单场时间覆盖（2026-12 临时）：CCF四层查经 12-24 这场实为圣诞特别团契
            // 17:00-20:00（显示时区 UTC-6 → start=UTC 12-24 23:00, end=UTC 12-25 02:00）。
            // Repeat Customizer 插件不支持改单场时间，标题/海报/颜色走服务端
            // ri_custom（_repeat_data 透出），时间数据源修复后删除本段。
            let ov = id == "2699" && crate::calendar::key_of(*s) == "2026-12-24";
            let (s, t) = if ov {
                let day0 = crate::calendar::days_from_civil(2026, 12, 24) * 86400;
                (day0 + 23 * 3600, day0 + 26 * 3600)
            } else {
                (*s, *t)
            };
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
            // 已取消场次直接不渲染（整系列取消或单场 _repeat_data 取消），
            // 不显示「已取消」标记——列表随之消失
            if cx_all || ri_cancelled {
                continue;
            }
            out.push(Event {
                id: format!("{id}_{i}"),
                start: s,
                end: t,
                title: rc
                    .and_then(|v| v.get("title"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        e.get("name")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default()
                            .trim()
                            .to_owned()
                    }),
                subtitle: subtitle.trim().to_owned(),
                color: rc
                    .and_then(|v| v.get("color"))
                    .and_then(serde_json::Value::as_str)
                    .and_then(|s| fastframe_theme::parse_color(&format!("#{s}")))
                    .unwrap_or(color),
                location: location.clone(),
                organizer: e
                    .get("organizer_name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                organizer_desc: strip_html(
                    e.get("organizer_desc").and_then(serde_json::Value::as_str).unwrap_or_default(),
                ),
                mode: mode.to_owned(),
                cancelled: cx_all || ri_cancelled,
                hide_endtime,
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

/// H5 stripHtml 同款：剥标签（实体罕见，不解码也不影响阅读）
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
    out.trim().to_owned()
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
    format!(
        "BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//ALCBC//H5//CN
BEGIN:VEVENT
UID:alcbc-{}@abundantlifecbc.org
DTSTAMP:{}
DTSTART:{}
DTEND:{}
SUMMARY:{}
LOCATION:{}
END:VEVENT
END:VCALENDAR
",
        ev.id,
        utc(now),
        utc(ev.start),
        utc(ev.end),
        ev.title.replace('\n', " "),
        ev.location.replace('\n', " ")
    )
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
    fn occ_override_only_hits_2699_on_dec24() {
        // unix 1_798_158_600 = 卡尔加里 2026-12-24 18:30（当天场次，命中覆盖）
        let text = r#"{"events":{
            "2699":{"start":1798158600,"end":1798158600,"name":"CCF四层查经","image_url":"old.jpg",
                    "repeats":[[1798158600,1798191600]],
                    "ri_custom":{"0":{"title":"圣诞特别团契","color":"d42537","image_url":"https://x/poster.jpg"}}},
            "42":{"start":1798158600,"end":1798158600,"name":"其他活动","repeats":[[1798158600,1798191600]]}
        }}"#;
        let evs = parse(text).expect("parse");
        assert_eq!(evs.len(), 2);
        let xmas = evs.iter().find(|e| e.id == "2699_0").unwrap();
        let day0 = crate::calendar::days_from_civil(2026, 12, 24) * 86400;
        // 标题/海报来自服务端 ri_custom；时间仍是本地覆盖
        assert_eq!(xmas.title, "圣诞特别团契");
        assert_eq!(xmas.image, "https://x/poster.jpg");
        assert_eq!(xmas.color, Color32::from_rgb(0xD4, 0x25, 0x37));
        assert_eq!(xmas.start, day0 + 23 * 3600); // 卡尔加里 17:00 = UTC 23:00
        assert_eq!(xmas.end, day0 + 26 * 3600); // 20:00 = UTC 次日 02:00
        let other = evs.iter().find(|e| e.id == "42_0").unwrap();
        assert_eq!(other.title, "其他活动"); // 非 2699 不覆盖
    }

    #[test]
    fn cancelled_occurrences_are_not_rendered() {
        // 整系列取消（event_status）与单场取消（ri_status）都不出现在列表里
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
        assert!(evs.iter().all(|e| e.id != "10_0" && e.id != "20_0"), "cancelled must be skipped");
        assert_eq!(evs.iter().filter(|e| e.id == "30_0").count(), 1);
    }
}
