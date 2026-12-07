use super::{
    BTreeMap, BTreeSet, CatalogTable, ClosureHash, LoadedCardPack, LoadedMatchContent,
    MAX_MATCH_BYTES, MatchParts, PartsError, ProducedRelease, ReleaseRoot, codec, hash, prefix,
    rows,
};
use crate::catalog_closure::DefinitionClosurePlanner;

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
    super::super::catalog::finalize_sparse(&mut core.catalog)?;
    if !crate::contains_only_official_and_embedded_definitions(&core.catalog) {
        return Err(PartsError::UnsupportedLocalIdentity);
    }
    let closure = DefinitionClosurePlanner::new(&core.catalog)
        .closure(input.roots)
        .map_err(|_| PartsError::ClosureMismatch)?;
    let required = closure.rows().union(&shared).copied().collect();
    if super::producer::inventory(&core.catalog) != required {
        return Err(PartsError::ClosureMismatch);
    }
    if !core.flags.includes(super::ReleaseFlags::of(&core.catalog)) {
        return Err(PartsError::InvalidFormat);
    }
    crate::validate_rules_text_coverage(&core.catalog)
        .map_err(super::super::ArtifactError::from)?;
    core.ruleset
        .require_capabilities(&core.catalog.required_capabilities())
        .map_err(super::super::ArtifactError::from)?;
    let reports = core
        .catalog
        .programs
        .indexed()
        .map(|(id, program)| {
            core.ruleset
                .verify(program)
                .map(|report| (id, report))
                .map_err(super::super::ArtifactError::from)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let reports = CatalogTable::from_indexed(reports).map_err(|_| PartsError::InvalidIndex)?;
    core.catalog.prepare_static_operations();
    let closure = closure_hash(input.release, input.roots);
    Ok(LoadedMatchContent {
        catalog: core.catalog,
        ruleset: core.ruleset,
        reports,
        roots: input.roots.clone(),
        release: input.release,
        closure,
        flags: core.flags,
    })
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

/// Cold parity gate: reconstruct every row, restore coverage evidence, then
/// encode the ordinary artifact and check its exact immutable identity.
/// # Errors
/// Refuses incomplete/tampered dual output or any whole-pack parity mismatch.
pub fn reassemble_release(release: &ProducedRelease) -> Result<Vec<u8>, PartsError> {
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
    if seen.len() != release.fragments.len()
        || seen != official
        || core.catalog.cards.len() != core.bounds[0]
        || !core.catalog.has_dense_tables()
    {
        return Err(PartsError::InventoryMismatch);
    }
    super::super::catalog::finalize_sparse(&mut core.catalog)?;
    if !crate::contains_only_official_and_embedded_definitions(&core.catalog) {
        return Err(PartsError::UnsupportedLocalIdentity);
    }
    let local = seen.len() != core.bounds[0];
    let coverage = super::super::coverage::decode(&release.evidence, local)?;
    let pack = LoadedCardPack {
        catalog: core.catalog,
        ruleset: core.ruleset,
        coverage,
        manifest: core.manifest,
        artifact_hash: descriptor.artifact,
    };
    let bytes = super::super::encode_cardpack(&pack)?;
    if super::super::artifact_hash(&bytes) != descriptor.artifact {
        return Err(PartsError::HashMismatch);
    }
    Ok(bytes)
}
