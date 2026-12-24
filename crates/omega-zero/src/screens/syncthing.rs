//! Syncthing: switched on and off by Network's SYNCTHING row, which is there only when the card
//! has the program, and its panel, opened by Y on that row: where to point a computer's browser
//! to pair it, the login to do it with, and how far the sync has got.

use omega_input::Millis;
use omega_ui::SyncLight;

use crate::app::App;
use crate::screens::info::InfoView;
use crate::syncthing::{short_id, Progress, Want, GUI_PORT, GUI_USER};
use crate::wifi::Status;

const TITLE: &str = "SYNCTHING";

/// How long the top bar's sync icon is yellow, then dim, as it blinks.
pub const BLINK_MS: Millis = 500;

/// How far the sync has got, in the panel's few words.
fn progress_text(progress: Progress) -> String {
    match progress {
        Progress::Unpaired => "NOT PAIRED".into(),
        Progress::Checking => "CHECKING".into(),
        Progress::Syncing(left) => format!("SYNCING, {left} LEFT"),
        Progress::Failed(left) => format!("FAILED, {left} LEFT"),
        Progress::Offline(0) => "OFFLINE".into(),
        Progress::Offline(left) => format!("OFFLINE, {left} LEFT"),
        Progress::Done => "UP TO DATE".into(),
    }
}

/// What the panel shows: how far the sync has got, and the web address and login of Syncthing
/// on this handheld.
///
/// `password`, `id` and `progress` are None until Syncthing has made the first and told the
/// others.
pub fn view(
    on: bool,
    status: &Status,
    password: Option<String>,
    id: Option<String>,
    progress: Option<Progress>,
) -> InfoView {
    if !on {
        return InfoView::note(TITLE, "Turn Syncthing on first.");
    }
    if !status.joined() {
        return InfoView::note(TITLE, "Join a Wi-Fi network first.");
    }
    let Some(ip) = &status.ip else {
        return InfoView::note(TITLE, "Waiting for an address…");
    };
    let waiting = || "WAITING".to_string();
    InfoView {
        title: TITLE,
        lines: vec![
            ("STATUS", progress.map_or_else(waiting, progress_text)),
            ("WEB", format!("{ip}:{GUI_PORT}")),
            ("USER", GUI_USER.to_string()),
            ("PASSWORD", password.unwrap_or_else(waiting)),
            ("ID", id.map_or_else(waiting, |id| short_id(&id))),
        ],
        note: "Saves and resume states",
    }
}

impl App {
    /// Syncthing is switched on.
    pub fn syncthing_on(&self) -> bool {
        self.state.syncthing
    }

    /// Syncthing on or off for Network's row, or None when the card has no Syncthing and the
    /// row is not shown.
    pub(crate) fn sync_row(&self) -> Option<bool> {
        self.syncthing.present().then_some(self.state.syncthing)
    }

    /// Switches Syncthing on or off, and the card remembers. It starts, stops or freezes at the
    /// next tick, as the menus and the network allow.
    pub(crate) fn set_syncthing(&mut self, on: bool) {
        if self.state.syncthing != on {
            self.state.syncthing = on;
            self.persist();
        }
    }

    /// Puts `daemon` in place of the system's, and attaches it to the card.
    pub fn set_syncthing_daemon(&mut self, daemon: Box<dyn crate::syncthing::SyncDaemon>) {
        self.syncthing = crate::syncthing::Syncthing::new(daemon);
        if let Some(root) = self.root.clone() {
            self.syncthing.attach(&root);
        }
    }

    /// The top bar's sync icon: green with everything in step, blinking yellow while files move
    /// or the card is looked through, dim when neither (no device in reach, say; the panel
    /// tells). None, no icon, with Syncthing off or not on the card.
    pub(crate) fn sync_icon(&self) -> Option<SyncLight> {
        // one that has started is on the card: only one that has not is looked for there
        let there = || self.syncthing.doing() != Want::Off || self.syncthing.present();
        if !self.state.syncthing || !there() {
            return None;
        }
        Some(match self.syncthing.progress(false) {
            _ if !self.online() => SyncLight::Off,
            Some(Progress::Done) => SyncLight::Done,
            Some(Progress::Syncing(_) | Progress::Checking)
                if (self.now() / BLINK_MS).is_multiple_of(2) =>
            {
                SyncLight::Moving
            }
            _ => SyncLight::Off,
        })
    }

    /// What the Syncthing panel shows.
    pub(crate) fn syncthing_view(&self) -> InfoView {
        view(
            self.state.syncthing,
            self.wifi.status(),
            self.syncthing.password(),
            self.syncthing.id(),
            self.syncthing.progress(true),
        )
    }
}
