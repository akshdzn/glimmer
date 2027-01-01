use crate::events::AppEvent;
use glimmer_core::{Hotkey, HotkeyCode};
use rdev::{Event, EventType, Key, listen};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, RwLock};
use std::thread;
use tracing::warn;

pub struct RdevHotkeyBackend {
    binding: Arc<RwLock<Option<Hotkey>>>,
    paused: Arc<AtomicBool>,
}

impl RdevHotkeyBackend {
    pub fn start(initial: Option<Hotkey>, event_tx: Sender<AppEvent>) -> Self {
        let binding = Arc::new(RwLock::new(initial));
        let paused = Arc::new(AtomicBool::new(false));
        let binding_ref = Arc::clone(&binding);
        let paused_ref = Arc::clone(&paused);

        thread::Builder::new()
            .name("glimmer-rdev-hotkey".into())
            .spawn(move || {
                let mut ctrl = false;
                let mut alt = false;
                let mut shift = false;
                let mut meta = false;

                let callback = move |event: Event| {
                    match event.event_type {
                        EventType::KeyPress(key) => {
                            match key {
                                Key::ControlLeft | Key::ControlRight => ctrl = true,
                                Key::Alt | Key::AltGr => alt = true,
                                Key::ShiftLeft | Key::ShiftRight => shift = true,
                                Key::MetaLeft | Key::MetaRight => meta = true,
                                other => {
                                    if paused_ref.load(Ordering::Relaxed) {
                                        return;
                                    }
                                    if let Some(target) = binding_ref.read().unwrap().as_ref()
                                        && let Some(code) = map_rdev_key(other)
                                        && target.ctrl == ctrl
                                        && target.alt == alt
                                        && target.shift == shift
                                        && target.meta == meta
                                        && target.key == code
                                    {
                                        let _ = event_tx.send(AppEvent::Toggle);
                                    }
                                }
                            }
                        }
                        EventType::KeyRelease(key) => match key {
                            Key::ControlLeft | Key::ControlRight => ctrl = false,
                            Key::Alt | Key::AltGr => alt = false,
                            Key::ShiftLeft | Key::ShiftRight => shift = false,
                            Key::MetaLeft | Key::MetaRight => meta = false,
                            _ => {}
                        },
                        _ => {}
                    }
                };

                if let Err(err) = listen(callback) {
                    warn!("rdev listener error: {err:?}");
                }
            })
            .expect("failed to spawn rdev hotkey thread");

        Self { binding, paused }
    }

    pub fn update_hotkey(&self, hotkey: Option<Hotkey>) {
        *self.binding.write().unwrap() = hotkey;
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn open_os_shortcut_config(&self) {}
}

fn map_rdev_key(key: Key) -> Option<HotkeyCode> {
    let code = match key {
        Key::Space => HotkeyCode::Space,
        Key::Return => HotkeyCode::Return,
        Key::Escape => HotkeyCode::Escape,
        Key::Tab => HotkeyCode::Tab,
        Key::Backspace => HotkeyCode::Backspace,
        Key::KeyA => HotkeyCode::A, Key::KeyB => HotkeyCode::B, Key::KeyC => HotkeyCode::C,
        Key::KeyD => HotkeyCode::D, Key::KeyE => HotkeyCode::E, Key::KeyF => HotkeyCode::F,
        Key::KeyG => HotkeyCode::G, Key::KeyH => HotkeyCode::H, Key::KeyI => HotkeyCode::I,
        Key::KeyJ => HotkeyCode::J, Key::KeyK => HotkeyCode::K, Key::KeyL => HotkeyCode::L,
        Key::KeyM => HotkeyCode::M, Key::KeyN => HotkeyCode::N, Key::KeyO => HotkeyCode::O,
        Key::KeyP => HotkeyCode::P, Key::KeyQ => HotkeyCode::Q, Key::KeyR => HotkeyCode::R,
        Key::KeyS => HotkeyCode::S, Key::KeyT => HotkeyCode::T, Key::KeyU => HotkeyCode::U,
        Key::KeyV => HotkeyCode::V, Key::KeyW => HotkeyCode::W, Key::KeyX => HotkeyCode::X,
        Key::KeyY => HotkeyCode::Y, Key::KeyZ => HotkeyCode::Z,
        Key::Num0 => HotkeyCode::Key0, Key::Num1 => HotkeyCode::Key1, Key::Num2 => HotkeyCode::Key2,
        Key::Num3 => HotkeyCode::Key3, Key::Num4 => HotkeyCode::Key4, Key::Num5 => HotkeyCode::Key5,
        Key::Num6 => HotkeyCode::Key6, Key::Num7 => HotkeyCode::Key7, Key::Num8 => HotkeyCode::Key8,
        Key::Num9 => HotkeyCode::Key9,
        Key::F1 => HotkeyCode::F1, Key::F2 => HotkeyCode::F2, Key::F3 => HotkeyCode::F3,
        Key::F4 => HotkeyCode::F4, Key::F5 => HotkeyCode::F5, Key::F6 => HotkeyCode::F6,
        Key::F7 => HotkeyCode::F7, Key::F8 => HotkeyCode::F8, Key::F9 => HotkeyCode::F9,
        Key::F10 => HotkeyCode::F10, Key::F11 => HotkeyCode::F11, Key::F12 => HotkeyCode::F12,
        Key::Slash => HotkeyCode::Slash,
        Key::Comma => HotkeyCode::Comma,
        Key::Dot => HotkeyCode::Period,
        Key::SemiColon => HotkeyCode::Semicolon,
        _ => return None,
    };
    Some(code)
}
