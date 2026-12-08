//! Toolkit-level input events (independent of winit).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers { pub shift: bool, pub ctrl: bool, pub alt: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Enter, Escape, Backspace, Delete, Tab, Up, Down, Left, Right, Home, End, PageUp, PageDown,
    Insert, Space, F(u8), Char(char),
}

#[derive(Clone, Debug)]
pub enum Event {
    MouseMove { x: f32, y: f32 },
    MouseDown { x: f32, y: f32, button: u8, double: bool },
    MouseUp { x: f32, y: f32, button: u8 },
    Wheel { x: f32, y: f32, dy: f32 },
    KeyDown { key: Key, mods: Modifiers },
    Text(String),
}

impl Event {
    pub fn pos(&self) -> Option<(f32, f32)> {
        match *self {
            Event::MouseMove { x, y } | Event::MouseDown { x, y, .. } | Event::MouseUp { x, y, .. }
            | Event::Wheel { x, y, .. } => Some((x, y)),
            _ => None,
        }
    }
}
