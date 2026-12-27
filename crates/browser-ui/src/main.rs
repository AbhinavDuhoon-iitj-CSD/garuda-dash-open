use browser_ui::{BrowserApp, BrowserEvent, LaunchOptions};
use winit::event_loop::EventLoop;

fn parse_launch_options() -> LaunchOptions {
    let mut debug_web = std::env::var("RUSTIUM_DEBUG_WEB")
        .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes"))
        .unwrap_or(false);
    let mut initial_url = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--debug-web" => debug_web = true,
            "--url" => {
                if let Some(u) = args.next() {
                    initial_url = Some(u);
                }
            }
            other if !other.starts_with('-') && initial_url.is_none() => {
                initial_url = Some(other.to_string());
            }
            _ => {}
        }
    }

    LaunchOptions {
        debug_web,
        initial_url,
    }
}

fn main() {
    let opts = parse_launch_options();
    if opts.debug_web {
        eprintln!("Starting Rustium Browser (debug-web enabled)...");
    } else {
        println!("Starting Rustium Browser (Pure Rust, Servo + egui)...");
    }
    let event_loop = match EventLoop::<BrowserEvent>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("Failed to create event loop: {e}");
            std::process::exit(1);
        }
    };
    let proxy = event_loop.create_proxy();
    let mut app = BrowserApp::new(proxy).with_launch_options(opts);
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("Event loop error: {e}");
        std::process::exit(1);
    }
}
