//! Keyboard and mouse input for one frame.
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods { pub shift: bool, pub ctrl: bool, pub alt: bool, pub logo: bool }

impl Mods {
    pub const NONE: Mods = Mods { shift: false, ctrl: false, alt: false, logo: false };
    pub const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false, logo: false };
    pub const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false, logo: false };
    pub const ALT: Mods = Mods { shift: false, ctrl: false, alt: true, logo: false };
    pub const CTRL_SHIFT: Mods = Mods { shift: true, ctrl: true, alt: false, logo: false };
    pub const ALT_SHIFT: Mods = Mods { shift: true, ctrl: false, alt: true, logo: false };
    pub const CTRL_ALT: Mods = Mods { shift: false, ctrl: true, alt: true, logo: false };
    pub fn any(&self) -> bool { self.shift || self.ctrl || self.alt || self.logo }
    /// "Ctrl+Shift+" style prefix.
    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl { s += "Ctrl+" } if self.alt { s += "Alt+" } if self.shift { s += "Shift+" } if self.logo { s += "Meta+" }
        s
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Enter, Escape, Backspace, Delete, Tab, Up, Down, Left, Right, Home, End, PageUp, PageDown,
    Insert, Space, Menu, F(u8),
    /// A printable key, lower-case for letters (independent of Shift).
    Char(char),
    /// Keypad + - * /
    NumPlus, NumMinus, NumMul, NumDiv, NumEnter,
}

impl Key {
    pub fn name(&self) -> String {
        match self {
            Key::Enter => "Enter".into(), Key::Escape => "Esc".into(), Key::Backspace => "Backspace".into(),
            Key::Delete => "Del".into(), Key::Tab => "Tab".into(), Key::Up => "Up".into(), Key::Down => "Down".into(),
            Key::Left => "Left".into(), Key::Right => "Right".into(), Key::Home => "Home".into(), Key::End => "End".into(),
            Key::PageUp => "PgUp".into(), Key::PageDown => "PgDown".into(), Key::Insert => "Ins".into(),
            Key::Space => "Space".into(), Key::Menu => "Menu".into(), Key::F(n) => format!("F{n}"),
            Key::Char(c) => c.to_uppercase().to_string(), Key::NumPlus => "Num+".into(), Key::NumMinus => "Num-".into(),
            Key::NumMul => "Num*".into(), Key::NumDiv => "Num/".into(), Key::NumEnter => "NumEnter".into(),
        }
    }
    /// Parse names produced by [`Key::name`] (case-insensitive).
    pub fn parse(s: &str) -> Option<Key> {
        let l = s.to_lowercase();
        Some(match l.as_str() {
            "enter" | "return" => Key::Enter, "esc" | "escape" => Key::Escape, "backspace" => Key::Backspace,
            "del" | "delete" => Key::Delete, "tab" => Key::Tab, "up" => Key::Up, "down" => Key::Down, "left" => Key::Left,
            "right" => Key::Right, "home" => Key::Home, "end" => Key::End, "pgup" | "pageup" => Key::PageUp,
            "pgdown" | "pagedown" => Key::PageDown, "ins" | "insert" => Key::Insert, "space" => Key::Space,
            "menu" => Key::Menu, "num+" => Key::NumPlus, "num-" => Key::NumMinus, "num*" => Key::NumMul, "num/" => Key::NumDiv,
            "numenter" => Key::NumEnter,
            _ if l.starts_with('f') && l.len() > 1 && l[1..].parse::<u8>().is_ok() => Key::F(l[1..].parse().ok()?),
            _ if l.chars().count() == 1 => Key::Char(l.chars().next()?),
            _ => return None,
        })
    }
}

/// A key combination like Ctrl+Shift+T; parses from / prints to "Ctrl+Shift+T".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut { pub mods: Mods, pub key: Key }

impl Shortcut {
    pub const fn new(mods: Mods, key: Key) -> Self { Self { mods, key } }
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.is_empty() { return None; }
        let mut mods = Mods::NONE;
        let parts: Vec<&str> = if s == "+" { vec![s] } else if s.to_lowercase().ends_with("num+") { let mut v: Vec<&str> = s[..s.len() - 4].split('+').filter(|p| !p.is_empty()).collect(); v.push(&s[s.len() - 4..]); v } else if s.ends_with("++") { let mut v: Vec<&str> = s[..s.len() - 2].split('+').collect(); v.push("+"); v } else { s.split('+').collect() };
        let (last, rest) = parts.split_last()?;
        for p in rest {
            match p.to_lowercase().as_str() { "ctrl" => mods.ctrl = true, "alt" => mods.alt = true, "shift" => mods.shift = true,
                "meta" | "super" => mods.logo = true, _ => return None }
        }
        Some(Self { mods, key: Key::parse(last)? })
    }
    pub fn label(&self) -> String { format!("{}{}", self.mods.label(), self.key.name()) }
}

#[derive(Clone, Debug)]
pub struct KeyPress { pub key: Key, pub mods: Mods, pub repeat: bool, pub(crate) used: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button { Left, Right, Middle }

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub mouse: Option<(f32, f32)>,
    pub pressed: Vec<(Button, bool)>,   // (button, double click)
    pub released: Vec<Button>,
    pub down: [bool; 3],
    pub wheel: (f32, f32),
    pub keys: Vec<KeyPress>,
    pub text: String,
    pub mods: Mods,
    pub dropped: Vec<PathBuf>,
    pub hovered_files: bool,
    pub focused: bool,
    /// Enter was pressed in a text field (or passed on with [`crate::Ui::submit`]): the default button of the dialog on the same layer reacts.
    pub(crate) submitted: Option<u8>,
    /// Pointer moves that arrived after a button press/release in the same batch: applied next frame,
    /// so the press is handled where it happened, not where the pointer went afterwards.
    pub(crate) mouse_after: Option<(f32, f32)>,
}

impl Input {
    pub(crate) fn clear_frame(&mut self) {
        self.submitted = None; self.pressed.clear(); self.released.clear(); self.wheel = (0.0, 0.0); self.keys.clear(); self.text.clear(); self.dropped.clear();
        if let Some(m) = self.mouse_after.take() { self.mouse = Some(m); }
    }
    /// Keys, text or mouse buttons that no frame has handled yet.
    pub(crate) fn has_events(&self) -> bool { !self.keys.is_empty() || !self.text.is_empty() || !self.pressed.is_empty() || !self.released.is_empty() }
    pub fn is_pressed(&self, b: Button) -> bool { self.pressed.iter().any(|p| p.0 == b) }
    pub fn is_double(&self) -> bool { self.pressed.iter().any(|p| p.0 == Button::Left && p.1) }
    pub fn is_released(&self, b: Button) -> bool { self.released.contains(&b) }
    pub fn is_down(&self, b: Button) -> bool { self.down[b as usize] }
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;
    #[test]
    fn plus_keys_can_be_read() {
        for (s, ctrl, key) in [("+", false, Key::Char('+')), ("Num+", false, Key::NumPlus), ("Ctrl+Num+", true, Key::NumPlus), ("Ctrl++", true, Key::Char('+')), ("Ctrl+A", true, Key::Char('a'))] {
            assert_eq!(Shortcut::parse(s), Some(Shortcut { mods: Mods { ctrl, ..Mods::NONE }, key }), "{s}");
        }
    }
}
