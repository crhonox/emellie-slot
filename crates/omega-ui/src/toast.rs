//! What the HUD says just happened, each under the title of what it is about, drawn as the
//! kit's toast (kit::toast).

use crate::kit::palette::Palette;
use crate::kit::toast::toast_face;
use crate::plate::UndoFace;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Toast {
    StateSaved,
    StateLoaded,
    NeedsGpsp,
    NoLink,
    LinkEnded,
    PeerEnded,
    BiosMismatch,
    ColourOn,
    ColourOff,
    /// SELECT + MENU on a PlayStation game on one disc: there is no other to swap in.
    OneDisc,
    /// The DISC screen swapped disc `n`, counting from 1, into the drive.
    Disc(u8),
    /// SELECT + R1 kept the picture in Screenshots/.
    Screenshot,
    /// Y on the shelf put the game on the Favourites, or took it off.
    FavoriteAdded,
    FavoriteRemoved,
    /// A list opened from the main menu has none of its games on the card.
    NothingHere,
    /// Collections opened with none made yet.
    NoCollections,
    /// The Collect panel put the game on a collection, or took it off.
    CollectionAdded,
    CollectionRemoved,
    /// The look for updates at boot found a newer release.
    UpdateAvailable,
    /// SELECT + Left or Right on a solar sensor game under gpSP, which has no sensor.
    NeedsSunCore,
}

/// What the toast says once disc `n` is in, for every disc a PlayStation game can have.
const DISC_IN: [&str; 9] = [
    "Disc 1 inserted",
    "Disc 2 inserted",
    "Disc 3 inserted",
    "Disc 4 inserted",
    "Disc 5 inserted",
    "Disc 6 inserted",
    "Disc 7 inserted",
    "Disc 8 inserted",
    "Disc 9 inserted",
];

impl Toast {
    /// Every toast there is, a disc's once, as disc 1.
    pub const ALL: [Toast; 20] = [
        Toast::StateSaved,
        Toast::StateLoaded,
        Toast::NeedsGpsp,
        Toast::NoLink,
        Toast::LinkEnded,
        Toast::PeerEnded,
        Toast::BiosMismatch,
        Toast::ColourOn,
        Toast::ColourOff,
        Toast::OneDisc,
        Toast::Disc(1),
        Toast::Screenshot,
        Toast::FavoriteAdded,
        Toast::FavoriteRemoved,
        Toast::NothingHere,
        Toast::NoCollections,
        Toast::CollectionAdded,
        Toast::CollectionRemoved,
        Toast::UpdateAvailable,
        Toast::NeedsSunCore,
    ];

    /// Its place in `ALL`: every disc's toast is the one place.
    pub fn index(self) -> usize {
        match self {
            Toast::StateSaved => 0,
            Toast::StateLoaded => 1,
            Toast::NeedsGpsp => 2,
            Toast::NoLink => 3,
            Toast::LinkEnded => 4,
            Toast::PeerEnded => 5,
            Toast::BiosMismatch => 6,
            Toast::ColourOn => 7,
            Toast::ColourOff => 8,
            Toast::OneDisc => 9,
            Toast::Disc(_) => 10,
            Toast::Screenshot => 11,
            Toast::FavoriteAdded => 12,
            Toast::FavoriteRemoved => 13,
            Toast::NothingHere => 14,
            Toast::NoCollections => 15,
            Toast::CollectionAdded => 16,
            Toast::CollectionRemoved => 17,
            Toast::UpdateAvailable => 18,
            Toast::NeedsSunCore => 19,
        }
    }

    /// What it is about, in the toast's title tab.
    pub fn label(self) -> &'static str {
        match self {
            Toast::StateSaved | Toast::StateLoaded => "SAVE STATE",
            Toast::NeedsGpsp
            | Toast::NoLink
            | Toast::LinkEnded
            | Toast::PeerEnded
            | Toast::BiosMismatch => "LINK",
            Toast::ColourOn | Toast::ColourOff => "COLOUR",
            Toast::OneDisc | Toast::Disc(_) => "DISC",
            Toast::Screenshot => "SCREENSHOT",
            Toast::FavoriteAdded | Toast::FavoriteRemoved | Toast::NothingHere => "FAVOURITES",
            Toast::NoCollections | Toast::CollectionAdded | Toast::CollectionRemoved => {
                "COLLECTIONS"
            }
            Toast::UpdateAvailable => "UPDATE",
            Toast::NeedsSunCore => "SUNLIGHT",
        }
    }

    /// The line in the toast's well, in its own case.
    pub fn text(self) -> &'static str {
        match self {
            Toast::StateSaved => "State saved",
            Toast::StateLoaded => "State loaded",
            Toast::NeedsGpsp => "Please switch to gpSP",
            Toast::NoLink => "No link support",
            Toast::LinkEnded => "Link ended",
            Toast::PeerEnded => "Link was ended",
            Toast::BiosMismatch => "BIOS does not match",
            Toast::ColourOn => "Correction on",
            Toast::ColourOff => "Correction off",
            Toast::OneDisc => "Only one disc",
            Toast::Screenshot => "Screenshot saved",
            Toast::FavoriteAdded => "Added to favourites",
            Toast::FavoriteRemoved => "Removed from favourites",
            Toast::NothingHere => "Nothing here yet",
            Toast::NoCollections => "MENU on a game makes one",
            Toast::CollectionAdded => "Added to collection",
            Toast::CollectionRemoved => "Taken off collection",
            Toast::UpdateAvailable => "Update available: see About",
            Toast::NeedsSunCore => "Please switch to mGBA",
            Toast::Disc(n) => DISC_IN
                .get(usize::from(n).wrapping_sub(1))
                .copied()
                .unwrap_or("Disc inserted"),
        }
    }

    /// The toast as the kit draws it, in `pal`.
    pub fn face(self, pal: &Palette) -> UndoFace {
        toast_face(self.label(), self.text(), pal)
    }
}
