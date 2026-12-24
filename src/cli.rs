//! CLI 薄壳：data/calendar/audio 服务层的无界面入口（方法论见记忆 cli-first-ai-integration）。
//! 无参数或 `--*` 旗标 = GUI；子命令 = CLI 模式：stdout 严格 JSON / 人类可读行，
//! 日志走 stderr；退出码 0 成功 · 2 参数错 · 3 歧义需人工 · 4 资源不存在/网络不可达 · 5 I/O。
//!
//! agent.md 由 [`agent_md`] 从 [`COMMANDS`] 定义表自动生成，勿手改；
//! `agent-md` 子命令可重生成，`cargo test` 校验文档与代码同步。

use crate::calendar;
use crate::data;
use crate::{ThemeMode, View};
use std::io::Write as _;

pub const EXIT_OK: i32 = 0;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_MISSING: i32 = 4; // 资源不存在 / 网络不可达
pub const EXIT_IO: i32 = 5;

/// GUI 启动旗标（注入初始状态；无则全默认）
#[derive(Default)]
pub struct GuiOpts {
    pub view: Option<View>,
    pub theme: Option<ThemeMode>,
    pub date: Option<String>,
    pub open_event: Option<String>,
    pub play: Option<String>,
}

/// CLI / GUI 分流结果
pub enum Launch {
    Gui(GuiOpts),
    Cli(i32),
}

// ---------- 命令定义表（agent.md 的唯一事实来源） ----------

pub struct CmdSpec {
    pub name: &'static str,
    pub summary: &'static str,
    pub args: &'static [(&'static str, &'static str)],
    pub example: &'static str,
}

pub const COMMANDS: &[CmdSpec] = &[
    CmdSpec {
        name: "query-events",
        summary: "查询活动列表（只读，支持按月/按日过滤）",
        args: &[
            ("--month <YYYY-MM>", "按月过滤（卡尔加里日期）"),
            ("--date <YYYY-MM-DD>", "按日过滤"),
            ("--json", "输出 JSON 数组（缺省人类可读行）"),
        ],
        example: "alcbc-h5-rs query-events --month 2026-12 --json",
    },
    CmdSpec {
        name: "query-sermons",
        summary: "查询讲道列表（当年+去年，clean=1 字段）",
        args: &[("--json", "输出 JSON 数组")],
        example: "alcbc-h5-rs query-sermons --json",
    },
    CmdSpec {
        name: "query-worship",
        summary: "查询主日节目单（日期 → 节目单文本）",
        args: &[("--json", "输出按日期排序的 JSON 数组")],
        example: "alcbc-h5-rs query-worship --json",
    },
    CmdSpec {
        name: "export-ics",
        summary: "把活动导出为日历 .ics 文件（写操作：--dry-run 预览 / --yes 落盘 + 操作日志）",
        args: &[
            (
                "<event-id>",
                "活动 ID（query-events JSON 里的 id 字段，如 812345_0）",
            ),
            ("--out <PATH>", "输出路径（缺省 %TEMP%/alcbc-event.ics）"),
            ("--dry-run", "只打印预览（将写哪里/多大），不落盘"),
            ("--yes", "确认执行写操作"),
            ("--json", "输出 JSON"),
        ],
        example: "alcbc-h5-rs export-ics 812345_0 --dry-run --json",
    },
    CmdSpec {
        name: "agent-md",
        summary: "重新生成本文档（agent.md）——代码改动后运行",
        args: &[("--out <PATH>", "输出路径（缺省 ./agent.md）")],
        example: "alcbc-h5-rs agent-md",
    },
];

/// 从 COMMANDS 表生成 agent.md 全文（自动生成，测试校验不漂移）
#[must_use]
pub fn agent_md() -> String {
    let mut s = String::from(
        "# agent.md — alcbc-h5-rs AI 操作手册\n\n\
         > 本文件由 `agent-md` 子命令从 `src/cli.rs` 的 COMMANDS 定义表**自动生成**，勿手改；\n\
         > `cargo test` 的 agent_doc_sync 测试校验本文档与代码同步。\n\n\
         丰盛教会动态桌面应用（Rust/egui 原生，无 WebView）。数据源：EventOn 活动 API、\n\
         讲道 API、官网节目单端点。时间均为卡尔加里（固定 UTC-6，不切冬令时）。\n\n\
         ## 启动方式\n\n\
         - 无参数：启动图形界面（420×900 竖窗）\n\
         - `--*` 旗标：启动图形界面并注入初始状态：\n",
    );
    s.push_str("  - `--view cal|list|preach|about` 初始视图\n");
    s.push_str("  - `--theme auto|light|dark` 初始主题\n");
    s.push_str("  - `--date <YYYY-MM-DD>` 初始选中日期\n");
    s.push_str("  - `--open-event <id>` 启动后直接打开活动详情\n");
    s.push_str("  - `--play <序号|标题>` 启动后播放讲道（序号为 query-sermons 顺序，1 起）\n\n");
    s.push_str("## 全局约定\n\n");
    s.push_str("- 数据类命令（`query-*` / `export-ics`）支持 `--json`：stdout 严格 JSON；进度/警告日志走 stderr\n");
    s.push_str("- 退出码：`0` 成功 · `2` 参数错误 · `4` 资源不存在/网络不可达 · `5` I/O 错误\n");
    s.push_str("- 写操作护栏：先 `--dry-run` 看预览，实际执行必须显式 `--yes`；每次落盘追加一行 JSON 操作日志（`%TEMP%/alcbc-cli.log`）\n");
    s.push_str(
        "- 网络失败以退出码 4 结束：`--json` 时 stdout 为 `{\"error\": \"...\"}`，缺省为 stderr 人类可读行\n\n",
    );
    s.push_str("## 命令\n");
    for c in COMMANDS {
        s.push_str(&format!("\n### {} — {}\n\n", c.name, c.summary));
        s.push_str("| 参数 | 说明 |\n|---|---|\n");
        for (flag, desc) in c.args {
            s.push_str(&format!("| `{flag}` | {desc} |\n"));
        }
        s.push_str(&format!("\n示例：`{}`\n", c.example));
    }
    s
}

// ---------- 分流 ----------

#[must_use]
pub fn dispatch(args: Vec<String>) -> Launch {
    let Some(first) = args.first().map(String::as_str) else {
        return Launch::Gui(GuiOpts::default());
    };
    if matches!(first, "help" | "--help" | "-h") {
        println!("{}", help_text(args.get(1).map(String::as_str)));
        return Launch::Cli(EXIT_OK);
    }
    if matches!(first, "--version" | "-V") {
        println!("alcbc-h5-rs {}", env!("CARGO_PKG_VERSION"));
        return Launch::Cli(EXIT_OK);
    }
    if let Some(spec) = COMMANDS.iter().find(|c| c.name == first) {
        return Launch::Cli(run(spec.name, &args[1..]));
    }
    match parse_gui(&args) {
        Ok(opts) => Launch::Gui(opts),
        Err(e) => {
            eprintln!("参数错误: {e}\n（无参数=启动界面；`help` 查看全部用法）");
            Launch::Cli(EXIT_USAGE)
        }
    }
}

fn run(name: &str, args: &[String]) -> i32 {
    match name {
        "query-events" => cmd_query_events(args),
        "query-sermons" => cmd_query_sermons(args),
        "query-worship" => cmd_query_worship(args),
        "export-ics" => cmd_export_ics(args),
        "agent-md" => cmd_agent_md(args),
        _ => usage_exit(&format!("未知命令 {name}")),
    }
}

// ---------- 参数解析小工具 ----------

/// 拆 `--flag value` / `--flag=value` / 裸旗标 / 位置参数。
/// 只有 `val_flags` 里声明的旗标才吃下一个 token 作值——裸旗标后的位置参数不被误吞。
fn split_flags(args: &[String], val_flags: &[&str]) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a.starts_with("--") {
            if let Some(eq) = a.find('=') {
                out.push((a[..eq].to_owned(), Some(a[eq + 1..].to_owned())));
                i += 1;
                continue;
            }
            let takes_value = val_flags.contains(&a.as_str());
            match args.get(i + 1).filter(|_| takes_value) {
                Some(v) => {
                    out.push((a.clone(), Some(v.clone())));
                    i += 2;
                }
                None => {
                    out.push((a.clone(), None));
                    i += 1;
                }
            }
        } else {
            out.push((a.clone(), None)); // 位置参数
            i += 1;
        }
    }
    out
}

fn usage_exit(msg: &str) -> i32 {
    eprintln!("用法错误: {msg}");
    EXIT_USAGE
}

fn offline_exit(e: &str, json: bool) -> i32 {
    if json {
        println!("{}", serde_json::json!({ "error": e }));
    } else {
        eprintln!("网络错误: {e}");
    }
    EXIT_MISSING
}

fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn event_json(e: &data::Event) -> serde_json::Value {
    serde_json::json!({
        "id": e.id,
        "date": calendar::key_of(e.start),
        "start": calendar::time_of(e.start),
        "end": calendar::time_of(e.end),
        "title": e.title,
        "subtitle": e.subtitle,
        "location": e.location,
        "organizer": e.organizer,
        "mode": e.mode,
        "cancelled": e.cancelled,
        "color": format!("#{:02x}{:02x}{:02x}", e.color.r(), e.color.g(), e.color.b()),
        "image": e.image,
    })
}

// ---------- 子命令 ----------

fn cmd_query_events(args: &[String]) -> i32 {
    let mut json = false;
    let mut month = String::new();
    let mut date = String::new();
    for (k, v) in split_flags(args, &["--month", "--date"]) {
        match (k.as_str(), v) {
            ("--json", _) => json = true,
            ("--month", Some(v)) => month = v,
            ("--date", Some(v)) => date = v,
            (k, _) => return usage_exit(&format!("query-events 未知参数 {k}")),
        }
    }
    if !month.is_empty() && (month.len() != 7 || month.as_bytes()[4] != b'-') {
        return usage_exit("--month 需要 YYYY-MM 格式");
    }
    if !date.is_empty()
        && (date.len() != 10 || date.as_bytes()[4] != b'-' || date.as_bytes()[7] != b'-')
    {
        return usage_exit("--date 需要 YYYY-MM-DD 格式");
    }
    let evs = match data::fetch_all() {
        Ok(v) => v,
        Err(e) => return offline_exit(&e, json),
    };
    let items: Vec<serde_json::Value> = evs
        .iter()
        .filter(|e| {
            let key = calendar::key_of(e.start);
            (month.is_empty() || key.starts_with(&month)) && (date.is_empty() || key == date)
        })
        .map(event_json)
        .collect();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
        );
    } else {
        for it in &items {
            println!(
                "{} {}-{}  {}｜{}{}",
                it["date"].as_str().unwrap_or("?"),
                it["start"].as_str().unwrap_or("?"),
                it["end"].as_str().unwrap_or("?"),
                it["title"].as_str().unwrap_or("?"),
                it["location"].as_str().unwrap_or(""),
                if it["cancelled"].as_bool() == Some(true) {
                    "  ✕已取消"
                } else {
                    ""
                }
            );
        }
        eprintln!("共 {} 条", items.len());
    }
    EXIT_OK
}

fn cmd_query_sermons(args: &[String]) -> i32 {
    let mut json = false;
    for (k, v) in split_flags(args, &[]) {
        match (k.as_str(), v) {
            ("--json", _) => json = true,
            (k, _) => return usage_exit(&format!("query-sermons 未知参数 {k}")),
        }
    }
    let list = match data::fetch_sermons() {
        Ok(v) => v,
        Err(e) => return offline_exit(&e, json),
    };
    let items: Vec<serde_json::Value> = list
        .iter()
        .map(|s| {
            serde_json::json!({
                "title": s.title, "speaker": s.speaker, "date": s.date,
                "link": s.link, "audio": s.audio, "excerpt": s.excerpt, "image": s.image,
            })
        })
        .collect();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
        );
    } else {
        for (i, it) in items.iter().enumerate() {
            println!(
                "{}. {}（{} · {}）",
                i + 1,
                it["title"].as_str().unwrap_or("?"),
                it["speaker"].as_str().unwrap_or("?"),
                it["date"].as_str().unwrap_or("?")
            );
        }
        eprintln!("共 {} 条", items.len());
    }
    EXIT_OK
}

fn cmd_query_worship(args: &[String]) -> i32 {
    let mut json = false;
    for (k, v) in split_flags(args, &[]) {
        match (k.as_str(), v) {
            ("--json", _) => json = true,
            (k, _) => return usage_exit(&format!("query-worship 未知参数 {k}")),
        }
    }
    let map = match data::fetch_worship() {
        Ok(v) => v,
        Err(e) => return offline_exit(&e, json),
    };
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    if json {
        let items: Vec<serde_json::Value> = keys
            .iter()
            .map(|k| serde_json::json!({ "date": k, "text": map[*k] }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
        );
    } else {
        for k in keys {
            println!("=== {k} ===\n{}\n", map[k]);
        }
    }
    EXIT_OK
}

fn cmd_export_ics(args: &[String]) -> i32 {
    let mut json = false;
    let mut out = std::env::temp_dir().join("alcbc-event.ics");
    let mut dry_run = false;
    let mut yes = false;
    let mut id = String::new();
    for (k, v) in split_flags(args, &["--out"]) {
        match (k.as_str(), v) {
            ("--json", _) => json = true,
            ("--dry-run", _) => dry_run = true,
            ("--yes", _) => yes = true,
            ("--out", Some(v)) => out = std::path::PathBuf::from(v),
            (k, None) if !k.starts_with("--") => id = k.to_owned(),
            (k, _) => return usage_exit(&format!("export-ics 未知参数 {k}")),
        }
    }
    if id.is_empty() {
        return usage_exit("缺少 <event-id>（先 query-events --json 拿 id）");
    }
    let evs = match data::fetch_all() {
        Ok(v) => v,
        Err(e) => return offline_exit(&e, json),
    };
    let Some(ev) = evs.iter().find(|e| e.id == id) else {
        println!(
            "{}",
            serde_json::json!({ "error": format!("event {id} not found") })
        );
        return EXIT_MISSING;
    };
    let content = data::build_ics(ev);
    if dry_run {
        let preview = serde_json::json!({
            "dry_run": true,
            "out": out.display().to_string(),
            "bytes": content.len(),
            "event": event_json(ev),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&preview).unwrap_or_else(|_| "{}".into())
        );
        return EXIT_OK;
    }
    if !yes {
        return usage_exit("写操作需要 --yes 确认（先 --dry-run 看预览）");
    }
    if let Err(e) = std::fs::write(&out, &content) {
        println!("{}", serde_json::json!({ "error": format!("write: {e}") }));
        return EXIT_IO;
    }
    // 操作日志：一行 JSON，失败不阻断主流程
    let log = std::env::temp_dir().join("alcbc-cli.log");
    let line = format!(
        "{}\n",
        serde_json::json!({
            "ts": now_ts(),
            "op": "export-ics",
            "id": id,
            "out": out.display().to_string(),
            "bytes": content.len(),
        })
    );
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
    {
        Ok(mut f) => {
            if let Err(e) = f.write_all(line.as_bytes()) {
                eprintln!("[warn] 操作日志写入失败: {e}");
            }
        }
        Err(e) => eprintln!("[warn] 操作日志打开失败: {e}"),
    }
    if json {
        println!(
            "{}",
            serde_json::json!({ "written": out.display().to_string(), "bytes": content.len() })
        );
    } else {
        println!("已写入 {}（{} 字节）", out.display(), content.len());
    }
    EXIT_OK
}

fn cmd_agent_md(args: &[String]) -> i32 {
    let mut out = std::path::PathBuf::from("agent.md");
    for (k, v) in split_flags(args, &["--out"]) {
        match (k.as_str(), v) {
            ("--out", Some(v)) => out = std::path::PathBuf::from(v),
            (k, _) => return usage_exit(&format!("agent-md 未知参数 {k}")),
        }
    }
    match std::fs::write(&out, agent_md()) {
        Ok(()) => {
            println!("已写入 {}", out.display());
            EXIT_OK
        }
        Err(e) => {
            println!("{}", serde_json::json!({ "error": format!("write: {e}") }));
            EXIT_IO
        }
    }
}

// ---------- help ----------

fn help_text(focus: Option<&str>) -> String {
    if let Some(name) = focus {
        if let Some(c) = COMMANDS.iter().find(|c| c.name == name) {
            let mut s = format!("{} — {}\n\n用法：{}", c.name, c.summary, c.example);
            s.push_str("\n\n参数：\n");
            for (flag, desc) in c.args {
                s.push_str(&format!("  {flag:<28} {desc}\n"));
            }
            return s;
        }
        return format!("未知命令 {name}");
    }
    let mut s = format!(
        "alcbc-h5-rs {} — 丰盛教会动态桌面版\n\n\
         无参数 = 启动图形界面；GUI 旗标：--view / --theme / --date / --open-event / --play\n\
         （`help <命令>` 看单个命令详情）\n\n子命令：\n",
        env!("CARGO_PKG_VERSION")
    );
    for c in COMMANDS {
        s.push_str(&format!("  {:<14} {}\n", c.name, c.summary));
    }
    s
}

// ---------- GUI 旗标 ----------

fn parse_gui(args: &[String]) -> Result<GuiOpts, String> {
    let mut o = GuiOpts::default();
    for (k, v) in split_flags(
        args,
        &["--view", "--theme", "--date", "--open-event", "--play"],
    ) {
        let v = v.ok_or_else(|| format!("{k} 需要一个值"))?;
        match k.as_str() {
            "--view" => {
                o.view = Some(match v.as_str() {
                    "cal" => View::Cal,
                    "list" => View::List,
                    "preach" => View::Preach,
                    "about" => View::About,
                    _ => return Err(format!("--view 未知视图 {v}（cal|list|preach|about）")),
                });
            }
            "--theme" => {
                o.theme = Some(match v.as_str() {
                    "auto" => ThemeMode::Auto,
                    "light" => ThemeMode::Light,
                    "dark" => ThemeMode::Dark,
                    _ => return Err(format!("--theme 未知主题 {v}（auto|light|dark）")),
                });
            }
            "--date" => {
                let b = v.as_bytes();
                if v.len() != 10 || b[4] != b'-' || b[7] != b'-' {
                    return Err("--date 需要 YYYY-MM-DD 格式".into());
                }
                o.date = Some(v);
            }
            "--open-event" => o.open_event = Some(v),
            "--play" => o.play = Some(v),
            _ => return Err(format!("未知参数 {k}")),
        }
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_md_lists_all_commands() {
        let md = agent_md();
        for c in COMMANDS {
            assert!(md.contains(c.name), "agent.md 缺命令 {}", c.name);
            assert!(md.contains(c.example), "agent.md 缺示例: {}", c.example);
        }
        assert!(md.contains("--dry-run") && md.contains("--yes"));
        assert!(md.contains("退出码"));
    }

    #[test]
    fn agent_doc_sync() {
        // 文档与代码同步：提交进仓库的 agent.md 必须与 agent_md() 逐字一致
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/agent.md");
        let on_disk = std::fs::read_to_string(path)
            .expect("agent.md 缺失——跑 cargo run -- agent-md 生成并提交");
        assert_eq!(
            on_disk,
            agent_md(),
            "agent.md 与代码定义漂移——跑 cargo run -- agent-md 重新生成"
        );
    }

    #[test]
    fn gui_flags_parse() {
        let o = parse_gui(&[
            "--view".into(),
            "preach".into(),
            "--theme=dark".into(),
            "--date".into(),
            "2026-12-13".into(),
            "--open-event".into(),
            "812345_0".into(),
            "--play".into(),
            "2".into(),
        ])
        .expect("parse");
        assert_eq!(o.view, Some(View::Preach));
        assert_eq!(o.theme, Some(ThemeMode::Dark));
        assert_eq!(o.date.as_deref(), Some("2026-12-13"));
        assert_eq!(o.open_event.as_deref(), Some("812345_0"));
        assert_eq!(o.play.as_deref(), Some("2"));
    }

    #[test]
    fn gui_flags_reject_bad() {
        assert!(parse_gui(&["--view".into(), "nope".into()]).is_err());
        assert!(parse_gui(&["--date".into(), "2026/12/13".into()]).is_err());
        assert!(parse_gui(&["--theme".into(), "dark".into(), "--zzz".into()]).is_err());
    }

    #[test]
    fn split_flags_forms() {
        // 只有声明的旗标吃值；裸旗标后的 token 保持位置参数
        let args = [
            "--a=1".into(),
            "--b".into(),
            "2".into(),
            "--c".into(),
            "pos".into(),
        ];
        let f = split_flags(&args, &["--b"]);
        assert_eq!(f[0], ("--a".into(), Some("1".into())));
        assert_eq!(f[1], ("--b".into(), Some("2".into())));
        assert_eq!(f[2], ("--c".into(), None));
        assert_eq!(f[3], ("pos".into(), None));
    }
}
