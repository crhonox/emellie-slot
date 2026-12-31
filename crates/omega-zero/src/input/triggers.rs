//! L2 and R2 of a pad on a PC, from wherever the pad sends them: a button of their own, or an
//! analog trigger on an axis gilrs has no name for. One pad may send both at once for the same
//! trigger, which is still one press.

use omega_input::{Btn, RawEvent};

/// How far a trigger is pulled, from 0 to 1, before it is pressed, and how far back it has to
/// come to be let go: gilrs's own lines for the triggers it knows.
const PULLED: f32 = 0.75;
const LET_GO: f32 = 0.65;

/// The kernel's EV_ABS axes GAS and BRAKE, as gilrs numbers them: the type, then the code.
const ABS_GAS: u32 = 0x3_0009;
const ABS_BRAKE: u32 = 0x3_000a;

/// Pads missing from gilrs's list, as SDL mappings, one a line. The EasySMX M15 on Bluetooth
/// says it is an Xbox One controller, of a version no Xbox controller has.
pub const PADS: &str = "050000005e040000fd0200001b010000,EasySMX M15,\
a:b0,b:b1,x:b3,y:b4,back:b10,start:b11,guide:b12,leftshoulder:b6,rightshoulder:b7,\
leftstick:b13,rightstick:b14,lefttrigger:a5,righttrigger:a4,leftx:a0,lefty:a1,rightx:a2,\
righty:a3,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,platform:Linux,";

/// The trigger on axis `code`, where gilrs has no name for the axis.
pub fn axis_to_trigger(code: u32) -> Option<Btn> {
    match code {
        ABS_GAS => Some(Btn::R2),
        ABS_BRAKE => Some(Btn::L2),
        _ => None,
    }
}

/// What holds a trigger: pad `pad`'s `btn`, by its axis or by its button.
#[derive(Copy, Clone, PartialEq, Eq)]
struct Hold {
    pad: usize,
    btn: Btn,
    axis: bool,
}

/// The triggers held, on every pad.
#[derive(Default)]
pub struct Triggers {
    held: Vec<Hold>,
}

impl Triggers {
    /// Pad `pad`'s `btn` pressed or let go as a button.
    pub fn button(&mut self, pad: usize, btn: Btn, pressed: bool) -> Option<RawEvent> {
        let axis = false;
        self.hold(Hold { pad, btn, axis }, pressed)
    }

    /// Pad `pad`'s `btn` at `value` on its axis, from -1 let go to 1 pulled all the way.
    pub fn axis(&mut self, pad: usize, btn: Btn, value: f32) -> Option<RawEvent> {
        let axis = true;
        let hold = Hold { pad, btn, axis };
        let line = match self.held.contains(&hold) {
            true => LET_GO,
            false => PULLED,
        };
        self.hold(hold, (value + 1.0) / 2.0 >= line)
    }

    /// Pad `pad` gone: what it held is let go.
    pub fn gone(&mut self, pad: usize) -> Vec<RawEvent> {
        let holds: Vec<Hold> = self.held.iter().copied().filter(|h| h.pad == pad).collect();
        holds
            .into_iter()
            .filter_map(|h| self.hold(h, false))
            .collect()
    }

    fn hold(&mut self, hold: Hold, pressed: bool) -> Option<RawEvent> {
        let was = self.is_held(hold.btn);
        self.held.retain(|h| *h != hold);
        if pressed {
            self.held.push(hold);
        }
        match (was, self.is_held(hold.btn)) {
            (false, true) => Some(RawEvent::Down(hold.btn)),
            (true, false) => Some(RawEvent::Up(hold.btn)),
            _ => None,
        }
    }

    fn is_held(&self, btn: Btn) -> bool {
        self.held.iter().any(|h| h.btn == btn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gas_is_r2_and_brake_is_l2() {
        assert_eq!(axis_to_trigger(0x3_0009), Some(Btn::R2));
        assert_eq!(axis_to_trigger(0x3_000a), Some(Btn::L2));
        // Z and RZ may be the right stick
        assert_eq!(axis_to_trigger(0x3_0002), None);
        assert_eq!(axis_to_trigger(0x3_0005), None);
    }

    #[test]
    fn a_trigger_is_pressed_far_down_and_does_not_flicker_at_the_line() {
        let mut t = Triggers::default();
        assert_eq!(t.axis(0, Btn::R2, 0.0), None);
        assert_eq!(t.axis(0, Btn::R2, 0.6), Some(RawEvent::Down(Btn::R2)));
        assert_eq!(t.axis(0, Btn::R2, 0.4), None);
        assert_eq!(t.axis(0, Btn::R2, 1.0), None);
        assert_eq!(t.axis(0, Btn::R2, 0.2), Some(RawEvent::Up(Btn::R2)));
        assert_eq!(t.axis(0, Btn::R2, -1.0), None);
    }

    #[test]
    fn a_trigger_sent_as_axis_and_button_is_one_press() {
        let mut t = Triggers::default();
        assert_eq!(t.button(0, Btn::R2, true), Some(RawEvent::Down(Btn::R2)));
        assert_eq!(t.axis(0, Btn::R2, 1.0), None);
        assert_eq!(t.button(0, Btn::R2, false), None);
        assert_eq!(t.axis(0, Btn::R2, -1.0), Some(RawEvent::Up(Btn::R2)));
    }

    #[test]
    fn a_pad_gone_lets_go_of_its_triggers_alone() {
        let mut t = Triggers::default();
        t.axis(0, Btn::R2, 1.0);
        t.axis(1, Btn::L2, 1.0);
        assert_eq!(t.gone(0), [RawEvent::Up(Btn::R2)]);
        assert_eq!(t.gone(1), [RawEvent::Up(Btn::L2)]);
        assert_eq!(t.gone(1), []);
    }
}
