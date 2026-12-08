fn main() {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(8)))
        .build()
        .new_agent();
    for url in [
        "https://api.livemessenger.win/api/events",
        "https://preach.livemessenger.win/api/posts?per_page=3&clean=1&category=preaching2026,preaching2025",
        "https://www.abundantlifecbc.org/wp-json/eventon/worship",
    ] {
        match agent.get(url).call() {
            Ok(mut r) => {
                let len = r.body_mut().read_to_vec().map(|v| v.len()).unwrap_or(0);
                println!("OK {len}B {url}");
            }
            Err(e) => println!("FAIL {url}\n  -> {e}"),
        }
    }
}
