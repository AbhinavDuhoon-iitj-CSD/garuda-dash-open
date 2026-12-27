/// Minimal winit-based browser window.
pub struct BrowserWindow {
    window: winit::window::Window,
}

impl BrowserWindow {
    pub fn new(window: winit::window::Window) -> Self {
        Self { window }
    }

    pub fn window(&self) -> &winit::window::Window {
        &self.window
    }
}

pub struct BrowserApp {
    window: Option<BrowserWindow>,
}

impl BrowserApp {
    pub fn new() -> Self {
        Self { window: None }
    }
}

impl winit::application::ApplicationHandler<()> for BrowserApp {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if self.window.is_none() {
            let window = event_loop
                .create_window(
                    winit::window::Window::default_attributes()
                        .with_title("Rustium Browser")
                        .with_inner_size(winit::dpi::PhysicalSize::new(1024.0, 768.0)),
                )
                .unwrap();
            self.window = Some(BrowserWindow::new(window));
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        if let winit::event::WindowEvent::CloseRequested = event {
            std::process::exit(0);
        }
    }
}