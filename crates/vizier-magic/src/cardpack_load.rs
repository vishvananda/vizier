//! The one way from a path on disk to a runtime pack.

use std::path::Path;

use vizier_content_magic::content_parts::{
    PartsError, is_match_file, load_match_file, load_pack_cards, load_pack_with_reports,
    supported_playtest_pack,
};

use super::{CardPack, CardPackError};

impl CardPack {
    /// Every card of the supported playtest pack of this checkout, for the
    /// engine's tests, benches and examples.
    ///
    /// # Errors
    /// As [`Self::load`].
    #[doc(hidden)]
    pub fn supported_playtest() -> Result<Self, CardPackError> {
        Self::load(&supported_playtest_pack(), None)
    }

    /// Loads the pack at `path`, a single artifact or a release directory.
    ///
    /// Without `cards` the pack holds every card, and it equals the pack of
    /// [`Self::from_artifact`] for the same artifact. With the Oracle IDs of
    /// `cards` it holds only their closure, as [`Self::from_parts`] does, and
    /// has an identity of its own.
    ///
    /// # Errors
    /// Refuses a missing or changed part, a card that the pack does not have
    /// and content that the engine cannot serve.
    pub fn load(path: &Path, cards: Option<&[&str]>) -> Result<Self, CardPackError> {
        match cards {
            Some(oracle_ids) => {
                Self::from_parts(load_pack_cards(path, oracle_ids).map_err(refusal)?)
            }
            None => Self::from_validated_artifact(load_pack_with_reports(path).map_err(refusal)?)
                .map(|(pack, _, _)| pack),
        }
    }

    /// Loads a pack from bytes: a single artifact, or the content of one match
    /// in the form of [`vizier_content_magic::content_parts::match_file`].
    ///
    /// # Errors
    /// As [`Self::from_artifact`] and [`Self::from_parts`].
    pub fn from_content(bytes: &[u8]) -> Result<Self, CardPackError> {
        if is_match_file(bytes) {
            Self::from_parts(load_match_file(bytes).map_err(refusal)?)
        } else {
            Self::from_artifact(bytes)
        }
    }
}

/// An artifact refusal reads the same from a path as from bytes.
fn refusal(error: PartsError) -> CardPackError {
    if let PartsError::Artifact(error) = error {
        CardPackError::Artifact(error)
    } else {
        CardPackError::Content(error)
    }
}
