use omega_input::{Action, Btn, Keys};
use omega_retro::ButtonMask;

/// The buttons held for the game, as the core reads them.
#[derive(Default)]
pub struct Pad {
    mask: u16,
    /// L2 is the game's, as the PlayStation's and the Mega Drive's is: only then does it reach
    /// its pad.
    l2: bool,
    /// R2 is the game's, as the PlayStation's is.
    r2: bool,
}

impl Pad {
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::GbaDown(b) => {
                if let Some(bit) = self.bit(b) {
                    self.mask |= bit;
                }
            }
            Action::GbaUp(b) => {
                if let Some(bit) = self.bit(b) {
                    self.mask &= !bit;
                }
            }
            _ => {}
        }
    }

    /// What the buttons do for the game being played: where L2 or R2 stops being the game's,
    /// it is let go if held.
    pub fn set_keys(&mut self, keys: Keys) {
        self.l2 = keys.game_l2_r2 || keys.game_l2;
        self.r2 = keys.game_l2_r2;
        if !self.l2 {
            self.mask &= !ButtonMask::L2;
        }
        if !self.r2 {
            self.mask &= !ButtonMask::R2;
        }
    }

    pub fn mask(&self) -> ButtonMask {
        ButtonMask(self.mask)
    }

    pub fn clear(&mut self) {
        self.mask = 0;
    }

    fn bit(&self, btn: Btn) -> Option<u16> {
        Some(match btn {
            Btn::Up => ButtonMask::UP,
            Btn::Down => ButtonMask::DOWN,
            Btn::Left => ButtonMask::LEFT,
            Btn::Right => ButtonMask::RIGHT,
            Btn::A => ButtonMask::A,
            Btn::B => ButtonMask::B,
            Btn::X => ButtonMask::X,
            Btn::Y => ButtonMask::Y,
            Btn::L1 => ButtonMask::L,
            Btn::R1 => ButtonMask::R,
            Btn::L2 if self.l2 => ButtonMask::L2,
            Btn::R2 if self.r2 => ButtonMask::R2,
            Btn::Start => ButtonMask::START,
            Btn::Select => ButtonMask::SELECT,
            _ => return None,
        })
    }
}
