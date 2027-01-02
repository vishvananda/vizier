use super::{
    BTreeMap, BTreeSet, CatalogTable, ClosureHash, LoadedCardPack, LoadedMatchContent,
    MAX_MATCH_BYTES, MatchParts, PartsError, ProducedRelease, ReleaseRoot, codec, hash, prefix,
    rows,
};
use crate::catalog_closure::{DefinitionClosurePlanner, DefinitionRow};
use crate::{CardDefId, DefinitionCatalog, ReleaseFlags, ValidatedCardPackArtifact};
use vizier_core::Hash256;
use vizier_rules::Ruleset;

/// Loads only the release core and exact declared root fragments. Hashes are
/// checked before row decoding; no whole pack or coverage archive is read.
/// # Errors
/// Refuses incompatible/corrupt parts, missing or extra proofs/fragments,
/// conflicting rows, missing dependencies, invalid programs or incomplete text.
pub fn load_match_content(input: MatchParts<'_>) -> Result<LoadedMatchContent, PartsError> {
    check_budget(&input)?;
    let descriptor = codec::decode_descriptor(input.descriptor, input.release)?;
    let mut core = codec::decode_core(input.core, descriptor.core)?;
    if input.roots.len() > core.bounds[0] || input.fragments.len() != input.roots.len() {
        return Err(PartsError::InventoryMismatch);
    }
    let shared = super::producer::inventory(&core.catalog);
    let mut index = BTreeMap::new();
    let mut prefixes = BTreeSet::new();
    let mut indexed_ids = BTreeSet::new();
    for shard in input.shards {
        if !prefixes.insert(shard.prefix) {
            return Err(PartsError::InvalidIndex);
        }
        for entry in codec::decode_shard(
            shard.bytes,
            descriptor.shards[usize::from(shard.prefix)],
            shard.prefix,
            core.bounds[0],
        )? {
            if !indexed_ids.insert(entry.id) || index.insert(entry.oracle.clone(), entry).is_some()
            {
                return Err(PartsError::InvalidIndex);
            }
        }
    }
    let mut merged = rows::Merge::new(core.catalog)?;
    let mut declared = BTreeSet::new();
    let mut used_prefixes = BTreeSet::new();
    for fragment in input.fragments {
        used_prefixes.insert(prefix(fragment.oracle_id)?);
        let entry = index
            .get(fragment.oracle_id)
            .ok_or(PartsError::InventoryMismatch)?;
        if !input.roots.contains(&entry.id) || !declared.insert(entry.id) {
            return Err(PartsError::InventoryMismatch);
        }
        if hash(b"vizier-content-fragment-v1", fragment.bytes) != entry.fragment {
            return Err(PartsError::HashMismatch);
        }
        let catalog = rows::decode(fragment.bytes, merged.registries(), &core.bounds)?;
        merged.add(catalog)?;
    }
    if declared != *input.roots || used_prefixes != prefixes {
        return Err(PartsError::InventoryMismatch);
    }
    core.catalog = merged.finish()?;
    for fragment in input.fragments {
        let entry = &index[fragment.oracle_id];
        if core
            .catalog
            .card(entry.id)
            .is_none_or(|card| card.oracle_id != fragment.oracle_id)
        {
            return Err(PartsError::InvalidIndex);
        }
    }
    admit_match(
        core.catalog,
        &shared,
        core.ruleset,
        input.roots.clone(),
        input.release,
        core.flags,
    )
}

/// The closure of named cards, cut from a pack that holds every row.
pub(super) fn select_cards(
    pack: &LoadedCardPack,
    oracle_ids: &BTreeSet<&str>,
) -> Result<LoadedMatchContent, PartsError> {
    let roots = oracle_ids
        .iter()
        .map(|&oracle| {
            pack.catalog
                .id_for_oracle(oracle)
                .ok_or_else(|| PartsError::UnknownCard(oracle.to_owned()))
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let shared = super::producer::shared_rows(&pack.catalog)?;
    let closure = DefinitionClosurePlanner::new(&pack.catalog)
        .closure(&roots)
        .map_err(|_| PartsError::ClosureMismatch)?;
    let needed = closure.rows().union(&shared).copied().collect();
    let mut catalog = rows::select(&pack.catalog, &needed)?;
    // The match holds a part of the faces, so it takes the release table.
    catalog.card_name_shapes = Some(crate::card_name_shapes::CardNameShapes::of_whole(
        &pack.catalog,
    ));
    admit_match(
        catalog,
        &shared,
        pack.ruleset.clone(),
        roots,
        ReleaseRoot(pack.artifact_hash),
        ReleaseFlags::of(&pack.catalog),
    )
}

/// Admits the merged rows of one match: they are exactly the shared rows of
/// the release and the closure of the declared cards.
fn admit_match(
    mut catalog: DefinitionCatalog,
    shared: &BTreeSet<DefinitionRow>,
    ruleset: Ruleset,
    roots: BTreeSet<CardDefId>,
    release: ReleaseRoot,
    flags: ReleaseFlags,
) -> Result<LoadedMatchContent, PartsError> {
    super::super::catalog::finalize_sparse(&mut catalog)?;
    if !crate::contains_only_official_and_embedded_definitions(&catalog) {
        return Err(PartsError::UnsupportedLocalIdentity);
    }
    let closure = DefinitionClosurePlanner::new(&catalog)
        .closure(&roots)
        .map_err(|_| PartsError::ClosureMismatch)?;
    let required = closure.rows().union(shared).copied().collect();
    if super::producer::inventory(&catalog) != required {
        return Err(PartsError::ClosureMismatch);
    }
    if !flags.includes(ReleaseFlags::of(&catalog)) {
        return Err(PartsError::InvalidFormat);
    }
    crate::validate_rules_text_coverage(&catalog).map_err(super::super::ArtifactError::from)?;
    ruleset
        .require_capabilities(&catalog.required_capabilities())
        .map_err(super::super::ArtifactError::from)?;
    let reports = catalog
        .programs
        .indexed()
        .map(|(id, program)| {
            let report = ruleset.verify(program)?;
            super::super::validate_selection_names(&catalog, &program.operations)?;
            Ok::<_, super::super::ArtifactError>((id, report))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let reports = CatalogTable::from_indexed(reports).map_err(|_| PartsError::InvalidIndex)?;
    catalog.prepare_static_operations();
    let closure = closure_hash(release, &roots);
    Ok(LoadedMatchContent {
        catalog,
        ruleset,
        reports,
        roots,
        release,
        closure,
        flags,
    })
}

/// Every row of a release as an admitted pack. Its identity is that of the
/// whole artifact when the release has one, and else the release root.
pub(super) fn admit_release(
    release: &ProducedRelease,
) -> Result<ValidatedCardPackArtifact, PartsError> {
    let (mut pack, artifact) = reassemble_pack(release)?;
    pack.artifact_hash = artifact.unwrap_or(release.root.0);
    Ok(super::super::admit_release_artifact(pack)?)
}

fn closure_hash(release: ReleaseRoot, roots: &BTreeSet<crate::CardDefId>) -> ClosureHash {
    let mut hash = vizier_core::CanonicalHasher::new(b"vizier-match-content-closure-v1");
    hash.bytes(&release.0.0);
    hash.u64(roots.len() as u64);
    for id in roots {
        hash.u32(id.index());
    }
    ClosureHash(hash.finish())
}
fn check_budget(input: &MatchParts<'_>) -> Result<(), PartsError> {
    if input.shards.len() > 256
        || input.fragments.len() > 1_000_000
        || input.core.len() > super::super::codec::MAX_SECTION_BYTES
    {
        return Err(PartsError::LimitExceeded);
    }
    let mut total = input
        .descriptor
        .len()
        .checked_add(input.core.len())
        .ok_or(PartsError::LimitExceeded)?;
    for bytes in input
        .shards
        .iter()
        .map(|part| part.bytes)
        .chain(input.fragments.iter().map(|part| part.bytes))
    {
        if bytes.len() > super::super::codec::MAX_SECTION_BYTES {
            return Err(PartsError::LimitExceeded);
        }
        total = total
            .checked_add(bytes.len())
            .ok_or(PartsError::LimitExceeded)?;
    }
    if total > MAX_MATCH_BYTES {
        return Err(PartsError::LimitExceeded);
    }
    Ok(())
}

/// Cold parity gate for a release that fits in one artifact: reconstruct every
/// row, restore coverage evidence, then encode the ordinary artifact and check
/// its exact immutable identity.
/// # Errors
/// Refuses incomplete or tampered parts, a release above the whole-artifact
/// limits or any whole-pack parity mismatch.
pub fn reassemble_release(release: &ProducedRelease) -> Result<Vec<u8>, PartsError> {
    let (pack, artifact) = reassemble_pack(release)?;
    let artifact = artifact.ok_or(PartsError::LimitExceeded)?;
    let bytes = super::super::encode_cardpack(&pack)?;
    if super::super::artifact_hash(&bytes) != artifact {
        return Err(PartsError::HashMismatch);
    }
    Ok(bytes)
}

/// Admits a release from its parts alone: every row, the coverage evidence and,
/// when the release names one, the bytes of the whole artifact.
/// # Errors
/// Refuses incomplete or tampered parts and a release that fails admission.
pub fn check_release(release: &ProducedRelease) -> Result<(), PartsError> {
    let (pack, artifact) = reassemble_pack(release)?;
    if let Some(expected) = artifact {
        // The encoder admits the pack first.
        let bytes = super::super::encode_cardpack(&pack)?;
        if super::super::artifact_hash(&bytes) != expected {
            return Err(PartsError::HashMismatch);
        }
    } else {
        super::super::validate_release_pack(&pack)?;
    }
    Ok(())
}

/// Proves that the parts hold exactly the rows of the link result, and that the
/// release commits to the bytes of the whole artifact when it names one.
/// # Errors
/// Refuses incomplete or tampered parts and any differing row or byte.
pub fn prove_release(release: &ProducedRelease, linked: &LoadedCardPack) -> Result<(), PartsError> {
    let (pack, artifact) = reassemble_pack(release)?;
    if pack.catalog != linked.catalog
        || pack.ruleset != linked.ruleset
        || pack.coverage != linked.coverage
        || pack.manifest != linked.manifest
    {
        return Err(PartsError::RowMismatch);
    }
    if let Some(expected) = artifact {
        // The rows equal the admitted rows, so they need no second admission.
        let bytes = super::super::encode_validated_cardpack(
            &pack,
            super::super::codec::MAX_SECTION_BYTES,
            super::super::codec::MAX_ARTIFACT_BYTES,
        )?;
        if super::super::artifact_hash(&bytes) != expected {
            return Err(PartsError::HashMismatch);
        }
    }
    Ok(())
}

/// Every row of a release with its coverage evidence, and the artifact hash
/// that the release names.
fn reassemble_pack(
    release: &ProducedRelease,
) -> Result<(LoadedCardPack, Option<Hash256>), PartsError> {
    let descriptor = codec::decode_descriptor(&release.descriptor, release.root)?;
    if release.shards.len() != 256
        || hash(b"vizier-content-evidence-v1", &release.evidence) != descriptor.evidence
    {
        return Err(PartsError::HashMismatch);
    }
    let mut core = codec::decode_core(&release.core, descriptor.core)?;
    let mut merged = rows::Merge::new(core.catalog)?;
    let mut seen = BTreeSet::new();
    let mut identities = BTreeMap::new();
    for (index, shard) in release.shards.iter().enumerate() {
        for entry in codec::decode_shard(
            shard,
            descriptor.shards[index],
            u8::try_from(index).map_err(|_| PartsError::InvalidIndex)?,
            core.bounds[0],
        )? {
            if !seen.insert(entry.id) {
                return Err(PartsError::InvalidIndex);
            }
            let bytes = release
                .fragments
                .get(&entry.id)
                .ok_or(PartsError::InventoryMismatch)?;
            if hash(b"vizier-content-fragment-v1", bytes) != entry.fragment {
                return Err(PartsError::HashMismatch);
            }
            let catalog = rows::decode(bytes, merged.registries(), &core.bounds)?;
            merged.add(catalog)?;
            identities.insert(entry.id, entry.oracle);
        }
    }
    core.catalog = merged.finish()?;
    for (id, oracle) in identities {
        if core
            .catalog
            .card(id)
            .is_none_or(|card| card.oracle_id != oracle)
        {
            return Err(PartsError::InvalidIndex);
        }
    }
    let official = core
        .catalog
        .cards
        .iter()
        .filter(|card| card.local_id.is_none())
        .map(|card| card.id)
        .collect::<BTreeSet<_>>();
    // A release with a whole artifact has no reserved ID.
    if seen.len() != release.fragments.len()
        || seen != official
        || descriptor.artifact.is_some()
            && (core.catalog.cards.len() != core.bounds[0] || !core.catalog.has_dense_tables())
    {
        return Err(PartsError::InventoryMismatch);
    }
    super::super::catalog::finalize_sparse(&mut core.catalog)?;
    if !crate::contains_only_official_and_embedded_definitions(&core.catalog) {
        return Err(PartsError::UnsupportedLocalIdentity);
    }
    let local = seen.len() != core.catalog.cards.len();
    let coverage = super::super::coverage::decode(&release.evidence, local)?;
    // The whole catalog holds every face, so it needs no table of names.
    core.catalog.card_name_shapes = None;
    let pack = LoadedCardPack {
        catalog: core.catalog,
        ruleset: core.ruleset,
        coverage,
        manifest: core.manifest,
        artifact_hash: descriptor.artifact.unwrap_or(Hash256::ZERO),
    };
    Ok((pack, descriptor.artifact))
}
