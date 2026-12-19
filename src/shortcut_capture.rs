use crate::hotkey::Hotkey;

pub const HINT_READY: &str = "请直接按住新组合键，例如按住 Alt 再按 Q，松开完成。\r\n支持 Ctrl / Alt / Shift + 字母、数字、空格或 F1–F11；按 Esc 可取消本轮。";
pub const HINT_HOLDING: &str = "正在录制…松开所有键后完成；按 Esc 取消本轮。";
pub const HINT_LOCKED: &str = "组合已锁定，松开所有键后完成；按 Esc 取消本轮。";
pub const HINT_DONE: &str = "已记录，点「保存」或按 Enter 生效；再按任意键可重录，Esc 可取消本轮。";
pub const HINT_CANCELLED: &str =
    "已取消本轮，已恢复原快捷键；按住新组合键可重新录制，再按 Esc 可关闭窗口。";
pub const HINT_INVALID: &str =
    "还没有形成合法组合：请按住至少一个 Ctrl / Alt / Shift 再加一个主键。";
pub const HINT_UNSUPPORTED: &str =
    "这个键不能用作快捷键。支持 Ctrl / Alt / Shift + 字母、数字、空格或 F1–F11。";
pub const HINT_FOCUS_LOST: &str = "录制已取消，请重新按住组合键。";
pub const HINT_RELEASE_FIRST: &str = "请先松开按键完成录制，再点「保存」或按 Enter。";

const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Holding,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyKind {
    Modifier(u8),
    Main(u16),
    Unsupported,
}

pub struct ShortcutCapture {
    baseline: Hotkey,
    text: String,
    hint: &'static str,
    phase: Phase,
    held: Vec<u16>,
    last_main: Option<u16>,
    candidate: Option<Hotkey>,
    ignore_until_release: bool,
}

impl ShortcutCapture {
    pub fn new(baseline: Hotkey) -> Self {
        Self {
            baseline,
            text: baseline.display(),
            hint: HINT_READY,
            phase: Phase::Ready,
            held: Vec::new(),
            last_main: None,
            candidate: None,
            ignore_until_release: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn hint(&self) -> &'static str {
        self.hint
    }

    #[cfg(test)]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn has_keys_down(&self) -> bool {
        !self.held.is_empty()
    }

    fn baseline_text(&self) -> String {
        self.baseline.display()
    }

    fn begin_round(&mut self) {
        self.held.clear();
        self.last_main = None;
        self.candidate = None;
        self.ignore_until_release = false;
        self.text.clear();
        self.phase = Phase::Holding;
    }

    fn current_mods(&self) -> u8 {
        let mut mods = 0u8;
        for &vk in &self.held {
            if let KeyKind::Modifier(bit) = classify(vk) {
                mods |= bit;
            }
        }
        mods
    }

    fn current_main(&self) -> Option<u16> {
        self.held.iter().rev().find_map(|&vk| match classify(vk) {
            KeyKind::Main(key) => Some(key),
            _ => None,
        })
    }

    fn partial_text(&self) -> String {
        let mut out = modifiers_text(self.current_mods());
        if let Some(key) = self.current_main() {
            out.push_str(&key_text(key));
        }
        out
    }

    fn update_holding_text(&mut self) {
        self.text = match self.candidate {
            Some(candidate) => candidate.display(),
            None => self.partial_text(),
        };
        self.hint = if self.candidate.is_some() {
            HINT_LOCKED
        } else {
            HINT_HOLDING
        };
    }

    pub fn on_key_down(&mut self, vk: u16) {
        if self.ignore_until_release {
            self.hint = HINT_CANCELLED;
            return;
        }
        let kind = classify(vk);
        if kind == KeyKind::Unsupported {
            self.hint = HINT_UNSUPPORTED;
            return;
        }
        let mods_before = self.current_mods();
        if let KeyKind::Main(key) = kind {
            // Windows reserves Alt+F4 (even with extra modifiers); Hotkey::parse
            // rejects it for the same reason. Do not add F4 as a modifier combo.
            if mods_before & Hotkey::ALT != 0 && key == 0x73 {
                if self.phase != Phase::Holding {
                    self.begin_round();
                }
                self.hint = HINT_UNSUPPORTED;
                return;
            }
        }
        if self.phase != Phase::Holding {
            self.begin_round();
        }
        if self.held.contains(&vk) {
            return;
        }
        self.held.push(vk);
        match kind {
            KeyKind::Main(key) => {
                self.last_main = Some(key);
                let mods = self.current_mods();
                if mods != 0 {
                    self.candidate = Some(Hotkey {
                        modifiers: mods,
                        key,
                    });
                }
            }
            KeyKind::Modifier(_) => {
                if self.candidate.is_none() {
                    let mods = self.current_mods();
                    if mods != 0 {
                        if let Some(key) = self.last_main {
                            self.candidate = Some(Hotkey {
                                modifiers: mods,
                                key,
                            });
                        }
                    }
                }
            }
            KeyKind::Unsupported => unreachable!(),
        }
        self.phase = Phase::Holding;
        self.update_holding_text();
    }

    pub fn on_key_up(&mut self, vk: u16) {
        if !self.held.contains(&vk) {
            return;
        }
        self.held.retain(|&key| key != vk);
        if self.ignore_until_release {
            if self.held.is_empty() {
                self.ignore_until_release = false;
                self.phase = Phase::Ready;
                self.text = self.baseline_text();
                self.hint = HINT_READY;
            }
            return;
        }
        if self.held.is_empty() {
            if let Some(candidate) = self.candidate {
                self.phase = Phase::Done;
                self.text = candidate.display();
                self.hint = HINT_DONE;
            } else {
                self.phase = Phase::Ready;
                self.text.clear();
                self.hint = HINT_INVALID;
            }
            self.last_main = None;
        } else {
            self.update_holding_text();
        }
    }

    /// Esc cancels the current round if anything has changed. Returns true when the
    /// key was consumed; false means the dialog should treat Esc normally (close).
    pub fn on_escape(&mut self) -> bool {
        let changed = self.phase != Phase::Ready || self.text != self.baseline_text();
        if !changed {
            return false;
        }
        self.candidate = None;
        self.last_main = None;
        self.phase = Phase::Ready;
        self.text = self.baseline_text();
        self.ignore_until_release = !self.held.is_empty();
        self.hint = HINT_CANCELLED;
        true
    }

    /// Discard an unfinished round when the edit/window loses focus. A completed
    /// combination is kept. Returns true if the displayed text changed.
    pub fn on_focus_lost(&mut self) -> bool {
        if self.phase == Phase::Done {
            self.held.clear();
            return false;
        }
        let changed = self.text != self.baseline_text()
            || self.phase == Phase::Holding
            || !self.held.is_empty()
            || self.ignore_until_release;
        if !changed {
            return false;
        }
        self.held.clear();
        self.last_main = None;
        self.candidate = None;
        self.ignore_until_release = false;
        self.phase = Phase::Ready;
        self.text = self.baseline_text();
        self.hint = HINT_FOCUS_LOST;
        true
    }

    pub fn note_release_first(&mut self) {
        self.hint = HINT_RELEASE_FIRST;
    }
}

fn classify(vk: u16) -> KeyKind {
    let modifier = match vk {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => Some(Hotkey::CTRL),
        VK_MENU | VK_LMENU | VK_RMENU => Some(Hotkey::ALT),
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Some(Hotkey::SHIFT),
        _ => None,
    };
    if let Some(bit) = modifier {
        return KeyKind::Modifier(bit);
    }
    match vk {
        0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x70..=0x7A => KeyKind::Main(vk),
        _ => KeyKind::Unsupported,
    }
}

fn modifiers_text(mods: u8) -> String {
    let mut out = String::new();
    if mods & Hotkey::CTRL != 0 {
        out.push_str("Ctrl+");
    }
    if mods & Hotkey::ALT != 0 {
        out.push_str("Alt+");
    }
    if mods & Hotkey::SHIFT != 0 {
        out.push_str("Shift+");
    }
    out
}

fn key_text(key: u16) -> String {
    match key {
        0x20 => "Space".to_string(),
        0x30..=0x39 | 0x41..=0x5A => (key as u8 as char).to_string(),
        0x70..=0x7B => format!("F{}", key - 0x6f),
        _ => format!("0x{key:02X}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: u16 = b'Q' as u16;
    const W: u16 = b'W' as u16;
    const H: u16 = b'H' as u16;
    const J: u16 = b'J' as u16;
    const CTRL: u16 = VK_CONTROL;
    const ALT: u16 = VK_MENU;
    const SHIFT: u16 = VK_SHIFT;

    fn base() -> ShortcutCapture {
        ShortcutCapture::new(Hotkey::parse("Alt+Q").unwrap())
    }

    #[test]
    fn hold_alt_then_q_locks_and_release_completes() {
        let mut c = base();
        c.on_key_down(ALT);
        assert_eq!(c.text(), "Alt+");
        assert_eq!(c.phase(), Phase::Holding);
        c.on_key_down(Q);
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.hint(), HINT_LOCKED);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.phase(), Phase::Holding);
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.phase(), Phase::Done);
        assert!(c.hint().contains("已记录"));
    }

    #[test]
    fn modifier_only_or_main_only_clears_after_release() {
        let mut c = base();
        c.on_key_down(ALT);
        assert_eq!(c.text(), "Alt+");
        c.on_key_up(ALT);
        assert_eq!(c.text(), "");
        assert_eq!(c.phase(), Phase::Ready);
        c.on_key_down(Q);
        assert_eq!(c.text(), "Q");
        c.on_key_up(Q);
        assert_eq!(c.text(), "");
        assert_eq!(c.phase(), Phase::Ready);
    }

    #[test]
    fn modifier_combo_without_main_is_invalid() {
        let mut c = base();
        c.on_key_down(CTRL);
        c.on_key_down(ALT);
        assert_eq!(c.text(), "Ctrl+Alt+");
        c.on_key_up(ALT);
        assert_eq!(c.text(), "Ctrl+");
        c.on_key_up(CTRL);
        assert_eq!(c.text(), "");
        assert_eq!(c.phase(), Phase::Ready);
    }

    #[test]
    fn canonical_order_and_last_main_wins() {
        let mut c = base();
        c.on_key_down(SHIFT);
        c.on_key_down(CTRL);
        c.on_key_down(ALT);
        assert_eq!(c.text(), "Ctrl+Alt+Shift+");
        c.on_key_down(H);
        assert_eq!(c.text(), "Ctrl+Alt+Shift+H");
        c.on_key_down(J);
        assert_eq!(c.text(), "Ctrl+Alt+Shift+J");
        c.on_key_up(H);
        assert_eq!(c.text(), "Ctrl+Alt+Shift+J");
        c.on_key_up(J);
        c.on_key_up(SHIFT);
        c.on_key_up(CTRL);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "Ctrl+Alt+Shift+J");
        assert_eq!(c.phase(), Phase::Done);
    }

    #[test]
    fn modifier_after_main_forms_candidate() {
        let mut c = base();
        c.on_key_down(Q);
        assert_eq!(c.text(), "Q");
        c.on_key_down(ALT);
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.phase(), Phase::Done);
        assert_eq!(c.text(), "Alt+Q");
    }

    #[test]
    fn releasing_a_modifier_after_lock_keeps_the_combination() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+Q");
    }

    #[test]
    fn next_supported_key_after_done_starts_a_new_round() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.phase(), Phase::Done);
        c.on_key_down(SHIFT);
        assert_eq!(c.text(), "Shift+");
        assert_eq!(c.phase(), Phase::Holding);
        c.on_key_up(SHIFT);
        assert_eq!(c.text(), "");
    }

    #[test]
    fn escape_cancels_round_then_second_esc_can_close() {
        let mut c = ShortcutCapture::new(Hotkey::parse("Ctrl+J").unwrap());
        assert!(!c.on_escape());
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+Q");
        assert!(c.on_escape());
        assert_eq!(c.text(), "Ctrl+J");
        assert_eq!(c.phase(), Phase::Ready);
        assert!(!c.on_escape());
    }

    #[test]
    fn pressing_a_second_main_key_while_holding_replaces_candidate() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_down(Q);
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_down(W);
        assert_eq!(c.text(), "Alt+W");
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+W");
        c.on_key_up(W);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "Alt+W");
        assert_eq!(c.phase(), Phase::Done);
    }

    #[test]
    fn escape_while_holding_restores_and_waits_for_release() {
        let mut c = base();
        c.on_key_down(ALT);
        assert!(c.on_escape());
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_down(Q);
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_up(ALT);
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_up(Q);
        assert_eq!(c.phase(), Phase::Ready);
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.phase(), Phase::Done);
    }

    #[test]
    fn focus_lost_discards_incomplete_and_keeps_complete() {
        let mut c = base();
        c.on_key_down(ALT);
        assert!(c.on_focus_lost());
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.phase(), Phase::Ready);
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.phase(), Phase::Done);
        let mut d = ShortcutCapture::new(Hotkey::parse("Ctrl+J").unwrap());
        d.on_key_down(ALT);
        d.on_key_down(Q);
        d.on_key_up(ALT);
        d.on_key_up(Q);
        assert!(!d.on_focus_lost());
        assert_eq!(d.text(), "Alt+Q");
    }

    #[test]
    fn unsupported_key_is_ignored_without_breaking_candidate() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_down(0x7B); // F12
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.hint(), HINT_UNSUPPORTED);
        c.on_key_up(0x7B);
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.text(), "Alt+Q");
        assert_eq!(c.phase(), Phase::Done);
    }

    #[test]
    fn repeated_keydown_is_ignored() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_down(Q);
        c.on_key_down(Q);
        assert_eq!(c.text(), "Alt+Q");
        c.on_key_up(ALT);
        c.on_key_up(Q);
        assert_eq!(c.phase(), Phase::Done);
    }

    #[test]
    fn escape_after_invalid_clear_restores_baseline_once() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "");
        assert_eq!(c.hint(), HINT_INVALID);
        assert!(c.on_escape());
        assert_eq!(c.text(), "Alt+Q");
        assert!(!c.on_escape());
    }

    #[test]
    fn escape_after_focus_lost_and_invalid_state_restores() {
        let mut c = base();
        c.on_key_down(ALT);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "");
        assert!(c.on_focus_lost());
        assert_eq!(c.text(), "Alt+Q");
        assert!(!c.on_focus_lost());
    }
    #[test]
    fn space_and_function_keys_work_but_alt_f4_is_reserved() {
        let mut c = base();
        c.on_key_down(CTRL);
        c.on_key_down(0x20);
        assert_eq!(c.text(), "Ctrl+Space");
        c.on_key_up(0x20);
        c.on_key_up(CTRL);
        assert_eq!(c.phase(), Phase::Done);

        c.on_key_down(CTRL);
        c.on_key_down(0x7A);
        assert_eq!(c.text(), "Ctrl+F11");
        c.on_key_up(0x7A);
        c.on_key_up(CTRL);
        assert_eq!(c.phase(), Phase::Done);

        c.on_key_down(ALT);
        c.on_key_down(0x73); // F4
        assert_eq!(c.text(), "Alt+");
        assert_eq!(c.hint(), HINT_UNSUPPORTED);
        c.on_key_up(0x73);
        c.on_key_up(ALT);
        assert_eq!(c.text(), "");
        assert_eq!(c.phase(), Phase::Ready);
    }

    #[test]
    fn ctrl_f4_is_allowed_when_alt_is_not_held() {
        let mut c = base();
        c.on_key_down(CTRL);
        c.on_key_down(0x73);
        assert_eq!(c.text(), "Ctrl+F4");
        c.on_key_up(0x73);
        c.on_key_up(CTRL);
        assert_eq!(c.phase(), Phase::Done);
    }
}
