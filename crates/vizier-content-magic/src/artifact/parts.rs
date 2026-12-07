//! Native stage-two dual output. No consumer or saved-game format switches here.
//! A match decoder never reads the whole catalog or the cold coverage archive.
use super::catalog::parts as rows;
use super::codec::{Decoder, Encoder};
use super::{ArtifactError, CardPackManifest, LoadedCardPack};
use crate::{CardDefId, CatalogTable, DefinitionCatalog};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_rules::{Ruleset, VerificationReport};

#[path = "parts_codec.rs"]
mod codec;
#[path = "parts_loader.rs"]
mod loader;
#[path = "parts_producer.rs"]
mod producer;
pub use loader::{load_match_content, reassemble_release};
pub use producer::produce_release;

const MAGIC: &[u8; 8] = b"VZPART01";
const MAX_MATCH_BYTES: usize = 64 * 1024 * 1024;

/// A root committing the release core, all 256 index shards and cold evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseRoot(pub Hash256);
/// A match-specific identity, distinct from both the release and legacy pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosureHash(pub Hash256);

/// Cold dual output from one already-linked and admitted release.
#[derive(Debug)]
pub struct ProducedRelease {
    pub root: ReleaseRoot,
    pub descriptor: Vec<u8>,
    pub core: Vec<u8>,
    pub shards: Vec<Vec<u8>>,
    pub fragments: BTreeMap<CardDefId, Vec<u8>>,
    pub evidence: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartsError {
    Artifact(ArtifactError),
    InvalidFormat,
    HashMismatch,
    InvalidIndex,
    InventoryMismatch,
    ClosureMismatch,
    LimitExceeded,
    UnsupportedLocalIdentity,
}
impl std::fmt::Display for PartsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "content parts error: {self:?}")
    }
}
impl std::error::Error for PartsError {}
impl From<ArtifactError> for PartsError {
    fn from(error: ArtifactError) -> Self {
        Self::Artifact(error)
    }
}

/// One proved index shard. Extra shards are refused by match admission.
pub struct ShardInput<'a> {
    pub prefix: u8,
    pub bytes: &'a [u8],
}
/// One declared physical card's immutable definition fragment.
pub struct FragmentInput<'a> {
    pub oracle_id: &'a str,
    pub bytes: &'a [u8],
}
/// Exact, cold declared roots; derive these from main, sideboard and outside-game
/// setup inventories. This API deliberately accepts no live game state.
#[derive(Clone, Copy)]
pub struct MatchParts<'a> {
    pub release: ReleaseRoot,
    pub descriptor: &'a [u8],
    pub core: &'a [u8],
    pub roots: &'a BTreeSet<CardDefId>,
    pub shards: &'a [ShardInput<'a>],
    pub fragments: &'a [FragmentInput<'a>],
}

/// Immutable native admission evidence. This does not replace a published
/// runtime pack or certify a public bot's hypothesis pool.
#[derive(Debug)]
pub struct LoadedMatchContent {
    catalog: DefinitionCatalog,
    ruleset: Ruleset,
    reports: CatalogTable<VerificationReport>,
    roots: BTreeSet<CardDefId>,
    release: ReleaseRoot,
    closure: ClosureHash,
    flags: ReleaseFlags,
}
impl LoadedMatchContent {
    #[must_use]
    pub fn catalog(&self) -> &DefinitionCatalog {
        &self.catalog
    }
    #[must_use]
    pub fn ruleset(&self) -> &Ruleset {
        &self.ruleset
    }
    #[must_use]
    pub fn reports(&self) -> &CatalogTable<VerificationReport> {
        &self.reports
    }
    #[must_use]
    pub fn roots(&self) -> &BTreeSet<CardDefId> {
        &self.roots
    }
    #[must_use]
    pub const fn release_root(&self) -> ReleaseRoot {
        self.release
    }
    #[must_use]
    pub const fn closure_hash(&self) -> ClosureHash {
        self.closure
    }
    #[must_use]
    pub const fn release_flags(&self) -> ReleaseFlags {
        self.flags
    }
}

/// Conservative release-wide flags, independent of which match cards load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseFlags(u8);
impl ReleaseFlags {
    #[must_use]
    pub const fn has_dredge(self) -> bool {
        self.0 & 1 != 0
    }
    #[must_use]
    pub const fn prohibits_expansions(self) -> bool {
        self.0 & 2 != 0
    }
    #[must_use]
    pub const fn has_static_mana_permissions(self) -> bool {
        self.0 & 4 != 0
    }
    #[must_use]
    pub const fn has_static_cost_modifiers(self) -> bool {
        self.0 & 8 != 0
    }
    fn of(catalog: &DefinitionCatalog) -> Self {
        let mut bits = 0;
        for program in &catalog.programs {
            if matches!(
                crate::decode_static_restriction(program),
                Ok(crate::StaticRestriction::Dredge { .. })
            ) {
                bits |= 1;
            }
            if matches!(
                crate::decode_static_restriction(program),
                Ok(crate::StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. })
            ) {
                bits |= 2;
            }
            if crate::decode_static_mana_permission(program).is_ok() {
                bits |= 4;
            }
            if crate::decode_static_cost_modifier(program).is_ok() {
                bits |= 8;
            }
        }
        Self(bits)
    }
    fn includes(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

struct Descriptor {
    core: Hash256,
    shards: [Hash256; 256],
    evidence: Hash256,
    artifact: Hash256,
}
struct Core {
    catalog: DefinitionCatalog,
    ruleset: Ruleset,
    manifest: CardPackManifest,
    bounds: [usize; 8],
    flags: ReleaseFlags,
}
#[derive(Debug)]
struct IndexEntry {
    oracle: String,
    id: CardDefId,
    fragment: Hash256,
}

fn hash(domain: &[u8], bytes: &[u8]) -> Hash256 {
    let mut hash = CanonicalHasher::new(domain);
    hash.bytes(bytes);
    hash.finish()
}
fn prefix(oracle: &str) -> Result<u8, PartsError> {
    if crate::card_identity(oracle, None).is_none() || oracle.len() != 36 {
        return Err(PartsError::InvalidIndex);
    }
    u8::from_str_radix(&oracle[..2], 16).map_err(|_| PartsError::InvalidIndex)
}
fn section<'a>(decoder: &mut Decoder<'a>) -> Result<&'a [u8], PartsError> {
    let length = usize::try_from(decoder.u32()?).map_err(|_| PartsError::LimitExceeded)?;
    if length > super::codec::MAX_SECTION_BYTES {
        return Err(PartsError::LimitExceeded);
    }
    Ok(decoder.raw(length)?)
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
