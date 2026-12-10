//! The clock: asked for at first boot, and opened from Settings' Date & Time.
//!
//! Both are the one lone panel, as flow.html's `#screen=datetime`: DATE & TIME, holding the
//! picker's line in the middle of its well with the field under the cursor underlined. The
//! bottom bar says what A and B do.
//!
//! Under the line stands the Blue Light Filter's row, which warms the screen from 18:00 to
//! 06:00 (`App::blue_light_step`): Right past the zone lights it, Up or Down switch it (saved
//! there and then, A or not), Left goes back to the zone.

use omega_input::{Action, Btn};
use omega_ui::kit::palette::Palette;
use omega_ui::kit::panel::panel_face;
use omega_ui::kit::pixel::LINE;
use omega_ui::kit::row::{panel_height, row_face, row_rect, Row, ROW_H};
use omega_ui::{ClockPicker, Draw, Field, QuickValue, SettingsRow, UndoFace};

use crate::app::{App, Phase};
use crate::nav::Dir;
use crate::screens::lone::{over, Lone};

/// How wide the panel is, in art pixels: flow.css's .datetime-panel.
pub const WIDTH: u32 = 240;

/// The panel's title.
pub const TITLE: &str = "DATE & TIME";

/// Where the line stands in the well: 6 under its top, and 10 clear under the line, where the
/// underline is, so its capitals have as much room above as the underline has below.
pub const LINE_TOP: u32 = 6;
const LINE_BELOW: u32 = 10;

/// The filter row's name.
pub const FILTER_LABEL: &str = "Blue Light Filter";

/// The blue light filter's row under the line: whether the filter is on, and whether the
/// cursor is on the row rather than on a field of the line.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FilterRow {
    pub on: bool,
    pub lit: bool,
}

/// The Date & Time panel holding `picker` and the filter's row, in `pal`.
pub fn clock_face(picker: &ClockPicker, filter: FilterRow, pal: &Palette) -> UndoFace {
    let above = LINE_TOP + LINE + LINE_BELOW;
    let content = above + ROW_H;
    let mut panel = panel_face(WIDTH, panel_height(content), TITLE, true, pal);
    let [x, y, w, _] = panel.well;
    let value = if filter.on {
        QuickValue::On
    } else {
        QuickValue::Off
    };
    let [rx, ry, rw, _] = row_rect(panel.well, 0);
    let row = Row {
        label: FILTER_LABEL,
        value: Some(value.text()),
        lit: filter.lit,
        ..Row::default()
    };
    over(&mut panel.face, &row_face(rw, &row, pal), rx, ry + above);
    let line = picker.face_underlined(pal, !filter.lit);
    // across the well's middle by its letters, rounded down to a whole pixel
    over(
        &mut panel.face,
        &line,
        x + w.saturating_sub(line.w) / 2,
        y + LINE_TOP,
    );
    panel.face
}

impl App {
    pub(crate) fn clock_input(&mut self, action: Action) {
        let Phase::SetClock {
            picker,
            from_menu,
            on_filter,
            ..
        } = &mut self.phase
        else {
            return;
        };
        let from_menu = *from_menu;
        match action {
            Action::GbaDown(Btn::A) | Action::Insert => return self.confirm_clock(),
            Action::GbaDown(Btn::B) if from_menu => {
                return self.go(
                    Phase::Settings {
                        row: SettingsRow::DateTime,
                    },
                    Dir::Back,
                )
            }
            _ => {}
        }
        let left = matches!(action, Action::GbaDown(Btn::Left) | Action::ShelfLeft);
        let right = matches!(action, Action::GbaDown(Btn::Right) | Action::ShelfRight);
        if *on_filter {
            match action {
                _ if left => *on_filter = false,
                Action::GbaDown(Btn::Up | Btn::Down) => {
                    self.state.blue_filter = !self.state.blue_filter;
                    self.persist();
                }
                _ => {}
            }
            return;
        }
        match action {
            _ if right && picker.cursor() == Field::Offset => *on_filter = true,
            _ if left => picker.left(),
            _ if right => picker.right(),
            Action::GbaDown(Btn::Up) => picker.up(),
            Action::GbaDown(Btn::Down) => picker.down(),
            _ => {}
        }
    }

    /// The filter's row as the Date & Time panel shows it now.
    pub fn clock_filter_row(&self) -> FilterRow {
        FilterRow {
            on: self.state.blue_filter,
            lit: matches!(
                self.phase,
                Phase::SetClock {
                    on_filter: true,
                    ..
                }
            ),
        }
    }

    pub fn confirm_clock(&mut self) {
        let Phase::SetClock {
            picker,
            seed,
            from_menu,
            ..
        } = &self.phase
        else {
            return;
        };
        let (moved, offset, from_menu) = (picker.secs() - *seed, picker.offset_min(), *from_menu);
        let utc = self.utc_secs() + moved;
        if let Some(power) = &mut self.power {
            power.set_clock(utc);
        }
        self.state.utc_offset_min = offset as i16;
        self.state.clock_set = true;
        self.persist();
        if from_menu {
            self.go(
                Phase::Settings {
                    row: SettingsRow::DateTime,
                },
                Dir::Back,
            );
        } else {
            self.start();
        }
    }

    pub fn picker(&self) -> Option<&ClockPicker> {
        match &self.phase {
            Phase::SetClock { picker, .. } => Some(picker),
            _ => None,
        }
    }

    pub fn set_clock_panel(&mut self, panel: Lone) {
        self.clock_panel = Some(panel);
    }

    /// The Date & Time panel, at first boot as from Settings.
    pub(crate) fn draw_clock(&self, out: &mut Vec<Draw>) {
        if let Some(panel) = &self.clock_panel {
            panel.draw(out);
        }
    }
}

pub(crate) fn clock_screen(utc: i64, offset_min: i16, from_menu: bool) -> Phase {
    Phase::SetClock {
        picker: ClockPicker::local(utc, offset_min),
        seed: utc - utc.rem_euclid(60),
        from_menu,
        on_filter: false,
    }
}
