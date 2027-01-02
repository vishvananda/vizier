use super::{
    ArtifactError, BTreeMap, BTreeSet, Core, Descriptor, IndexEntry, LoadedCardPack, PartsError,
    ProducedRelease, ReleaseRoot, codec, hash, prefix, rows,
};
use crate::ReleaseFlags;
use crate::catalog_closure::{DefinitionClosurePlanner, DefinitionRow};
use vizier_core::Hash256;

/// Makes the release form of one admitted link result, without relinking IDs.
///
/// The release does not need the whole artifact. When the pack fits in one and
/// has no reserved ID, the release commits to its bytes. In both cases every reassembled row is
/// proved equal to the linked row before the release is returned. Coverage
/// remains cold evidence; fragments reuse the canonical typed codecs.
///
/// # Errors
/// Refuses invalid packs, authored identities (profile one), unreachable owned
/// definitions, a bounded part that cannot be encoded or a failed proof.
pub fn produce_release(linked: &LoadedCardPack) -> Result<ProducedRelease, PartsError> {
    produce_within(
        linked,
        super::super::codec::MAX_SECTION_BYTES,
        super::super::codec::MAX_ARTIFACT_BYTES,
    )
}

/// The limits decide only whether the release also has a whole artifact.
pub(super) fn produce_within(
    linked: &LoadedCardPack,
    section_limit: usize,
    artifact_limit: usize,
) -> Result<ProducedRelease, PartsError> {
    // The encoder admits the whole pack before it measures a section. A pack
    // with reserved IDs has no whole form and takes the release admission.
    let whole = if linked.catalog.has_dense_tables() {
        match super::super::encode_cardpack_within(linked, section_limit, artifact_limit) {
            Ok(bytes) => Some(super::super::artifact_hash(&bytes)),
            Err(ArtifactError::SectionTooLarge(_) | ArtifactError::ArtifactTooLarge) => None,
            Err(error) => return Err(error.into()),
        }
    } else {
        super::super::validate_release_pack(linked)?;
        None
    };
    let release = emit(linked, whole)?;
    super::prove_release(&release, linked)?;
    Ok(release)
}

fn emit(pack: &LoadedCardPack, whole: Option<Hash256>) -> Result<ProducedRelease, PartsError> {
    if !crate::contains_only_official_and_embedded_definitions(&pack.catalog) {
        return Err(PartsError::UnsupportedLocalIdentity);
    }
    let planner = DefinitionClosurePlanner::new(&pack.catalog);
    let shared = shared_rows(&pack.catalog)?;
    let mut shared_catalog = rows::select(&pack.catalog, &shared)?;
    shared_catalog.card_name_shapes = Some(crate::card_name_shapes::CardNameShapes::of_whole(
        &pack.catalog,
    ));
    let core = Core {
        catalog: shared_catalog,
        ruleset: pack.ruleset.clone(),
        manifest: pack.manifest.clone(),
        bounds: rows::bounds(&pack.catalog),
        flags: ReleaseFlags::of(&pack.catalog),
    };
    let core = codec::core(&core)?;
    let mut fragments = BTreeMap::new();
    let mut shards: [Vec<IndexEntry>; 256] = std::array::from_fn(|_| Vec::new());
    for card in pack
        .catalog
        .cards
        .iter()
        .filter(|card| card.local_id.is_none())
    {
        let closure = planner
            .closure(&BTreeSet::from([card.id]))
            .map_err(|_| PartsError::ClosureMismatch)?;
        let needed = closure.rows().difference(&shared).copied().collect();
        let bytes = rows::encode(&rows::select(&pack.catalog, &needed)?)?;
        shards[usize::from(prefix(&card.oracle_id)?)].push(IndexEntry {
            oracle: card.oracle_id.clone(),
            id: card.id,
            fragment: hash(b"vizier-content-fragment-v1", &bytes),
        });
        fragments.insert(card.id, bytes);
    }
    let shards = shards
        .into_iter()
        .map(|mut entries| {
            entries.sort_by(|a, b| a.oracle.cmp(&b.oracle));
            codec::shard(&entries)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let local = pack
        .catalog
        .cards
        .iter()
        .any(|card| card.local_id.is_some());
    let evidence = super::super::coverage::encode(&pack.coverage, local)?;
    let descriptor = codec::descriptor(&Descriptor {
        core: hash(b"vizier-content-core-v1", &core),
        shards: std::array::from_fn(|index| hash(b"vizier-content-index-shard-v1", &shards[index])),
        evidence: hash(b"vizier-content-evidence-v1", &evidence),
        artifact: whole,
    });
    Ok(ProducedRelease {
        root: ReleaseRoot(hash(b"vizier-content-release-v1", &descriptor)),
        descriptor,
        core,
        shards,
        fragments,
        evidence,
    })
}

/// The rows that every match holds: those of the empty closure, and each cost
/// or program that no card reaches.
pub(super) fn shared_rows(
    catalog: &crate::DefinitionCatalog,
) -> Result<BTreeSet<DefinitionRow>, PartsError> {
    let planner = DefinitionClosurePlanner::new(catalog);
    let all_roots = catalog
        .cards
        .iter()
        .filter(|card| card.local_id.is_none())
        .map(|card| card.id)
        .collect();
    let reachable = planner
        .closure(&all_roots)
        .map_err(|_| PartsError::ClosureMismatch)?;
    let mut shared = planner
        .closure(&BTreeSet::new())
        .map_err(|_| PartsError::ClosureMismatch)?
        .rows()
        .clone();
    let all_rows = inventory(catalog);
    for &row in all_rows.difference(reachable.rows()) {
        match row {
            DefinitionRow::Cost(_) | DefinitionRow::Program(_) => {
                shared.insert(row);
            }
            DefinitionRow::Card(_)
            | DefinitionRow::Face(_)
            | DefinitionRow::Ability(_)
            | DefinitionRow::Token(_)
            | DefinitionRow::Component(_)
            | DefinitionRow::Printing(_) => return Err(PartsError::ClosureMismatch),
        }
    }
    Ok(shared)
}

pub(super) fn inventory(catalog: &crate::DefinitionCatalog) -> BTreeSet<DefinitionRow> {
    let mut rows = BTreeSet::new();
    for card in &catalog.cards {
        rows.insert(DefinitionRow::Card(card.id));
    }
    for face in &catalog.faces {
        rows.insert(DefinitionRow::Face(face.id));
    }
    for ability in &catalog.abilities {
        rows.insert(DefinitionRow::Ability(ability.id));
    }
    for token in &catalog.tokens {
        rows.insert(DefinitionRow::Token(token.id));
    }
    for index in catalog.costs.indices() {
        rows.insert(DefinitionRow::Cost(crate::CostExprId::from_index(
            u32::try_from(index).expect("admitted u32 IDs"),
        )));
    }
    for index in catalog.programs.indices() {
        rows.insert(DefinitionRow::Program(crate::ProgramId::from_index(
            u32::try_from(index).expect("admitted u32 IDs"),
        )));
    }
    for component in &catalog.components {
        rows.insert(DefinitionRow::Component(component.id));
    }
    for printing in &catalog.printings {
        rows.insert(DefinitionRow::Printing(printing.id));
    }
    rows
}
