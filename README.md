# alcbc-h5-rs

丰盛教会动态 桌面版 — 用 Rust/egui 原生重写的 ALCBC H5 应用（无 WebView）。

对齐目标是 [alcbc-h5](https://github.com/)（线上 H5：cal.livemessenger.win；alcbc-tauri 即其 WebView 壳）的功能与界面：数据同源、样式逐值复刻。

![架构](architecture.svg)

## 功能

- **月历 / 周历 / 当日 / 列表** 四视图，活动卡片色条、徽章（已结束 / 进行中 / 已取消）、两级取消（整系列 + 单场次）
- **详情 bottom sheet**：渐变头带、海报图、地点（可点开地图）、节目单三列表格、组织者、添加到日历（生成 .ics）
- **讲道录音**：封面卡、迷你播放器、MP3 流式边下边播、Range 断点续传、直连失败回落本地代理
- **主题三档**：跟随系统 / 亮 / 暗，调色板与 H5 `:root` 变量逐值一致
- **时区**：卡尔加里固定 UTC-6（2026-11 起不切冬令时），Hinnant 民用历算法

## 技术栈

| 类别 | 技术 |
|---|---|
| 语言 | Rust（edition 2024，MSRV 1.98） |
| GUI | eframe / egui 0.38（即时模式，GPU 渲染，无 WebView） |
| 图片 | egui_extras（http/file loader）+ image 0.25（png/jpeg/webp） |
| 音频 | fastframe-audio（输出）+ symphonia 0.5（MP3 流式解码）+ SPSC Ring |
| 主题 | fastframe-theme（H5 `:root` 调色板解析） |
| HTTP | ureq 3（直连 → 本地代理回落，全局超时） |
| 序列化 | serde_json（宽松解析，坏记录逐场跳过） |
| 打包 | winresource（exe 图标）+ NSIS 安装器 + GitHub Actions（Win/macOS） |

## CLI（AI 可指挥）

无参数启动 GUI；带子命令进入 CLI 模式（`--json` 结构化输出、稳定退出码、写操作 `--dry-run`/`--yes` + 操作日志）。全部用法见 **[agent.md](agent.md)**（由 `src/cli.rs` 的 COMMANDS 定义表自动生成，`cargo test` 校验同步）：

```bash
alcbc-h5-rs query-events --month 2026-12 --json   # 查活动
alcbc-h5-rs query-sermons --json                  # 查讲道
alcbc-h5-rs query-worship --json                  # 查节目单
alcbc-h5-rs export-ics <id> --dry-run             # 预览导出日历
alcbc-h5-rs export-ics <id> --yes                 # 落盘 + 操作日志
alcbc-h5-rs --view preach --play 1                # GUI 旗标：启动即播讲道
```

退出码：0 成功 · 2 参数错 · 3 歧义需人工 · 4 资源不存在/网络不可达 · 5 I/O。

## 构建

```bash
cargo build --release        # Windows 直接出单 exe
cargo test                   # 解析 + 网络续传测试
```

- Windows：`packaging/windows/installer.nsi` 出 NSIS 安装器
- macOS：`.github/workflows/macos.yml` 云构建（只挂 tag / 手动触发）
- 依赖本机 OpenGL/金属后端即可，无需 WebView2 运行时

## 结构

| 文件 | 职责 |
|---|---|
| `src/data.rs` | EventOn / 讲道 / 节目单 REST 拉取与宽松解析（repeats 权威场次） |
| `src/ui.rs` | 全部界面：四视图、详情 sheet、播放器、关于页 |
| `src/audio.rs` | SPSC Ring + symphonia 流式解码 + fastframe 输出 |
| `src/theme.rs` | H5 调色板（暗/亮双套） |
| `src/calendar.rs` | 固定 UTC-6 时区与民用历 |
| `examples/audio_probe.rs` | 无头音频管线探针（设备 + 解码 + 非静音断言） |
