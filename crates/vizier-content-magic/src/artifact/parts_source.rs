//! One reader for a card pack on disk: a single artifact file or the directory
//! of a release, with every card or with the closure of named cards only.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use vizier_core::Hash256;

use super::{LoadedMatchContent, PartsError, directory, loader, prefix};
use crate::{LoadedCardPack, ValidatedCardPackArtifact};

/// The supported playtest pack of this checkout: its release directory when
/// that exists, and else the single artifact.
#[must_use]
pub fn supported_playtest_pack() -> PathBuf {
    let release =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cardpacks/supported-playtest");
    if release.is_dir() {
        release
    } else {
        release.with_extension("vzc")
    }
}

/// Every card of the pack at `path`, admitted.
///
/// # Errors
/// Refuses a missing file, a changed part and a pack that fails admission.
pub fn load_pack(path: &Path) -> Result<LoadedCardPack, PartsError> {
    Ok(load_pack_with_reports(path)?.into_parts().0)
}

/// As [`load_pack`], with the verification report of each program.
///
/// # Errors
/// Refuses what [`load_pack`] refuses.
pub fn load_pack_with_reports(path: &Path) -> Result<ValidatedCardPackArtifact, PartsError> {
    if path.is_dir() {
        loader::admit_release(&directory::read_release_directory(path)?)
    } else {
        Ok(super::super::load_cardpack_with_reports(&read_artifact(
            path,
        )?)?)
    }
}

/// A hash that commits to every byte of the pack at `path`, without admitting
/// it: the artifact hash of a file, or the release root of a directory.
///
/// # Errors
/// Refuses a missing or unreadable pack.
pub fn pack_identity(path: &Path) -> Result<Hash256, PartsError> {
    if path.is_dir() {
        directory::release_root(path).map(|root| root.0)
    } else {
        Ok(super::super::artifact_hash(&read_artifact(path)?))
    }
}

/// The cards with these Oracle IDs, their dependencies and the rows that every
/// match holds. The rows keep the IDs of the whole pack. From a directory only
/// the needed parts are read.
///
/// # Errors
/// Refuses what [`load_pack`] refuses, and a card that the pack does not have.
pub fn load_pack_cards(path: &Path, oracle_ids: &[&str]) -> Result<LoadedMatchContent, PartsError> {
    let oracle_ids: BTreeSet<&str> = oracle_ids.iter().copied().collect();
    if let Some(unknown) = oracle_ids.iter().find(|oracle| prefix(oracle).is_err()) {
        return Err(PartsError::UnknownCard((*unknown).to_owned()));
    }
    if path.is_dir() {
        directory::load_cards(path, &oracle_ids)
    } else {
        loader::select_cards(&load_pack(path)?, &oracle_ids)
    }
}

/// [`load_pack_cards`] for a caller that keeps the loaded pack between matches.
///
/// # Errors
/// Refuses a card that the pack does not have.
pub fn select_pack_cards(
    pack: &LoadedCardPack,
    oracle_ids: &[&str],
) -> Result<LoadedMatchContent, PartsError> {
    loader::select_cards(pack, &oracle_ids.iter().copied().collect())
}

/// Reads one byte more than the largest artifact at most.
fn read_artifact(path: &Path) -> Result<Vec<u8>, PartsError> {
    let limit = u64::try_from(super::super::codec::MAX_ARTIFACT_BYTES)
        .map_err(|_| PartsError::LimitExceeded)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|error| PartsError::Io(error.kind()))?;
    Ok(bytes)
}
