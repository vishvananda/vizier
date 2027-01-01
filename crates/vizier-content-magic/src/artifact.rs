mod admitted;
mod catalog;
pub mod parts;
pub use admitted::AdmittedCatalog;
pub(crate) use catalog::validate_matching_predicate;
mod codec;
mod coverage;
mod local_identity;
mod program;
mod program_leaf;
mod program_tags;
mod ruleset;

use std::collections::BTreeSet;
use std::fmt;

use vizier_content_codec::CodecError;
use vizier_core::{CanonicalHasher, Hash256};
use vizier_rules::{Capability, Ruleset, RulesetError, VerificationReport};

use crate::{
    CatalogError, CatalogTable, CoverageReport, DefinitionCatalog, RulesTextCoverageError,
    validate_rules_text_coverage,
};

use self::codec::{Decoder, Encoder, MAX_ARTIFACT_BYTES, MAX_SECTION_BYTES};

const MAGIC: &[u8; 8] = b"VZCARD\0\0";
pub const CARDPACK_ARTIFACT_VERSION: u16 = 114;
const RULESET_SECTION_VERSION: u16 = 161;
const CATALOG_SECTION_VERSION: u16 = 225;
const COVERAGE_SECTION_VERSION: u16 = 86;
const LOCAL_CATALOG_SECTION_VERSION: u16 = 226;
const LOCAL_COVERAGE_SECTION_VERSION: u16 = 87;
const MANIFEST_SECTION_VERSION: u16 = 172;
const SECTION_COUNT: u16 = 4;

// A numeric collision would select local identity decoding for official bytes.
const _: () = assert!(CATALOG_SECTION_VERSION != LOCAL_CATALOG_SECTION_VERSION);
const _: () = assert!(COVERAGE_SECTION_VERSION != LOCAL_COVERAGE_SECTION_VERSION);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPackManifest {
    pub source_hash: Hash256,
    pub compiler_hash: Hash256,
    pub evidence_hash: Hash256,
    pub ruleset_hash: Hash256,
    pub catalog_hash: Hash256,
    pub registry_hash: Hash256,
    pub required_capabilities: BTreeSet<Capability>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedCardPack {
    pub catalog: DefinitionCatalog,
    pub ruleset: Ruleset,
    pub coverage: CoverageReport,
    pub manifest: CardPackManifest,
    pub artifact_hash: Hash256,
}

/// A decoded artifact together with the reports from its validation.
#[doc(hidden)]
pub struct ValidatedCardPackArtifact {
    pack: LoadedCardPack,
    reports: CatalogTable<VerificationReport>,
}

impl ValidatedCardPackArtifact {
    #[must_use]
    pub fn pack(&self) -> &LoadedCardPack {
        &self.pack
    }

    #[must_use]
    pub fn into_parts(self) -> (LoadedCardPack, CatalogTable<VerificationReport>) {
        (self.pack, self.reports)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SectionTag {
    Ruleset = 1,
    Catalog = 2,
    Coverage = 3,
    Manifest = 4,
}

impl SectionTag {
    fn from_raw(value: u16) -> Result<Self, ArtifactError> {
        match value {
            1 => Ok(Self::Ruleset),
            2 => Ok(Self::Catalog),
            3 => Ok(Self::Coverage),
            4 => Ok(Self::Manifest),
            _ => Err(ArtifactError::UnknownSection(value)),
        }
    }

    const fn version(self) -> u16 {
        match self {
            Self::Ruleset => RULESET_SECTION_VERSION,
            Self::Catalog => CATALOG_SECTION_VERSION,
            Self::Coverage => COVERAGE_SECTION_VERSION,
            Self::Manifest => MANIFEST_SECTION_VERSION,
        }
    }

    const fn supports_version(self, version: u16) -> bool {
        version == self.version()
            || matches!(
                (self, version),
                (Self::Catalog, LOCAL_CATALOG_SECTION_VERSION)
                    | (Self::Coverage, LOCAL_COVERAGE_SECTION_VERSION)
            )
    }
}

/// Encodes a validated cardpack into the bounded versioned artifact format.
///
/// # Errors
///
/// Returns a typed error for inconsistent metadata or an encoding limit.
pub fn encode_cardpack(pack: &LoadedCardPack) -> Result<Vec<u8>, ArtifactError> {
    encode_cardpack_within(pack, MAX_SECTION_BYTES, MAX_ARTIFACT_BYTES)
}

/// The release producer asks whether a pack fits; a test asks with less room.
fn encode_cardpack_within(
    pack: &LoadedCardPack,
    section_limit: usize,
    artifact_limit: usize,
) -> Result<Vec<u8>, ArtifactError> {
    validate_pack(pack)?;
    encode_validated_cardpack(pack, section_limit, artifact_limit)
}

fn encode_validated_cardpack(
    pack: &LoadedCardPack,
    section_limit: usize,
    artifact_limit: usize,
) -> Result<Vec<u8>, ArtifactError> {
    let local = pack
        .catalog
        .cards
        .iter()
        .any(|card| card.local_id.is_some());
    let sections = [
        (
            SectionTag::Ruleset,
            RULESET_SECTION_VERSION,
            ruleset::encode(&pack.ruleset)?,
        ),
        (
            SectionTag::Catalog,
            if local {
                LOCAL_CATALOG_SECTION_VERSION
            } else {
                CATALOG_SECTION_VERSION
            },
            catalog::encode(&pack.catalog, local)?,
        ),
        (
            SectionTag::Coverage,
            if local {
                LOCAL_COVERAGE_SECTION_VERSION
            } else {
                COVERAGE_SECTION_VERSION
            },
            coverage::encode(&pack.coverage, local)?,
        ),
        (
            SectionTag::Manifest,
            MANIFEST_SECTION_VERSION,
            encode_manifest(&pack.manifest)?,
        ),
    ];
    let mut encoder = Encoder::default();
    encoder.raw(MAGIC);
    encoder.u16(CARDPACK_ARTIFACT_VERSION);
    encoder.u16(SECTION_COUNT);
    for (tag, version, payload) in sections {
        if payload.len() > section_limit {
            return Err(ArtifactError::SectionTooLarge(tag as u16));
        }
        encoder.u16(tag as u16);
        encoder.u16(version);
        encoder.u32(u32::try_from(payload.len()).map_err(|_| ArtifactError::Capacity)?);
        encoder.hash(section_hash(tag, version, &payload));
        encoder.raw(&payload);
    }
    let bytes = encoder.finish();
    if bytes.len() > artifact_limit {
        return Err(ArtifactError::ArtifactTooLarge);
    }
    Ok(bytes)
}

/// Loads and validates a bounded immutable cardpack artifact.
///
/// # Errors
///
/// Returns a typed error for malformed, incompatible, corrupt, or internally
/// inconsistent bytes.
pub fn load_cardpack(bytes: &[u8]) -> Result<LoadedCardPack, ArtifactError> {
    Ok(load_cardpack_with_reports(bytes)?.pack)
}

/// Loads an artifact and returns the reports from its program validation.
///
/// Runtime admission uses these reports so it does not verify the same
/// programs a second time after artifact validation.
///
/// # Errors
///
/// Returns a typed error for malformed, incompatible, corrupt, or internally
/// inconsistent bytes.
#[doc(hidden)]
pub fn load_cardpack_with_reports(
    bytes: &[u8],
) -> Result<ValidatedCardPackArtifact, ArtifactError> {
    let pack = decode_cardpack(bytes)?;
    let reports = validate_pack_with_reports(&pack)?.into();
    Ok(ValidatedCardPackArtifact { pack, reports })
}

/// The pack of a release, which may hold a catalog with reserved IDs, with the
/// report of each program at its ID.
fn admit_release_artifact(
    pack: LoadedCardPack,
) -> Result<ValidatedCardPackArtifact, ArtifactError> {
    validate_release_structure(&pack.catalog)?;
    let reports = validate_admitted_structure(&pack)?;
    let reports = pack.catalog.programs.indices().zip(reports).collect();
    let reports =
        CatalogTable::from_indexed(reports).map_err(|_| ArtifactError::InvalidReference)?;
    Ok(ValidatedCardPackArtifact { pack, reports })
}

fn decode_cardpack(bytes: &[u8]) -> Result<LoadedCardPack, ArtifactError> {
    let artifact_hash = artifact_hash(bytes);
    let mut decoder = Decoder::new(bytes)?;
    if decoder.raw(MAGIC.len())? != MAGIC {
        return Err(ArtifactError::InvalidMagic);
    }
    let version = decoder.u16()?;
    if version != CARDPACK_ARTIFACT_VERSION {
        return Err(ArtifactError::UnsupportedArtifactVersion(version));
    }
    let section_count = decoder.u16()?;
    if section_count != SECTION_COUNT {
        return Err(ArtifactError::InvalidSectionCount(section_count));
    }
    let mut seen = BTreeSet::new();
    let mut decoded_ruleset = None;
    let mut decoded_catalog = None;
    let mut decoded_coverage = None;
    let mut decoded_manifest = None;
    for _ in 0..section_count {
        let tag = SectionTag::from_raw(decoder.u16()?)?;
        if !seen.insert(tag) {
            return Err(ArtifactError::DuplicateSection(tag as u16));
        }
        let section_version = decoder.u16()?;
        if !tag.supports_version(section_version) {
            return Err(ArtifactError::UnsupportedSectionVersion {
                tag: tag as u16,
                version: section_version,
            });
        }
        let length = usize::try_from(decoder.u32()?).map_err(|_| ArtifactError::Capacity)?;
        if length > MAX_SECTION_BYTES || length > decoder.remaining() {
            return Err(ArtifactError::SectionTooLarge(tag as u16));
        }
        let expected_hash = decoder.hash()?;
        let payload = decoder.raw(length)?;
        if section_hash(tag, section_version, payload) != expected_hash {
            return Err(ArtifactError::SectionHashMismatch(tag as u16));
        }
        match tag {
            SectionTag::Ruleset => decoded_ruleset = Some(ruleset::decode(payload)?),
            SectionTag::Catalog => {
                decoded_catalog = Some(catalog::decode(
                    payload,
                    section_version == LOCAL_CATALOG_SECTION_VERSION,
                )?);
            }
            SectionTag::Coverage => {
                decoded_coverage = Some(coverage::decode(
                    payload,
                    section_version == LOCAL_COVERAGE_SECTION_VERSION,
                )?);
            }
            SectionTag::Manifest => decoded_manifest = Some(decode_manifest(payload)?),
        }
    }
    decoder.finish()?;
    Ok(LoadedCardPack {
        catalog: decoded_catalog.ok_or(ArtifactError::MissingSection(2))?,
        ruleset: decoded_ruleset.ok_or(ArtifactError::MissingSection(1))?,
        coverage: decoded_coverage.ok_or(ArtifactError::MissingSection(3))?,
        manifest: decoded_manifest.ok_or(ArtifactError::MissingSection(4))?,
        artifact_hash,
    })
}

fn validate_pack(pack: &LoadedCardPack) -> Result<(), ArtifactError> {
    validate_pack_with_reports(pack).map(|_| ())
}

fn validate_pack_with_reports(
    pack: &LoadedCardPack,
) -> Result<Vec<VerificationReport>, ArtifactError> {
    validate_catalog_structure(&pack.catalog)?;
    validate_admitted_structure(pack)
}
/// The pack of a release, which may hold a catalog with reserved IDs.
fn validate_release_pack(pack: &LoadedCardPack) -> Result<(), ArtifactError> {
    validate_release_structure(&pack.catalog)?;
    validate_admitted_structure(pack).map(|_| ())
}
/// Everything that a pack must state about a structurally admitted catalog.
fn validate_admitted_structure(
    pack: &LoadedCardPack,
) -> Result<Vec<VerificationReport>, ArtifactError> {
    validate_rules_text_coverage(&pack.catalog)?;
    if pack.ruleset.hash() != pack.manifest.ruleset_hash {
        return Err(ArtifactError::RulesetHashMismatch);
    }
    if pack.catalog.canonical_hash() != pack.manifest.catalog_hash {
        return Err(ArtifactError::CatalogHashMismatch);
    }
    if pack.catalog.registry_hash() != pack.manifest.registry_hash {
        return Err(ArtifactError::RegistryHashMismatch);
    }
    let required = pack.catalog.required_capabilities();
    if required != pack.manifest.required_capabilities {
        return Err(ArtifactError::CapabilityManifestMismatch);
    }
    let reports = verify_catalog_programs(&pack.catalog, &pack.ruleset)?;
    coverage::validate(&pack.coverage, &pack.catalog)?;
    Ok(reports)
}

/// Validate catalog structure, complete rules text, capabilities and every program.
/// This does not certify promotion coverage or artifact provenance.
/// # Errors
/// Refuses the same catalog and program failures as artifact admission.
pub fn validate_catalog(
    catalog: &DefinitionCatalog,
    ruleset: &Ruleset,
) -> Result<(), ArtifactError> {
    validate_catalog_with_policy(catalog, ruleset, CatalogRulesTextPolicy::RequireComplete)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogRulesTextPolicy {
    RequireComplete,
    /// Synthetic test overlays are not publishable card definitions.
    AllowSyntheticOverlay,
}

/// Validate the same structure and programs under an explicit rendering policy.
/// The synthetic-overlay exception skips only complete text coverage.
/// # Errors
/// Refuses malformed graphs, stale indexes, invalid programs or missing capabilities.
pub fn validate_catalog_with_policy(
    catalog: &DefinitionCatalog,
    ruleset: &Ruleset,
    text_policy: CatalogRulesTextPolicy,
) -> Result<(), ArtifactError> {
    validate_catalog_structure(catalog)?;
    match text_policy {
        CatalogRulesTextPolicy::RequireComplete => validate_rules_text_coverage(catalog)?,
        CatalogRulesTextPolicy::AllowSyntheticOverlay => {}
    }
    verify_catalog_programs(catalog, ruleset).map(|_| ())
}

/// The admission of a compiler base and its extensions, which may be a
/// release with reserved IDs.
fn validate_admissible_catalog(
    catalog: &DefinitionCatalog,
    ruleset: &Ruleset,
    text_policy: CatalogRulesTextPolicy,
) -> Result<(), ArtifactError> {
    validate_release_structure(catalog)?;
    match text_policy {
        CatalogRulesTextPolicy::RequireComplete => validate_rules_text_coverage(catalog)?,
        CatalogRulesTextPolicy::AllowSyntheticOverlay => {}
    }
    verify_catalog_programs(catalog, ruleset).map(|_| ())
}

/// Admits the catalog of a release: as [`validate_catalog`], but a table may
/// have gaps where an ID ledger reserves a row that is gone. The whole-pack
/// format cannot hold such a catalog.
/// # Errors
/// Refuses the same catalog and program failures as artifact admission.
#[doc(hidden)]
pub fn validate_release_catalog(
    catalog: &DefinitionCatalog,
    ruleset: &Ruleset,
) -> Result<(), ArtifactError> {
    validate_release_structure(catalog)?;
    validate_rules_text_coverage(catalog)?;
    verify_catalog_programs(catalog, ruleset).map(|_| ())
}

fn validate_catalog_structure(catalog: &DefinitionCatalog) -> Result<(), ArtifactError> {
    // The whole-pack format has implicit dense cost/program IDs. Sparse rows
    // need the separately versioned release/closure loader, not this boundary.
    if !catalog.has_dense_tables() {
        return Err(ArtifactError::InvalidReference);
    }
    validate_release_structure(catalog)
}

fn validate_release_structure(catalog: &DefinitionCatalog) -> Result<(), ArtifactError> {
    catalog::validate_catalog(catalog)?;
    catalog
        .validate_indexes()
        .map_err(|_| ArtifactError::InvalidReference)?;
    crate::validate::catalog_ability_shapes(catalog)
}
/// Link every literal name in a verified selection, including inside a
/// branch that the current game might never take.
fn validate_selection_names(
    catalog: &DefinitionCatalog,
    operations: &[vizier_rules::Operation],
) -> Result<(), ArtifactError> {
    use vizier_rules::{ObjectPredicate, Operation};
    for operation in operations {
        if let Operation::SelectMatching { predicate, .. } = operation {
            let mut linked = true;
            predicate.visit(&mut |atom| {
                if let ObjectPredicate::CardName(hash) = atom {
                    linked &= crate::card_name_by_semantic_hash(catalog, **hash).is_some();
                }
            });
            if !linked {
                return Err(ArtifactError::InvalidReference);
            }
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            validate_selection_names(catalog, then_operations)?;
            validate_selection_names(catalog, else_operations)?;
        } else if let Operation::ForEach { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. }
        | Operation::Simultaneous { operations, .. } = operation
        {
            validate_selection_names(catalog, operations)?;
        }
    }
    Ok(())
}

fn verify_catalog_programs(
    catalog: &DefinitionCatalog,
    ruleset: &Ruleset,
) -> Result<Vec<VerificationReport>, ArtifactError> {
    ruleset.require_capabilities(&catalog.required_capabilities())?;
    catalog
        .programs
        .iter()
        .map(|program| {
            let report = ruleset.verify(program)?;
            validate_selection_names(catalog, &program.operations)?;
            Ok(report)
        })
        .collect()
}

#[doc(hidden)]
pub fn validate_cardpack(pack: &LoadedCardPack) -> Result<(), ArtifactError> {
    validate_pack(pack)
}

fn encode_manifest(manifest: &CardPackManifest) -> Result<Vec<u8>, ArtifactError> {
    let mut encoder = Encoder::default();
    encoder.hash(manifest.source_hash);
    encoder.hash(manifest.compiler_hash);
    encoder.hash(manifest.evidence_hash);
    encoder.hash(manifest.ruleset_hash);
    encoder.hash(manifest.catalog_hash);
    encoder.hash(manifest.registry_hash);
    ruleset::encode_capabilities(&mut encoder, &manifest.required_capabilities)?;
    Ok(encoder.finish())
}

fn decode_manifest(bytes: &[u8]) -> Result<CardPackManifest, ArtifactError> {
    let mut decoder = Decoder::new(bytes)?;
    let manifest = CardPackManifest {
        source_hash: decoder.hash()?,
        compiler_hash: decoder.hash()?,
        evidence_hash: decoder.hash()?,
        ruleset_hash: decoder.hash()?,
        catalog_hash: decoder.hash()?,
        registry_hash: decoder.hash()?,
        required_capabilities: ruleset::decode_capabilities(&mut decoder)?,
    };
    decoder.finish()?;
    Ok(manifest)
}

fn section_hash(tag: SectionTag, version: u16, payload: &[u8]) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-cardpack-section-v1");
    hash.u32(tag as u32);
    hash.u32(u32::from(version));
    hash.bytes(payload);
    hash.finish()
}

#[must_use]
pub fn artifact_hash(bytes: &[u8]) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-cardpack-artifact-v1");
    hash.bytes(bytes);
    hash.finish()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactError {
    ArtifactTooLarge,
    SectionTooLarge(u16),
    Capacity,
    Truncated,
    TrailingBytes,
    InvalidBoolean,
    InvalidUtf8,
    LimitExceeded,
    InvalidMagic,
    UnsupportedArtifactVersion(u16),
    InvalidSectionCount(u16),
    UnknownSection(u16),
    DuplicateSection(u16),
    MissingSection(u16),
    UnsupportedSectionVersion {
        tag: u16,
        version: u16,
    },
    SectionHashMismatch(u16),
    UnknownTag {
        kind: &'static str,
        tag: u32,
    },
    InvalidReference,
    InvalidAbilityShape(u32),
    /// The engine resolves one spell ability of a face, so this second one
    /// would be lost.
    SecondSpellAbility(u32),
    RulesetHashMismatch,
    CatalogHashMismatch,
    RegistryHashMismatch,
    CapabilityManifestMismatch,
    CoverageMismatch,
    RulesText(RulesTextCoverageError),
    Catalog(CatalogError),
    Ruleset(RulesetError),
}

impl fmt::Display for ArtifactError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "cardpack artifact error: {self:?}")
    }
}

impl std::error::Error for ArtifactError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ruleset(error) => Some(error),
            Self::Catalog(error) => Some(error),
            Self::RulesText(error) => Some(error),
            _ => None,
        }
    }
}

impl From<CodecError> for ArtifactError {
    fn from(value: CodecError) -> Self {
        match value {
            CodecError::ArtifactTooLarge => Self::ArtifactTooLarge,
            CodecError::SectionTooLarge(tag) => Self::SectionTooLarge(tag),
            CodecError::Capacity => Self::Capacity,
            CodecError::Truncated => Self::Truncated,
            CodecError::TrailingBytes => Self::TrailingBytes,
            CodecError::InvalidBoolean => Self::InvalidBoolean,
            CodecError::InvalidUtf8 => Self::InvalidUtf8,
            CodecError::LimitExceeded => Self::LimitExceeded,
            CodecError::InvalidMagic => Self::InvalidMagic,
            CodecError::UnsupportedArtifactVersion(version) => {
                Self::UnsupportedArtifactVersion(version)
            }
            CodecError::SectionHashMismatch(tag) => Self::SectionHashMismatch(tag),
            CodecError::UnknownTag { kind, tag } => Self::UnknownTag { kind, tag },
            CodecError::InvalidReference => Self::InvalidReference,
        }
    }
}

impl From<RulesetError> for ArtifactError {
    fn from(value: RulesetError) -> Self {
        Self::Ruleset(value)
    }
}

impl From<CatalogError> for ArtifactError {
    fn from(value: CatalogError) -> Self {
        Self::Catalog(value)
    }
}

impl From<RulesTextCoverageError> for ArtifactError {
    fn from(value: RulesTextCoverageError) -> Self {
        Self::RulesText(value)
    }
}

#[cfg(test)]
mod game_tests;

#[cfg(test)]
#[test]
fn prior_envelope_with_legacy_local_catalog_tag_is_rejected_before_catalog_decode() {
    // The prior local catalog tag collides with the next official catalog tag.
    // The enclosing version must be refused before inspecting either payload.
    assert_eq!(CATALOG_SECTION_VERSION, 225);
    assert_eq!(LOCAL_CATALOG_SECTION_VERSION, 226);
    for (previous, previous_local) in [
        (96u16, 210u16),
        (97, 211),
        (98, 212),
        (99, 213),
        (100, 214),
        (101, 215),
        (102, 216),
        (103, 217),
        (106, 218),
        (107, 219),
        (108, 220),
        (109, 221),
        (110, 222),
        (111, 223),
        (112, 224),
        (113, 225),
    ] {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&previous.to_le_bytes());
        bytes.extend_from_slice(&SECTION_COUNT.to_le_bytes());
        bytes.extend_from_slice(&(SectionTag::Catalog as u16).to_le_bytes());
        bytes.extend_from_slice(&previous_local.to_le_bytes());
        assert!(matches!(
            decode_cardpack(&bytes),
            Err(ArtifactError::UnsupportedArtifactVersion(version)) if version == previous
        ));
    }
}
