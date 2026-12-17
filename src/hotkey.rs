#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u8,
    pub key: u16,
}

impl Hotkey {
    pub const ALT: u8 = 1;
    pub const CTRL: u8 = 2;
    pub const SHIFT: u8 = 4;

    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(['+', '＋']).map(str::trim);
        let key_part = parts.next_back()?.to_ascii_uppercase();
        let key = match key_part.as_bytes() {
            [key @ (b'A'..=b'Z' | b'0'..=b'9')] => u16::from(*key),
            _ if matches!(key_part.as_str(), "SPACE" | "空格") => 0x20,
            _ => {
                let num = key_part.strip_prefix('F')?.parse::<u16>().ok()?;
                if !(1..=12).contains(&num) {
                    return None;
                }
                0x6f + num
            }
        };
        let mut modifiers = 0u8;
        for part in parts {
            let modifier = match part.to_ascii_lowercase().as_str() {
                "alt" => Self::ALT,
                "ctrl" | "control" => Self::CTRL,
                "shift" => Self::SHIFT,
                _ => return None,
            };
            if modifiers & modifier != 0 {
                return None;
            }
            modifiers |= modifier;
        }
        // 和宿主一致：至少一个修饰键；Alt+F4 由 Windows 保留；F12 由调试器保留。
        if modifiers == 0 || (modifiers & Self::ALT != 0 && key == 0x73) || key == 0x7b {
            return None;
        }
        Some(Self { modifiers, key })
    }

    pub fn display(&self) -> String {
        let mut out = String::new();
        if self.modifiers & Self::CTRL != 0 {
            out.push_str("Ctrl+");
        }
        if self.modifiers & Self::ALT != 0 {
            out.push_str("Alt+");
        }
        if self.modifiers & Self::SHIFT != 0 {
            out.push_str("Shift+");
        }
        match self.key {
            0x20 => out.push_str("Space"),
            0x30..=0x39 | 0x41..=0x5A => out.push(self.key as u8 as char),
            0x70..=0x7B => out.push_str(&format!("F{}", self.key - 0x6f)),
            _ => out.push_str(&format!("0x{:02X}", self.key)),
        }
        out
    }

    pub fn register_modifiers(&self) -> u32 {
        u32::from(self.modifiers) | 0x4000 // MOD_NOREPEAT
    }

    pub fn vk(&self) -> u32 {
        u32::from(self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_roundtrips() {
        let h = Hotkey::parse("Ctrl+Alt+H").unwrap();
        assert_eq!(h.display(), "Ctrl+Alt+H");
        assert_eq!(Hotkey::parse(&h.display()), Some(h));
        assert_eq!(h.register_modifiers(), 0x4000 | 3);
        assert_eq!(h.vk(), b'H' as u32);
    }

    #[test]
    fn accepts_reordered_and_fullwidth_syntax() {
        let h = Hotkey::parse(" shift ＋ ctrl + f9 ");
        assert_eq!(h.unwrap().display(), "Ctrl+Shift+F9");
        assert!(Hotkey::parse("Ctrl+Alt+空格").is_some());
        assert!(Hotkey::parse("Ctrl+Alt+Space").is_some());
    }

    #[test]
    fn rejects_invalid_or_reserved_combinations() {
        for value in [
            "",
            "H",
            "Ctrl+",
            "Ctrl+Alt+H+J",
            "Win+H",
            "Ctrl+Alt+F12",
            "Alt+F4",
            "Ctrl+Alt+Tab",
            "Ctrl+Alt+Ctrl+H",
            "Ctrl+Alt+??",
        ] {
            assert!(Hotkey::parse(value).is_none(), "{value}");
        }
    }
}
