//! Starts the Rust `web::WebServer` on the port given as the only argument (its `main`
//! always uses port 80); the counterpart of `tests/java/WebServerDriver.java`, used by
//! `tests/web_server_diff.rs`.

use sedona_sox::web::WebServer;

fn main() {
    let port = match std::env::args().nth(1).and_then(|a| a.parse::<i32>().ok()) {
        Some(p) => p,
        None => {
            eprintln!("usage: web_server <port>");
            std::process::exit(2);
        }
    };
    let mut ws = WebServer::new();
    ws.port = port;
    ws.start().expect("start");
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
