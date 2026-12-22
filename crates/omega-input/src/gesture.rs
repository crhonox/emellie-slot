use crate::{Btn, Millis, RawEvent};

/// SELECT let go within this, nothing pressed meanwhile, was tapped.
pub const SELECT_TAP_MS: Millis = 600;
pub const MENU_TAP_MS: Millis = 250;
pub const MENU_DOUBLE_TAP_MS: Millis = 350;
pub const FF_DOUBLE_TAP_MS: Millis = 250;
pub const MUTE_CHORD_MS: Millis = 200;
pub const POWER_HOLD_MS: Millis = 1000;

pub const VOLUME_REPEAT_DELAY_MS: Millis = 400;
pub const VOLUME_REPEAT_MS: Millis = 120;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Action {
    GbaDown(Btn),
    GbaUp(Btn),
    ShelfLeft,
    ShelfRight,
    Insert,
    /// MENU + START: out of the game.
    Eject,
    Polaroids,
    SaveState,
    LoadState,
    FfStart,
    FfStop,
    BrightnessUp,
    BrightnessDown,
    /// MENU + Right and Left: more or less sunlight on a solar sensor cartridge (Boktai).
    SunlightUp,
    SunlightDown,
    VolumeUp,
    VolumeDown,
    QuickMenu,
    /// SELECT pressed and let go on its own, soon and with nothing pressed meanwhile. It comes
    /// after the `GbaDown(Select)` and `GbaUp(Select)` the game is handed all the same.
    SelectTap,
    /// MENU + SELECT: the link screen, or the DISC screen.
    GameMenu,
    MuteToggle,
    ColourCorrectionToggle,
    /// The picture kept in Screenshots/, on every system; no chord takes it any more.
    Screenshot,
    PowerPress,
    PowerTap,
    PowerHold,
    PowerOff,
    LidClose,
    LidOpen,
}

/// What the buttons the systems disagree about do for the game being played. The handhelds'
/// layout is the default: R2 fast-forwards (pressed twice quickly, it keeps going), L2 does
/// nothing, and MENU+Y toggles the colour correction. A game with L2 and R2 of its own, as the
/// PlayStation's have, is handed them, and fast forward moves to MENU+R2: the same hold, and
/// the same double press, with MENU held. A game can be handed L2 alone, R2 still fast
/// forward. L2 always reaches the pad here: whether the game is handed it is the pad's to say.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Keys {
    /// L2 and R2 are the game's, and fast forward is MENU+R2.
    pub game_l2_r2: bool,
    /// L2 is the game's, though R2 need not be.
    pub game_l2: bool,
    /// MENU+Y toggles the colour correction. Off, a Y under MENU is the game's.
    pub colour: bool,
}

impl Keys {
    /// The handhelds': R2 fast-forwards and MENU+Y is the colour correction.
    pub const HANDHELD: Keys = Keys {
        game_l2_r2: false,
        game_l2: false,
        colour: true,
    };
}

impl Default for Keys {
    fn default() -> Self {
        Keys::HANDHELD
    }
}

#[derive(Default)]
pub struct Gestures {
    keys: Keys,
    /// When SELECT went down, while it may still turn out a tap.
    select_down_at: Option<Millis>,
    chord_held: u16,
    menu_down_at: Option<Millis>,
    menu_chorded: bool,
    menu_last_tap: Option<Millis>,
    power_down_at: Option<Millis>,
    power_hold_fired: bool,
    vol_up_at: Option<Millis>,
    vol_down_at: Option<Millis>,
    vol_up_ramp: Option<Millis>,
    vol_down_ramp: Option<Millis>,
    mute_fired: bool,
    ff_on: bool,
    ff_latched: bool,
    ff_latching_press: bool,
    r2_last_release: Option<Millis>,
}

fn ramp_due(down: Option<Millis>, last: Option<Millis>, now: Millis) -> bool {
    let Some(down) = down else {
        return false;
    };
    if now.saturating_sub(down) < VOLUME_REPEAT_DELAY_MS {
        return false;
    }
    last.is_none_or(|l| now.saturating_sub(l) >= VOLUME_REPEAT_MS)
}

impl Gestures {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ff_latched(&self) -> bool {
        self.ff_latched
    }

    /// What the buttons do from now on, for the game being played. A change lets go of a fast
    /// forward under way, and of a shoulder's chord still held, so nothing is left running under
    /// buttons that now mean something else.
    pub fn set_keys(&mut self, keys: Keys) -> Vec<Action> {
        if self.keys == keys {
            return Vec::new();
        }
        self.keys = keys;
        let out = self.ff_clear();
        self.r2_last_release = None;
        self.chord_held &= !R2_CHORD;
        out
    }

    pub fn keys(&self) -> Keys {
        self.keys
    }

    pub fn drop_ff_latch(&mut self) -> Vec<Action> {
        if !self.ff_latched {
            return Vec::new();
        }
        self.ff_clear()
    }

    pub fn feed(&mut self, ev: RawEvent, now: Millis) -> Vec<Action> {
        match ev {
            RawEvent::Down(b) => self.down(b, now),
            RawEvent::Up(b) => self.up(b, now),
        }
    }

    pub fn tick(&mut self, now: Millis) -> Vec<Action> {
        let mut out = Vec::new();
        if let Some(d) = self.power_down_at {
            if !self.power_hold_fired && now.saturating_sub(d) >= POWER_HOLD_MS {
                self.power_hold_fired = true;
                out.push(Action::PowerHold);
            }
        }
        if !self.mute_fired {
            if ramp_due(self.vol_up_at, self.vol_up_ramp, now) {
                self.vol_up_ramp = Some(now);
                out.push(Action::VolumeUp);
            }
            if ramp_due(self.vol_down_at, self.vol_down_ramp, now) {
                self.vol_down_ramp = Some(now);
                out.push(Action::VolumeDown);
            }
        }
        out
    }

    fn down(&mut self, b: Btn, now: Millis) -> Vec<Action> {
        match b {
            Btn::Menu => self.menu_down(now),
            Btn::Power => {
                self.power_down_at = Some(now);
                self.power_hold_fired = false;
                vec![Action::PowerPress]
            }
            Btn::Lid => vec![Action::LidClose],
            Btn::VolUp | Btn::VolDown => self.volume_press(b, now),
            Btn::R2 if !self.keys.game_l2_r2 => self.ff_down(now),
            _ => {
                if let (true, Some((bit, action))) = (self.menu_down_at.is_some(), self.chord(b)) {
                    self.menu_chorded = true;
                    self.select_down_at = None;
                    self.chord_held |= bit;
                    return match action {
                        Action::FfStart => self.ff_down(now),
                        action => vec![action],
                    };
                }
                self.select_down_at = (b == Btn::Select).then_some(now);
                vec![Action::GbaDown(b)]
            }
        }
    }

    fn up(&mut self, b: Btn, now: Millis) -> Vec<Action> {
        match b {
            Btn::Menu => self.menu_up(now),
            Btn::Power => self.power_up(),
            Btn::Lid => vec![Action::LidOpen],
            Btn::VolUp | Btn::VolDown => self.volume_release(b),
            Btn::R2 if !self.keys.game_l2_r2 => self.ff_up(now),
            _ => {
                if let Some((bit, action)) = self.chord(b) {
                    if self.chord_held & bit != 0 {
                        self.chord_held &= !bit;
                        return match action {
                            Action::FfStart => self.ff_up(now),
                            _ => Vec::new(),
                        };
                    }
                }
                let mut out = vec![Action::GbaUp(b)];
                if b == Btn::Select {
                    let down = self.select_down_at.take();
                    if down.is_some_and(|d| now.saturating_sub(d) < SELECT_TAP_MS) {
                        out.push(Action::SelectTap);
                    }
                }
                out
            }
        }
    }

    /// What `b` does under MENU, and the bit its chord holds while it is down: most are a
    /// press, and R2, where it is the game's, a hold that fast-forwards until it is let go.
    fn chord(&self, b: Btn) -> Option<(u16, Action)> {
        Some(match b {
            Btn::Up => (1, Action::BrightnessUp),
            Btn::Down => (2, Action::BrightnessDown),
            Btn::Left => (4, Action::SunlightDown),
            Btn::Right => (8, Action::SunlightUp),
            Btn::Select => (16, Action::GameMenu),
            Btn::Start => (32, Action::Eject),
            Btn::Y if self.keys.colour => (64, Action::ColourCorrectionToggle),
            Btn::R2 if self.keys.game_l2_r2 => (R2_CHORD, Action::FfStart),
            _ => return None,
        })
    }

    fn menu_down(&mut self, now: Millis) -> Vec<Action> {
        self.select_down_at = None;
        self.menu_chorded = false;
        if let Some(tap) = self.menu_last_tap {
            if now.saturating_sub(tap) <= MENU_DOUBLE_TAP_MS {
                self.menu_last_tap = None;
                self.menu_down_at = None;
                return vec![Action::Polaroids];
            }
        }
        self.menu_down_at = Some(now);
        Vec::new()
    }

    fn menu_up(&mut self, now: Millis) -> Vec<Action> {
        let Some(d) = self.menu_down_at.take() else {
            return Vec::new();
        };
        let chorded = std::mem::take(&mut self.menu_chorded);
        let tapped = !chorded && now.saturating_sub(d) < MENU_TAP_MS;
        self.menu_last_tap = tapped.then_some(now);
        match tapped {
            true => vec![Action::QuickMenu],
            false => Vec::new(),
        }
    }

    fn power_up(&mut self) -> Vec<Action> {
        let held = self.power_hold_fired;
        self.power_down_at = None;
        self.power_hold_fired = false;
        vec![if held {
            Action::PowerOff
        } else {
            Action::PowerTap
        }]
    }

    fn volume_press(&mut self, b: Btn, now: Millis) -> Vec<Action> {
        let (mine, other, action) = match b {
            Btn::VolUp => (&mut self.vol_up_at, self.vol_down_at, Action::VolumeUp),
            _ => (&mut self.vol_down_at, self.vol_up_at, Action::VolumeDown),
        };
        *mine = Some(now);
        match b {
            Btn::VolUp => self.vol_up_ramp = None,
            _ => self.vol_down_ramp = None,
        }
        let mut out = vec![action];
        let paired = other.is_some_and(|t| now.abs_diff(t) <= MUTE_CHORD_MS);
        if paired && !self.mute_fired {
            self.mute_fired = true;
            out.push(Action::MuteToggle);
        }
        out
    }

    fn volume_release(&mut self, b: Btn) -> Vec<Action> {
        match b {
            Btn::VolUp => (self.vol_up_at, self.vol_up_ramp) = (None, None),
            _ => (self.vol_down_at, self.vol_down_ramp) = (None, None),
        }
        if self.vol_up_at.is_none() && self.vol_down_at.is_none() {
            self.mute_fired = false;
        }
        Vec::new()
    }

    fn ff_down(&mut self, now: Millis) -> Vec<Action> {
        if self.ff_latched {
            self.ff_latching_press = false;
        } else {
            let double = self
                .r2_last_release
                .is_some_and(|rel| now.saturating_sub(rel) <= FF_DOUBLE_TAP_MS);
            self.ff_latched = double;
            self.ff_latching_press = double;
        }
        if self.ff_on {
            return Vec::new();
        }
        self.ff_on = true;
        vec![Action::FfStart]
    }

    fn ff_up(&mut self, now: Millis) -> Vec<Action> {
        self.r2_last_release = Some(now);
        if self.ff_latching_press {
            self.ff_latching_press = false;
            return Vec::new();
        }
        self.ff_clear()
    }

    fn ff_clear(&mut self) -> Vec<Action> {
        self.ff_latched = false;
        self.ff_latching_press = false;
        if !self.ff_on {
            return Vec::new();
        }
        self.ff_on = false;
        vec![Action::FfStop]
    }
}

/// The chord bit of MENU+R2, held for as long as the shoulder is.
const R2_CHORD: u16 = 256;
