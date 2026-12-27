use browser_ui::BrowserApp;

fn main() {
    println!("Starting Rustium Browser (Pure Rust, winit)...");

    let event_loop = winit::event_loop::EventLoop::new().unwrap();
    let mut app = BrowserApp::new();
    event_loop.run_app(&mut app).unwrap();
}