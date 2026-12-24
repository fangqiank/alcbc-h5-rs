# agent.md — alcbc-h5-rs AI 操作手册

> 本文件由 `agent-md` 子命令从 `src/cli.rs` 的 COMMANDS 定义表**自动生成**，勿手改；
> `cargo test` 的 agent_doc_sync 测试校验本文档与代码同步。

丰盛教会动态桌面应用（Rust/egui 原生，无 WebView）。数据源：EventOn 活动 API、
讲道 API、官网节目单端点。时间均为卡尔加里（固定 UTC-6，不切冬令时）。

## 启动方式

- 无参数：启动图形界面（420×900 竖窗）
- `--*` 旗标：启动图形界面并注入初始状态：
  - `--view cal|list|preach|about` 初始视图
  - `--theme auto|light|dark` 初始主题
  - `--date <YYYY-MM-DD>` 初始选中日期
  - `--open-event <id>` 启动后直接打开活动详情
  - `--play <序号|标题>` 启动后播放讲道（序号为 query-sermons 顺序，1 起）

## 全局约定

- 数据类命令（`query-*` / `export-ics`）支持 `--json`：stdout 严格 JSON；进度/警告日志走 stderr
- 退出码：`0` 成功 · `2` 参数错误 · `4` 资源不存在/网络不可达 · `5` I/O 错误
- 写操作护栏：先 `--dry-run` 看预览，实际执行必须显式 `--yes`；每次落盘追加一行 JSON 操作日志（`%TEMP%/alcbc-cli.log`）
- 网络失败以退出码 4 结束：`--json` 时 stdout 为 `{"error": "..."}`，缺省为 stderr 人类可读行

## 命令

### query-events — 查询活动列表（只读，支持按月/按日过滤）

| 参数 | 说明 |
|---|---|
| `--month <YYYY-MM>` | 按月过滤（卡尔加里日期） |
| `--date <YYYY-MM-DD>` | 按日过滤 |
| `--json` | 输出 JSON 数组（缺省人类可读行） |

示例：`alcbc-h5-rs query-events --month 2026-12 --json`

### query-sermons — 查询讲道列表（当年+去年，clean=1 字段）

| 参数 | 说明 |
|---|---|
| `--json` | 输出 JSON 数组 |

示例：`alcbc-h5-rs query-sermons --json`

### query-worship — 查询主日节目单（日期 → 节目单文本）

| 参数 | 说明 |
|---|---|
| `--json` | 输出按日期排序的 JSON 数组 |

示例：`alcbc-h5-rs query-worship --json`

### export-ics — 把活动导出为日历 .ics 文件（写操作：--dry-run 预览 / --yes 落盘 + 操作日志）

| 参数 | 说明 |
|---|---|
| `<event-id>` | 活动 ID（query-events JSON 里的 id 字段，如 812345_0） |
| `--out <PATH>` | 输出路径（缺省 %TEMP%/alcbc-event.ics） |
| `--dry-run` | 只打印预览（将写哪里/多大），不落盘 |
| `--yes` | 确认执行写操作 |
| `--json` | 输出 JSON |

示例：`alcbc-h5-rs export-ics 812345_0 --dry-run --json`

### agent-md — 重新生成本文档（agent.md）——代码改动后运行

| 参数 | 说明 |
|---|---|
| `--out <PATH>` | 输出路径（缺省 ./agent.md） |

示例：`alcbc-h5-rs agent-md`
