// Windows exe 图标（资源管理器/任务栏）；其他平台无操作。
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Err(e) = winresource::WindowsResource::new()
            .set_icon("icons/icon.ico")
            .compile()
        {
            // 缺 icon.ico 只影响 exe 外观，不阻断编译
            eprintln!("winresource: {e}");
        }
    }
}
