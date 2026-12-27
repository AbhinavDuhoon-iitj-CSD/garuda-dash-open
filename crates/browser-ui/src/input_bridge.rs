//! Input event translation between `winit 0.30`, `egui 0.28`, and `servo 0.9.0`.
//!
//! `egui-winit 0.28` targets `winit 0.29`, so `winit 0.30` events are translated here.
//! Clipboard access uses `arboard` directly.

use std::time::Instant;

use egui::{Event as EguiEvent, Key as EguiKey, Modifiers as EguiModifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use servo::{
    Code, DevicePoint, InputEvent, Key as ServoKey, KeyState, KeyboardEvent, Location,
    Modifiers as ServoModifiers, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent,
    NamedKey as ServoNamedKey, WheelDelta, WheelEvent, WheelMode,
};
use url::Url;
use winit::dpi::PhysicalPosition;
use winit::event::{
    ElementState, Ime, KeyEvent, MouseButton as WinitMouseButton, MouseScrollDelta, TouchPhase,
};
use winit::keyboard::{Key as WinitKey, KeyCode, KeyLocation, ModifiersState, NamedKey as WinitNamedKey, PhysicalKey};
use winit::window::CursorIcon as WinitCursorIcon;

use crate::newtab::{SearchEngine, NEWTAB_URL};

/// Convert user-entered text in the address bar or New Tab search into a navigable URL.
///
/// - `rustium://newtab` stays as-is (handled natively by `egui`).
/// - Absolute URLs with an explicit scheme (`https://`, `http://`, `about:`, etc.) are kept.
/// - Domain-like inputs (`example.com`, `rust-lang.org/learn`, `localhost:3000`) are prefixed with `https://`.
/// - Plain text queries search the configured [`SearchEngine`].
pub fn normalize_navigation_target(raw: &str, search_engine: SearchEngine) -> Url {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(NEWTAB_URL) {
        return Url::parse(NEWTAB_URL).unwrap_or_else(|_| unreachable!());
    }

    if let Ok(parsed) = Url::parse(trimmed) {
        if matches!(
            parsed.scheme(),
            "http" | "https" | "about" | "data" | "file" | "view-source" | "rustium"
        ) {
            return parsed;
        }
    }

    let has_whitespace = trimmed.chars().any(char::is_whitespace);
    let looks_like_host = !has_whitespace
        && (trimmed.contains('.')
            || trimmed.starts_with("localhost")
            || trimmed.starts_with('['));

    if looks_like_host {
        let candidate = format!("https://{trimmed}");
        if let Ok(parsed) = Url::parse(&candidate) {
            return parsed;
        }
    }

    let mut search = Url::parse(search_engine.base_url()).unwrap_or_else(|_| unreachable!());
    search.query_pairs_mut().append_pair("q", trimmed);
    search
}

/// Lightweight `winit 0.30` -> `egui 0.28` input bridge with native clipboard support.
pub struct EguiInputBridge {
    start_time: Instant,
    events: Vec<EguiEvent>,
    modifiers: EguiModifiers,
    winit_modifiers: ModifiersState,
    pointer_pos: Option<Pos2>,
    clipboard: Option<arboard::Clipboard>,
    last_cursor: WinitCursorIcon,
}

impl EguiInputBridge {
    pub fn new() -> Self {
        Self {
            start_time: Instant::now(),
            events: Vec::new(),
            modifiers: EguiModifiers::default(),
            winit_modifiers: ModifiersState::default(),
            pointer_pos: None,
            clipboard: arboard::Clipboard::new().ok(),
            last_cursor: WinitCursorIcon::Default,
        }
    }

    pub fn winit_modifiers(&self) -> ModifiersState {
        self.winit_modifiers
    }

    pub fn on_modifiers_changed(&mut self, state: ModifiersState) {
        self.winit_modifiers = state;
        let mac_cmd = cfg!(target_os = "macos") && state.super_key();
        self.modifiers = EguiModifiers {
            alt: state.alt_key(),
            ctrl: state.control_key(),
            shift: state.shift_key(),
            mac_cmd,
            command: if cfg!(target_os = "macos") {
                state.super_key()
            } else {
                state.control_key()
            },
        };
    }

    pub fn on_cursor_moved(&mut self, pos_px: PhysicalPosition<f64>, scale_factor: f64) {
        let pos = Pos2::new(
            (pos_px.x / scale_factor) as f32,
            (pos_px.y / scale_factor) as f32,
        );
        self.pointer_pos = Some(pos);
        self.events.push(EguiEvent::PointerMoved(pos));
    }

    pub fn on_cursor_left(&mut self) {
        self.pointer_pos = None;
        self.events.push(EguiEvent::PointerGone);
    }

    pub fn on_mouse_input(&mut self, state: ElementState, button: WinitMouseButton) {
        let Some(egui_button) = (match button {
            WinitMouseButton::Left => Some(PointerButton::Primary),
            WinitMouseButton::Right => Some(PointerButton::Secondary),
            WinitMouseButton::Middle => Some(PointerButton::Middle),
            WinitMouseButton::Back => Some(PointerButton::Extra1),
            WinitMouseButton::Forward => Some(PointerButton::Extra2),
            WinitMouseButton::Other(_) => None,
        }) else {
            return;
        };

        if let Some(pos) = self.pointer_pos {
            self.events.push(EguiEvent::PointerButton {
                pos,
                button: egui_button,
                pressed: state == ElementState::Pressed,
                modifiers: self.modifiers,
            });
        }
    }

    pub fn on_mouse_wheel(&mut self, delta: MouseScrollDelta, scale_factor: f64) {
        let (unit, vec) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (egui::MouseWheelUnit::Line, Vec2::new(x, y)),
            MouseScrollDelta::PixelDelta(pos) => (
                egui::MouseWheelUnit::Point,
                Vec2::new(
                    (pos.x / scale_factor) as f32,
                    (pos.y / scale_factor) as f32,
                ),
            ),
        };
        self.events.push(EguiEvent::MouseWheel {
            unit,
            delta: vec,
            modifiers: self.modifiers,
        });
    }

    pub fn on_focused(&mut self, focused: bool) {
        self.events.push(EguiEvent::WindowFocused(focused));
    }

    pub fn on_ime(&mut self, ime: &Ime) {
        if let Ime::Commit(text) = ime {
            self.events.push(EguiEvent::Text(text.clone()));
        }
    }

    pub fn on_keyboard_input(&mut self, event: &KeyEvent) {
        let pressed = event.state == ElementState::Pressed;

        if pressed && self.modifiers.command {
            if let WinitKey::Character(ref s) = event.logical_key {
                match s.to_ascii_lowercase().as_str() {
                    "c" => {
                        self.events.push(EguiEvent::Copy);
                        return;
                    }
                    "x" => {
                        self.events.push(EguiEvent::Cut);
                        return;
                    }
                    "v" => {
                        if let Some(contents) = self.clipboard.as_mut().and_then(|c| c.get_text().ok()) {
                            if !contents.is_empty() {
                                self.events.push(EguiEvent::Paste(contents));
                            }
                        }
                        return;
                    }
                    _ => {}
                }
            }
        }

        if let Some(key) = winit_key_to_egui(&event.logical_key) {
            self.events.push(EguiEvent::Key {
                key,
                physical_key: None,
                pressed,
                repeat: event.repeat,
                modifiers: self.modifiers,
            });
        }

        if pressed && !self.modifiers.command && !self.modifiers.ctrl {
            if let Some(text) = &event.text {
                let filtered: String = text
                    .chars()
                    .filter(|c| !c.is_control() && *c != '\u{7f}')
                    .collect();
                if !filtered.is_empty() {
                    self.events.push(EguiEvent::Text(filtered));
                }
            }
        }
    }

    pub fn take_raw_input(
        &mut self,
        width_px: u32,
        height_px: u32,
        native_scale_factor: f64,
        ui_scale: f64,
    ) -> RawInput {
        let native_ppp = native_scale_factor.max(0.5) as f32;
        let ppp = (native_scale_factor.max(0.5) * ui_scale.clamp(0.5, 2.0)) as f32;
        let mut raw_input = RawInput {
            viewport_id: egui::ViewportId::ROOT,
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(width_px as f32 / ppp, height_px as f32 / ppp),
            )),
            time: Some(self.start_time.elapsed().as_secs_f64()),
            modifiers: self.modifiers,
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        raw_input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(native_ppp);
        raw_input
    }

    pub fn apply_platform_output(
        &mut self,
        output: &egui::PlatformOutput,
        window: &winit::window::Window,
        apply_cursor: bool,
    ) {
        if !output.copied_text.is_empty() {
            if let Some(clipboard) = self.clipboard.as_mut() {
                let _ = clipboard.set_text(output.copied_text.clone());
            }
        }

        if apply_cursor {
            let icon = egui_cursor_to_winit(output.cursor_icon);
            if icon != self.last_cursor {
                window.set_cursor(icon);
                self.last_cursor = icon;
            }
        }
    }

    pub fn set_window_cursor(&mut self, icon: WinitCursorIcon, window: &winit::window::Window) {
        if icon != self.last_cursor {
            window.set_cursor(icon);
            self.last_cursor = icon;
        }
    }
}

impl Default for EguiInputBridge {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert a window cursor position in physical pixels into a Servo WebView-local device point.
pub fn content_point(
    pos_px: PhysicalPosition<f64>,
    vp_x_px: f64,
    vp_y_from_top_px: f64,
) -> DevicePoint {
    DevicePoint::new(
        (pos_px.x - vp_x_px).max(0.0) as f32,
        (pos_px.y - vp_y_from_top_px).max(0.0) as f32,
    )
}

pub fn servo_mouse_move_event(
    pos_px: PhysicalPosition<f64>,
    vp_x_px: f64,
    vp_y_from_top_px: f64,
) -> InputEvent {
    InputEvent::MouseMove(MouseMoveEvent::new(
        content_point(pos_px, vp_x_px, vp_y_from_top_px).into(),
    ))
}

pub fn servo_mouse_button_event(
    state: ElementState,
    button: WinitMouseButton,
    pos_px: PhysicalPosition<f64>,
    vp_x_px: f64,
    vp_y_from_top_px: f64,
) -> InputEvent {
    let action = match state {
        ElementState::Pressed => MouseButtonAction::Down,
        ElementState::Released => MouseButtonAction::Up,
    };
    let servo_button = match button {
        WinitMouseButton::Left => MouseButton::Primary,
        WinitMouseButton::Right => MouseButton::Secondary,
        WinitMouseButton::Middle => MouseButton::Auxiliary,
        WinitMouseButton::Back => MouseButton::Back,
        WinitMouseButton::Forward => MouseButton::Forward,
        WinitMouseButton::Other(v) => MouseButton::Other(v),
    };
    InputEvent::MouseButton(MouseButtonEvent::new(
        action,
        servo_button,
        content_point(pos_px, vp_x_px, vp_y_from_top_px).into(),
    ))
}

/// Whether a `MouseWheel` event carries non-zero scroll movement that should be
/// forwarded to Servo. Zero-delta `Ended`/`Cancelled` trackpad events are skipped
/// to avoid redundant IPC and hit tests while keeping the scroll pump warm.
pub fn should_forward_wheel_to_servo(delta: MouseScrollDelta, phase: TouchPhase) -> bool {
    let non_zero = match delta {
        MouseScrollDelta::LineDelta(x, y) => x.abs() > f32::EPSILON || y.abs() > f32::EPSILON,
        MouseScrollDelta::PixelDelta(d) => d.x.abs() > f64::EPSILON || d.y.abs() > f64::EPSILON,
    };
    non_zero || matches!(phase, TouchPhase::Moved)
}

pub fn servo_wheel_event(
    delta: MouseScrollDelta,
    pos_px: PhysicalPosition<f64>,
    vp_x_px: f64,
    vp_y_from_top_px: f64,
    modifiers: ModifiersState,
) -> InputEvent {
    let (dx, dy, mode) = match delta {
        MouseScrollDelta::LineDelta(x, y) => {
            ((x * 76.0) as f64, (y * 76.0) as f64, WheelMode::DeltaLine)
        }
        MouseScrollDelta::PixelDelta(d) => (d.x, d.y, WheelMode::DeltaPixel),
    };
    InputEvent::Wheel(WheelEvent::new(
        WheelDelta {
            x: dx,
            y: dy,
            z: 0.0,
            mode,
        },
        content_point(pos_px, vp_x_px, vp_y_from_top_px).into(),
        winit_modifiers_to_servo(modifiers),
    ))
}

pub fn servo_keyboard_event(event: &KeyEvent, modifiers: ModifiersState) -> InputEvent {
    let state = match event.state {
        ElementState::Pressed => KeyState::Down,
        ElementState::Released => KeyState::Up,
    };
    let key = match &event.logical_key {
        WinitKey::Named(WinitNamedKey::Space) => ServoKey::Character(" ".to_string()),
        WinitKey::Named(named) => ServoKey::Named(winit_named_key_to_servo(*named)),
        WinitKey::Character(s) => ServoKey::Character(s.to_string()),
        _ => ServoKey::Named(ServoNamedKey::Unidentified),
    };
    let code = match event.physical_key {
        PhysicalKey::Code(c) => winit_code_to_servo(c),
        PhysicalKey::Unidentified(_) => Code::Unidentified,
    };
    let location = match event.location {
        KeyLocation::Standard => Location::Standard,
        KeyLocation::Left => Location::Left,
        KeyLocation::Right => Location::Right,
        KeyLocation::Numpad => Location::Numpad,
    };

    InputEvent::Keyboard(KeyboardEvent::new_without_event(
        state,
        key,
        code,
        location,
        winit_modifiers_to_servo(modifiers),
        event.repeat,
        false,
    ))
}

pub fn winit_modifiers_to_servo(state: ModifiersState) -> ServoModifiers {
    let mut mods = ServoModifiers::empty();
    if state.shift_key() {
        mods.insert(ServoModifiers::SHIFT);
    }
    if state.control_key() {
        mods.insert(ServoModifiers::CONTROL);
    }
    if state.alt_key() {
        mods.insert(ServoModifiers::ALT);
    }
    if state.super_key() {
        mods.insert(ServoModifiers::META);
    }
    mods
}

pub fn servo_cursor_to_winit(cursor: servo::Cursor) -> WinitCursorIcon {
    match cursor {
        servo::Cursor::None | servo::Cursor::Default => WinitCursorIcon::Default,
        servo::Cursor::Pointer => WinitCursorIcon::Pointer,
        servo::Cursor::ContextMenu => WinitCursorIcon::ContextMenu,
        servo::Cursor::Help => WinitCursorIcon::Help,
        servo::Cursor::Progress => WinitCursorIcon::Progress,
        servo::Cursor::Wait => WinitCursorIcon::Wait,
        servo::Cursor::Cell => WinitCursorIcon::Cell,
        servo::Cursor::Crosshair => WinitCursorIcon::Crosshair,
        servo::Cursor::Text => WinitCursorIcon::Text,
        servo::Cursor::VerticalText => WinitCursorIcon::VerticalText,
        servo::Cursor::Alias => WinitCursorIcon::Alias,
        servo::Cursor::Copy => WinitCursorIcon::Copy,
        servo::Cursor::Move => WinitCursorIcon::Move,
        servo::Cursor::NoDrop => WinitCursorIcon::NoDrop,
        servo::Cursor::NotAllowed => WinitCursorIcon::NotAllowed,
        servo::Cursor::Grab => WinitCursorIcon::Grab,
        servo::Cursor::Grabbing => WinitCursorIcon::Grabbing,
        servo::Cursor::EResize => WinitCursorIcon::EResize,
        servo::Cursor::NResize => WinitCursorIcon::NResize,
        servo::Cursor::NeResize => WinitCursorIcon::NeResize,
        servo::Cursor::NwResize => WinitCursorIcon::NwResize,
        servo::Cursor::SResize => WinitCursorIcon::SResize,
        servo::Cursor::SeResize => WinitCursorIcon::SeResize,
        servo::Cursor::SwResize => WinitCursorIcon::SwResize,
        servo::Cursor::WResize => WinitCursorIcon::WResize,
        servo::Cursor::EwResize => WinitCursorIcon::EwResize,
        servo::Cursor::NsResize => WinitCursorIcon::NsResize,
        servo::Cursor::NeswResize => WinitCursorIcon::NeswResize,
        servo::Cursor::NwseResize => WinitCursorIcon::NwseResize,
        servo::Cursor::ColResize => WinitCursorIcon::ColResize,
        servo::Cursor::RowResize => WinitCursorIcon::RowResize,
        servo::Cursor::AllScroll => WinitCursorIcon::AllScroll,
        servo::Cursor::ZoomIn => WinitCursorIcon::ZoomIn,
        servo::Cursor::ZoomOut => WinitCursorIcon::ZoomOut,
    }
}

fn egui_cursor_to_winit(cursor: egui::CursorIcon) -> WinitCursorIcon {
    match cursor {
        egui::CursorIcon::Default => WinitCursorIcon::Default,
        egui::CursorIcon::None => WinitCursorIcon::Default,
        egui::CursorIcon::ContextMenu => WinitCursorIcon::ContextMenu,
        egui::CursorIcon::Help => WinitCursorIcon::Help,
        egui::CursorIcon::PointingHand => WinitCursorIcon::Pointer,
        egui::CursorIcon::Progress => WinitCursorIcon::Progress,
        egui::CursorIcon::Wait => WinitCursorIcon::Wait,
        egui::CursorIcon::Cell => WinitCursorIcon::Cell,
        egui::CursorIcon::Crosshair => WinitCursorIcon::Crosshair,
        egui::CursorIcon::Text => WinitCursorIcon::Text,
        egui::CursorIcon::VerticalText => WinitCursorIcon::VerticalText,
        egui::CursorIcon::Alias => WinitCursorIcon::Alias,
        egui::CursorIcon::Copy => WinitCursorIcon::Copy,
        egui::CursorIcon::Move => WinitCursorIcon::Move,
        egui::CursorIcon::NoDrop => WinitCursorIcon::NoDrop,
        egui::CursorIcon::NotAllowed => WinitCursorIcon::NotAllowed,
        egui::CursorIcon::Grab => WinitCursorIcon::Grab,
        egui::CursorIcon::Grabbing => WinitCursorIcon::Grabbing,
        egui::CursorIcon::AllScroll => WinitCursorIcon::AllScroll,
        egui::CursorIcon::ResizeHorizontal => WinitCursorIcon::EwResize,
        egui::CursorIcon::ResizeNeSw => WinitCursorIcon::NeswResize,
        egui::CursorIcon::ResizeNwSe => WinitCursorIcon::NwseResize,
        egui::CursorIcon::ResizeVertical => WinitCursorIcon::NsResize,
        egui::CursorIcon::ResizeEast => WinitCursorIcon::EResize,
        egui::CursorIcon::ResizeSouthEast => WinitCursorIcon::SeResize,
        egui::CursorIcon::ResizeSouth => WinitCursorIcon::SResize,
        egui::CursorIcon::ResizeSouthWest => WinitCursorIcon::SwResize,
        egui::CursorIcon::ResizeWest => WinitCursorIcon::WResize,
        egui::CursorIcon::ResizeNorthWest => WinitCursorIcon::NwResize,
        egui::CursorIcon::ResizeNorth => WinitCursorIcon::NResize,
        egui::CursorIcon::ResizeNorthEast => WinitCursorIcon::NeResize,
        egui::CursorIcon::ResizeColumn => WinitCursorIcon::ColResize,
        egui::CursorIcon::ResizeRow => WinitCursorIcon::RowResize,
        egui::CursorIcon::ZoomIn => WinitCursorIcon::ZoomIn,
        egui::CursorIcon::ZoomOut => WinitCursorIcon::ZoomOut,
    }
}

fn winit_key_to_egui(key: &WinitKey) -> Option<EguiKey> {
    match key {
        WinitKey::Named(n) => match n {
            WinitNamedKey::ArrowDown => Some(EguiKey::ArrowDown),
            WinitNamedKey::ArrowLeft => Some(EguiKey::ArrowLeft),
            WinitNamedKey::ArrowRight => Some(EguiKey::ArrowRight),
            WinitNamedKey::ArrowUp => Some(EguiKey::ArrowUp),
            WinitNamedKey::Escape => Some(EguiKey::Escape),
            WinitNamedKey::Tab => Some(EguiKey::Tab),
            WinitNamedKey::Backspace => Some(EguiKey::Backspace),
            WinitNamedKey::Enter => Some(EguiKey::Enter),
            WinitNamedKey::Space => Some(EguiKey::Space),
            WinitNamedKey::Insert => Some(EguiKey::Insert),
            WinitNamedKey::Delete => Some(EguiKey::Delete),
            WinitNamedKey::Home => Some(EguiKey::Home),
            WinitNamedKey::End => Some(EguiKey::End),
            WinitNamedKey::PageUp => Some(EguiKey::PageUp),
            WinitNamedKey::PageDown => Some(EguiKey::PageDown),
            _ => None,
        },
        WinitKey::Character(s) => match s.to_ascii_lowercase().as_str() {
            "\r" | "\n" => Some(EguiKey::Enter),
            "a" => Some(EguiKey::A),
            "c" => Some(EguiKey::C),
            "k" => Some(EguiKey::K),
            "l" => Some(EguiKey::L),
            "r" => Some(EguiKey::R),
            "t" => Some(EguiKey::T),
            "v" => Some(EguiKey::V),
            "w" => Some(EguiKey::W),
            "x" => Some(EguiKey::X),
            "y" => Some(EguiKey::Y),
            "z" => Some(EguiKey::Z),
            _ => None,
        },
        _ => None,
    }
}

fn winit_named_key_to_servo(key: WinitNamedKey) -> ServoNamedKey {
    match key {
        WinitNamedKey::Enter => ServoNamedKey::Enter,
        WinitNamedKey::Tab => ServoNamedKey::Tab,
        WinitNamedKey::Space => ServoNamedKey::Unidentified,
        WinitNamedKey::ArrowDown => ServoNamedKey::ArrowDown,
        WinitNamedKey::ArrowLeft => ServoNamedKey::ArrowLeft,
        WinitNamedKey::ArrowRight => ServoNamedKey::ArrowRight,
        WinitNamedKey::ArrowUp => ServoNamedKey::ArrowUp,
        WinitNamedKey::End => ServoNamedKey::End,
        WinitNamedKey::Home => ServoNamedKey::Home,
        WinitNamedKey::PageDown => ServoNamedKey::PageDown,
        WinitNamedKey::PageUp => ServoNamedKey::PageUp,
        WinitNamedKey::Backspace => ServoNamedKey::Backspace,
        WinitNamedKey::Delete => ServoNamedKey::Delete,
        WinitNamedKey::Insert => ServoNamedKey::Insert,
        WinitNamedKey::Escape => ServoNamedKey::Escape,
        WinitNamedKey::Shift => ServoNamedKey::Shift,
        WinitNamedKey::Control => ServoNamedKey::Control,
        WinitNamedKey::Alt => ServoNamedKey::Alt,
        WinitNamedKey::Super => ServoNamedKey::Meta,
        WinitNamedKey::CapsLock => ServoNamedKey::CapsLock,
        WinitNamedKey::F1 => ServoNamedKey::F1,
        WinitNamedKey::F2 => ServoNamedKey::F2,
        WinitNamedKey::F3 => ServoNamedKey::F3,
        WinitNamedKey::F4 => ServoNamedKey::F4,
        WinitNamedKey::F5 => ServoNamedKey::F5,
        WinitNamedKey::F6 => ServoNamedKey::F6,
        WinitNamedKey::F7 => ServoNamedKey::F7,
        WinitNamedKey::F8 => ServoNamedKey::F8,
        WinitNamedKey::F9 => ServoNamedKey::F9,
        WinitNamedKey::F10 => ServoNamedKey::F10,
        WinitNamedKey::F11 => ServoNamedKey::F11,
        WinitNamedKey::F12 => ServoNamedKey::F12,
        _ => ServoNamedKey::Unidentified,
    }
}

fn winit_code_to_servo(code: KeyCode) -> Code {
    match code {
        KeyCode::Backquote => Code::Backquote,
        KeyCode::Backslash => Code::Backslash,
        KeyCode::BracketLeft => Code::BracketLeft,
        KeyCode::BracketRight => Code::BracketRight,
        KeyCode::Comma => Code::Comma,
        KeyCode::Digit0 => Code::Digit0,
        KeyCode::Digit1 => Code::Digit1,
        KeyCode::Digit2 => Code::Digit2,
        KeyCode::Digit3 => Code::Digit3,
        KeyCode::Digit4 => Code::Digit4,
        KeyCode::Digit5 => Code::Digit5,
        KeyCode::Digit6 => Code::Digit6,
        KeyCode::Digit7 => Code::Digit7,
        KeyCode::Digit8 => Code::Digit8,
        KeyCode::Digit9 => Code::Digit9,
        KeyCode::Equal => Code::Equal,
        KeyCode::KeyA => Code::KeyA,
        KeyCode::KeyB => Code::KeyB,
        KeyCode::KeyC => Code::KeyC,
        KeyCode::KeyD => Code::KeyD,
        KeyCode::KeyE => Code::KeyE,
        KeyCode::KeyF => Code::KeyF,
        KeyCode::KeyG => Code::KeyG,
        KeyCode::KeyH => Code::KeyH,
        KeyCode::KeyI => Code::KeyI,
        KeyCode::KeyJ => Code::KeyJ,
        KeyCode::KeyK => Code::KeyK,
        KeyCode::KeyL => Code::KeyL,
        KeyCode::KeyM => Code::KeyM,
        KeyCode::KeyN => Code::KeyN,
        KeyCode::KeyO => Code::KeyO,
        KeyCode::KeyP => Code::KeyP,
        KeyCode::KeyQ => Code::KeyQ,
        KeyCode::KeyR => Code::KeyR,
        KeyCode::KeyS => Code::KeyS,
        KeyCode::KeyT => Code::KeyT,
        KeyCode::KeyU => Code::KeyU,
        KeyCode::KeyV => Code::KeyV,
        KeyCode::KeyW => Code::KeyW,
        KeyCode::KeyX => Code::KeyX,
        KeyCode::KeyY => Code::KeyY,
        KeyCode::KeyZ => Code::KeyZ,
        KeyCode::Minus => Code::Minus,
        KeyCode::Period => Code::Period,
        KeyCode::Quote => Code::Quote,
        KeyCode::Semicolon => Code::Semicolon,
        KeyCode::Slash => Code::Slash,
        KeyCode::Backspace => Code::Backspace,
        KeyCode::Enter => Code::Enter,
        KeyCode::Space => Code::Space,
        KeyCode::Tab => Code::Tab,
        KeyCode::Delete => Code::Delete,
        KeyCode::End => Code::End,
        KeyCode::Home => Code::Home,
        KeyCode::Insert => Code::Insert,
        KeyCode::PageDown => Code::PageDown,
        KeyCode::PageUp => Code::PageUp,
        KeyCode::ArrowDown => Code::ArrowDown,
        KeyCode::ArrowLeft => Code::ArrowLeft,
        KeyCode::ArrowRight => Code::ArrowRight,
        KeyCode::ArrowUp => Code::ArrowUp,
        KeyCode::Escape => Code::Escape,
        KeyCode::AltLeft => Code::AltLeft,
        KeyCode::AltRight => Code::AltRight,
        KeyCode::ControlLeft => Code::ControlLeft,
        KeyCode::ControlRight => Code::ControlRight,
        KeyCode::ShiftLeft => Code::ShiftLeft,
        KeyCode::ShiftRight => Code::ShiftRight,
        KeyCode::SuperLeft => Code::MetaLeft,
        KeyCode::SuperRight => Code::MetaRight,
        KeyCode::CapsLock => Code::CapsLock,
        _ => Code::Unidentified,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        content_point, normalize_navigation_target, servo_wheel_event,
        should_forward_wheel_to_servo,
    };
    use crate::newtab::{SearchEngine, NEWTAB_URL};
    use servo::{InputEvent, WheelMode};
    use winit::dpi::PhysicalPosition;
    use winit::event::{MouseScrollDelta, TouchPhase};
    use winit::keyboard::ModifiersState;

    #[test]
    fn test_normalize_navigation_target() {
        assert_eq!(
            normalize_navigation_target("", SearchEngine::DuckDuckGo).as_str(),
            NEWTAB_URL
        );
        assert_eq!(
            normalize_navigation_target("rustium://newtab", SearchEngine::DuckDuckGo).as_str(),
            NEWTAB_URL
        );
        assert_eq!(
            normalize_navigation_target("https://example.com", SearchEngine::DuckDuckGo).as_str(),
            "https://example.com/"
        );
        assert_eq!(
            normalize_navigation_target("example.com", SearchEngine::DuckDuckGo).as_str(),
            "https://example.com/"
        );
        assert_eq!(
            normalize_navigation_target("rust-lang.org/learn", SearchEngine::DuckDuckGo).as_str(),
            "https://rust-lang.org/learn"
        );
        assert_eq!(
            normalize_navigation_target("pure rust browser", SearchEngine::DuckDuckGo).as_str(),
            "https://duckduckgo.com/?q=pure+rust+browser"
        );
        assert_eq!(
            normalize_navigation_target("pure rust browser", SearchEngine::Google).as_str(),
            "https://www.google.com/search?q=pure+rust+browser"
        );
    }

    #[test]
    fn test_content_point_subtracts_chrome_and_clamps() {
        let p = content_point(PhysicalPosition::new(200.0, 300.0), 96.0, 156.0);
        assert_eq!(p.x, 104.0);
        assert_eq!(p.y, 144.0);

        let clamped = content_point(PhysicalPosition::new(10.0, 20.0), 96.0, 156.0);
        assert_eq!(clamped.x, 0.0);
        assert_eq!(clamped.y, 0.0);
    }

    #[test]
    fn test_servo_wheel_event_pixel_and_line_modes() {
        let pos = PhysicalPosition::new(300.0, 400.0);
        let pixel_ev = servo_wheel_event(
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(4.0, -28.0)),
            pos,
            96.0,
            156.0,
            ModifiersState::empty(),
        );
        match pixel_ev {
            InputEvent::Wheel(w) => {
                assert_eq!(w.delta.x, 4.0);
                assert_eq!(w.delta.y, -28.0);
                assert_eq!(w.delta.mode, WheelMode::DeltaPixel);
            }
            _ => panic!("expected wheel event"),
        }

        let line_ev = servo_wheel_event(
            MouseScrollDelta::LineDelta(0.0, -2.0),
            pos,
            96.0,
            156.0,
            ModifiersState::empty(),
        );
        match line_ev {
            InputEvent::Wheel(w) => {
                assert_eq!(w.delta.x, 0.0);
                assert_eq!(w.delta.y, -152.0);
                assert_eq!(w.delta.mode, WheelMode::DeltaLine);
            }
            _ => panic!("expected wheel event"),
        }
    }

    #[test]
    fn test_should_forward_wheel_filters_empty_end_events() {
        assert!(!should_forward_wheel_to_servo(
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 0.0)),
            TouchPhase::Ended
        ));
        assert!(should_forward_wheel_to_servo(
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -12.0)),
            TouchPhase::Moved
        ));
        assert!(should_forward_wheel_to_servo(
            MouseScrollDelta::LineDelta(0.0, -1.0),
            TouchPhase::Moved
        ));
    }
}
