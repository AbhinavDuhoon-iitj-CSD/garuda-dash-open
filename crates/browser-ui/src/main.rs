use browser_ui::{BrowserApp, BrowserEvent};
use winit::event_loop::EventLoop;

fn main() {
    println!("Starting Rustium Browser (Pure Rust, Servo + egui)...");
    let event_loop = match EventLoop::<BrowserEvent>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("Failed to create event loop: {e}");
            std::process::exit(1);
        }
    };
    let proxy = event_loop.create_proxy();
    let mut app = BrowserApp::new(proxy);
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("Event loop error: {e}");
        std::process::exit(1);
    }
}
