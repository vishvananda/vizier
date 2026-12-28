//! The optional, non-target opponent election made before a gift spell's targets.
use vizier_core::{CanonicalEncode, CanonicalHasher, PlayerId};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GiftPromise {
    #[default]
    Unannounced,
    Declined,
    Promised(PlayerId),
}

impl GiftPromise {
    #[must_use]
    pub const fn recipient(self) -> Option<PlayerId> {
        match self {
            Self::Unannounced | Self::Declined => None,
            Self::Promised(player) => Some(player),
        }
    }
}

impl CanonicalEncode for GiftPromise {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Unannounced => hash.tag(0),
            Self::Declined => hash.tag(1),
            Self::Promised(player) => {
                hash.tag(2);
                hash.value(player);
            }
        }
    }
}
