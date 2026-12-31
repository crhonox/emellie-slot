use gilrs::{Axis, EventType, Gilrs, GilrsBuilder};
use omega_input::{Btn, InputSource, Millis, RawEvent};
use winit::event::WindowEvent;
use winit::keyboard::{KeyCode, PhysicalKey};

use super::keys::key_to_btn;
use super::pad::pad_to_btn;
use super::triggers::{axis_to_trigger, Triggers, PADS};

pub struct HostInput {
    pending: Vec<RawEvent>,
    pad: Option<Gilrs>,
    triggers: Triggers,
    lid_closed: bool,
    held_keys: Vec<Btn>,
}

impl HostInput {
    pub fn new() -> Self {
        HostInput {
            pending: Vec::new(),
            pad: GilrsBuilder::new().add_mappings(PADS).build().ok(),
            triggers: Triggers::default(),
            lid_closed: false,
            held_keys: Vec::new(),
        }
    }

    pub fn on_window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::Focused(false) => self.release_keys(),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                self.key(code, event.state.is_pressed(), event.repeat);
            }
            _ => {}
        }
    }

    fn release_keys(&mut self) {
        for btn in std::mem::take(&mut self.held_keys) {
            self.pending.push(RawEvent::Up(btn));
        }
    }

    pub fn key(&mut self, code: KeyCode, pressed: bool, repeat: bool) {
        if repeat {
            return;
        }
        let Some(btn) = key_to_btn(code) else {
            return;
        };
        if btn == Btn::Lid {
            if pressed {
                self.lid_closed = !self.lid_closed;
                self.pending.push(if self.lid_closed {
                    RawEvent::Down(Btn::Lid)
                } else {
                    RawEvent::Up(Btn::Lid)
                });
            }
            return;
        }
        match pressed {
            true if !self.held_keys.contains(&btn) => self.held_keys.push(btn),
            true => {}
            false => self.held_keys.retain(|b| *b != btn),
        }
        self.push(btn, pressed);
    }

    fn push(&mut self, btn: Btn, pressed: bool) {
        if pressed {
            crate::latency::read();
        }
        self.pending.push(if pressed {
            RawEvent::Down(btn)
        } else {
            RawEvent::Up(btn)
        });
    }

    fn drain_pad(&mut self) {
        let Some(pad) = self.pad.as_mut() else {
            return;
        };
        let mut out = Vec::new();
        while let Some(ev) = pad.next_event() {
            let id = usize::from(ev.id);
            let (button, pressed) = match ev.event {
                EventType::ButtonPressed(b, _) => (b, true),
                EventType::ButtonReleased(b, _) => (b, false),
                // a trigger gilrs has no name for, on a pad that is not in its list
                EventType::AxisChanged(Axis::Unknown, value, code) => {
                    if let Some(btn) = axis_to_trigger(code.into_u32()) {
                        out.extend(self.triggers.axis(id, btn, value));
                    }
                    continue;
                }
                EventType::Disconnected => {
                    out.extend(self.triggers.gone(id));
                    continue;
                }
                _ => continue,
            };
            match pad_to_btn(button) {
                Some(btn @ (Btn::L2 | Btn::R2)) => {
                    out.extend(self.triggers.button(id, btn, pressed));
                }
                Some(btn) if pressed => out.push(RawEvent::Down(btn)),
                Some(btn) => out.push(RawEvent::Up(btn)),
                None => {}
            }
        }
        for ev in out {
            match ev {
                RawEvent::Down(btn) => self.push(btn, true),
                RawEvent::Up(btn) => self.push(btn, false),
            }
        }
    }
}

impl Default for HostInput {
    fn default() -> Self {
        HostInput::new()
    }
}

impl InputSource for HostInput {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.drain_pad();
        std::mem::take(&mut self.pending)
    }
}
