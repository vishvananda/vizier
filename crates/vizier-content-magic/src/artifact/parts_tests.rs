use super::*;
use std::sync::OnceLock;

fn release() -> &'static (LoadedCardPack, ProducedRelease) {
    static RELEASE: OnceLock<(LoadedCardPack, ProducedRelease)> = OnceLock::new();
    RELEASE.get_or_init(|| {
        let pack = crate::test_packs::supported();
        let parts = produce_release(&pack).unwrap();
        (pack, parts)
    })
}
fn load(roots: &BTreeSet<CardDefId>) -> Result<LoadedMatchContent, PartsError> {
    let (pack, release) = release();
    let prefixes: BTreeSet<_> = roots
        .iter()
        .map(|id| prefix(&pack.catalog.card(*id).unwrap().oracle_id).unwrap())
        .collect();
    let shards: Vec<_> = prefixes
        .iter()
        .map(|&prefix| ShardInput {
            prefix,
            bytes: &release.shards[usize::from(prefix)],
        })
        .collect();
    let fragments: Vec<_> = roots
        .iter()
        .map(|id| FragmentInput {
            oracle_id: &pack.catalog.card(*id).unwrap().oracle_id,
            bytes: &release.fragments[id],
        })
        .collect();
    load_match_content(MatchParts {
        release: release.root,
        descriptor: &release.descriptor,
        core: &release.core,
        roots,
        shards: &shards,
        fragments: &fragments,
    })
}
/// The vertical slice and its release, which has a whole artifact.
fn slice_release() -> (LoadedCardPack, ProducedRelease) {
    let pack = crate::test_packs::slice();
    let parts = produce_release(&pack).unwrap();
    (pack, parts)
}
fn roots() -> BTreeSet<CardDefId> {
    let pack = &release().0;
    [
        "Savannah Lions",
        "Swords to Plowshares",
        "Plains",
        "Bonesplitter",
    ]
    .map(|name| pack.catalog.id_for_name(name).unwrap())
    .into()
}

#[test]
fn all_fragments_reassemble_the_exact_legacy_artifact() {
    let (pack, release) = slice_release();
    let bytes = reassemble_release(&release).unwrap();
    assert_eq!(super::super::artifact_hash(&bytes), pack.artifact_hash);
}

#[test]
fn match_loads_only_declared_closure_with_original_ids_and_global_names() {
    let (pack, _) = release();
    let roots = roots();
    let loaded = load(&roots).unwrap();
    assert!(loaded.catalog().cards.len() < 20);
    assert!(loaded.catalog().programs.len() < pack.catalog.programs.len() / 20);
    assert!(!loaded.catalog().has_dense_tables());
    assert_eq!(loaded.catalog().tokens.len(), pack.catalog.tokens.len());
    assert_eq!(loaded.catalog().registries, pack.catalog.registries);
    assert_eq!(loaded.ruleset(), &pack.ruleset);
    assert_eq!(loaded.roots(), &roots);
    assert_eq!(
        loaded.release_flags(),
        crate::ReleaseFlags::of(&pack.catalog)
    );
    for id in roots {
        assert_eq!(loaded.catalog().card(id), pack.catalog.card(id));
    }
    for (index, program) in loaded.catalog().programs.indexed() {
        assert_eq!(pack.catalog.programs.get(index), Some(program));
        assert_eq!(
            loaded.reports().get(index),
            Some(&pack.ruleset.verify(program).unwrap())
        );
    }
    assert_eq!(loaded.reports().len(), loaded.catalog().programs.len());
    assert!(
        crate::CatalogAssembler::from_catalog(loaded.catalog().clone())
            .finish()
            .is_err()
    );
    // The supported release keeps the IDs of retired definitions, so only the
    // vertical slice is sure to have dense tables.
    let slice = crate::test_packs::slice();
    assert!(slice.catalog.has_dense_tables());
    let admitted = super::super::AdmittedCatalog::new(&slice.catalog, &slice.ruleset).unwrap();
    assert!(
        admitted
            .validate_extension(
                loaded.catalog(),
                &pack.ruleset,
                super::super::CatalogRulesTextPolicy::RequireComplete
            )
            .is_err()
    );

    assert!(
        loaded
            .catalog()
            .registries
            .card_names
            .id_for("Lightning Bolt")
            .is_some()
    );
    assert!(loaded.catalog().id_for_name("Lightning Bolt").is_none());
}

#[test]
fn closure_identity_is_canonical_and_changes_with_declared_inventory() {
    let first = load(&roots()).unwrap();
    let mut more = roots();
    more.insert(release().0.catalog.id_for_name("Lightning Bolt").unwrap());
    let second = load(&more).unwrap();
    assert_eq!(first.release_root(), second.release_root());
    assert_ne!(first.closure_hash(), second.closure_hash());
    assert_eq!(first.closure_hash(), load(&roots()).unwrap().closure_hash());
}

#[test]
fn empty_inventory_loads_shared_tokens_and_dungeons_without_fragments() {
    let loaded = load(&BTreeSet::new()).unwrap();
    assert_eq!(
        loaded.catalog().cards.len(),
        release().0.catalog.dungeons.len() + crate::BasicLandType::ALL.len()
    );
    for land in crate::BasicLandType::ALL {
        assert!(loaded.catalog().id_for_name(land.oracle_name()).is_some());
    }
    assert_eq!(loaded.catalog().dungeons, release().0.catalog.dungeons);
    assert_eq!(loaded.catalog().tokens, release().0.catalog.tokens);
    let whole =
        crate::RulesTextRenderer::new(&release().0.catalog, crate::ReminderPolicy::Standard);
    let sparse = crate::RulesTextRenderer::new(loaded.catalog(), crate::ReminderPolicy::Standard);
    for card in &loaded.catalog().cards {
        assert_eq!(sparse.render_card(card.id), whole.render_card(card.id));
    }
}

#[test]
fn special_layout_fragments_admit_their_hidden_and_meld_dependencies() {
    let pack = &release().0;
    for layout in [
        crate::Layout::Adventure,
        crate::Layout::Meld,
        crate::Layout::Transform,
        crate::Layout::ModalDfc,
        crate::Layout::Split,
    ] {
        let card = pack
            .catalog
            .cards
            .iter()
            .find(|card| card.layout == layout)
            .unwrap();
        let loaded = load(&BTreeSet::from([card.id])).unwrap();
        for &face in &card.faces {
            assert_eq!(loaded.catalog().face(face), pack.catalog.face(face));
        }
        if let Some(pair) = pack.catalog.meld_pair(card.id) {
            for id in [pair.parts[0], pair.parts[1], pair.result] {
                assert_eq!(loaded.catalog().card(id), pack.catalog.card(id));
            }
        }
    }
}

#[test]
fn missing_extra_and_duplicate_proofs_or_fragments_are_refused() {
    let (pack, release) = release();
    let id = *roots().first().unwrap();
    let roots = BTreeSet::from([id]);
    let oracle = &pack.catalog.card(id).unwrap().oracle_id;
    let prefix = prefix(oracle).unwrap();
    let shard = || ShardInput {
        prefix,
        bytes: &release.shards[usize::from(prefix)],
    };
    let fragment = || FragmentInput {
        oracle_id: oracle,
        bytes: &release.fragments[&id],
    };
    let check = |shards: &[ShardInput<'_>], fragments: &[FragmentInput<'_>]| {
        load_match_content(MatchParts {
            release: release.root,
            descriptor: &release.descriptor,
            core: &release.core,
            roots: &roots,
            shards,
            fragments,
        })
    };
    assert!(check(&[], &[fragment()]).is_err());
    assert!(check(&[shard()], &[]).is_err());
    assert!(check(&[shard(), shard()], &[fragment()]).is_err());
    assert!(check(&[shard()], &[fragment(), fragment()]).is_err());
    let unused = prefix.wrapping_add(1);
    assert!(
        check(
            &[
                shard(),
                ShardInput {
                    prefix: unused,
                    bytes: &release.shards[usize::from(unused)]
                }
            ],
            &[fragment()]
        )
        .is_err()
    );
    let wrong_roots = BTreeSet::from([CardDefId::from_index(u32::MAX)]);
    assert!(
        load_match_content(MatchParts {
            release: release.root,
            descriptor: &release.descriptor,
            core: &release.core,
            roots: &wrong_roots,
            shards: &[shard()],
            fragments: &[fragment()]
        })
        .is_err()
    );
}

#[test]
fn corrupt_parts_are_refused_before_admission() {
    let (pack, release) = release();
    let id = *roots().first().unwrap();
    let roots = BTreeSet::from([id]);
    let oracle = &pack.catalog.card(id).unwrap().oracle_id;
    let prefix = prefix(oracle).unwrap();
    for part in 0..4 {
        let mut descriptor = release.descriptor.clone();
        let mut core = release.core.clone();
        let mut shard = release.shards[usize::from(prefix)].clone();
        let mut fragment = release.fragments[&id].clone();
        let bytes = match part {
            0 => &mut descriptor,
            1 => &mut core,
            2 => &mut shard,
            _ => &mut fragment,
        };
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        let result = load_match_content(MatchParts {
            release: release.root,
            descriptor: &descriptor,
            core: &core,
            roots: &roots,
            shards: &[ShardInput {
                prefix,
                bytes: &shard,
            }],
            fragments: &[FragmentInput {
                oracle_id: oracle,
                bytes: &fragment,
            }],
        });
        assert!(
            matches!(result, Err(PartsError::HashMismatch)),
            "part {part}"
        );
    }
}

#[test]
fn sparse_reference_validation_checks_presence_instead_of_row_count() {
    let mut loaded = load(&roots()).unwrap();
    let missing = (0..loaded.catalog.costs.index_extent())
        .find(|&id| loaded.catalog.costs.get(id).is_none())
        .unwrap();
    let id = loaded.catalog.faces.first().unwrap().id;
    loaded.catalog.faces[id.index() as usize].mana_cost =
        crate::CostExprId::from_index(u32::try_from(missing).unwrap());
    assert_eq!(
        super::super::catalog::finalize_sparse(&mut loaded.catalog),
        Err(ArtifactError::InvalidReference)
    );
}

#[test]
fn a_proved_fragment_cannot_smuggle_unrelated_program_rows() {
    let (pack, release) = release();
    let id = *roots().first().unwrap();
    let roots = BTreeSet::from([id]);
    let loaded = load(&roots).unwrap();
    let unrelated = pack
        .catalog
        .programs
        .indices()
        .find(|&id| loaded.catalog().programs.get(id).is_none())
        .unwrap();
    let mut descriptor = codec::decode_descriptor(&release.descriptor, release.root).unwrap();
    let core = codec::decode_core(&release.core, descriptor.core).unwrap();
    let original = rows::decode(
        &release.fragments[&id],
        &core.catalog.registries,
        &core.bounds,
    )
    .unwrap();
    let extra = rows::select(
        &pack.catalog,
        &BTreeSet::from([crate::catalog_closure::DefinitionRow::Program(
            crate::ProgramId::from_index(u32::try_from(unrelated).unwrap()),
        )]),
    )
    .unwrap();
    let mut merged = rows::Merge::new(original).unwrap();
    merged.add(extra).unwrap();
    let fragment = rows::encode(&merged.finish().unwrap()).unwrap();
    let oracle = &pack.catalog.card(id).unwrap().oracle_id;
    let prefix = prefix(oracle).unwrap();
    let mut entries = codec::decode_shard(
        &release.shards[usize::from(prefix)],
        descriptor.shards[usize::from(prefix)],
        prefix,
        core.bounds[0],
    )
    .unwrap();
    entries
        .iter_mut()
        .find(|entry| entry.id == id)
        .unwrap()
        .fragment = hash(b"vizier-content-fragment-v1", &fragment);
    let shard = codec::shard(&entries).unwrap();
    descriptor.shards[usize::from(prefix)] = hash(b"vizier-content-index-shard-v1", &shard);
    let descriptor = codec::descriptor(&descriptor);
    let result = load_match_content(MatchParts {
        release: ReleaseRoot(hash(b"vizier-content-release-v1", &descriptor)),
        descriptor: &descriptor,
        core: &release.core,
        roots: &roots,
        shards: &[ShardInput {
            prefix,
            bytes: &shard,
        }],
        fragments: &[FragmentInput {
            oracle_id: oracle,
            bytes: &fragment,
        }],
    });
    assert!(matches!(result, Err(PartsError::ClosureMismatch)));
}

#[test]
fn a_release_above_the_whole_artifact_limit_proves_every_row() {
    let (pack, fitting) = slice_release();
    // A section limit below the catalog section stands for a larger corpus.
    let above = producer::produce_within(&pack, 256, super::super::MAX_ARTIFACT_BYTES).unwrap();
    assert_eq!(
        codec::decode_descriptor(&above.descriptor, above.root)
            .unwrap()
            .artifact,
        None
    );
    assert_ne!(above.root, fitting.root);
    assert_eq!(above.core, fitting.core);
    assert_eq!(above.shards, fitting.shards);
    assert_eq!(above.fragments, fitting.fragments);
    assert_eq!(reassemble_release(&above), Err(PartsError::LimitExceeded));
    prove_release(&above, &pack).unwrap();
    let mut other = pack.clone();
    other.coverage.cards.reverse();
    assert_eq!(prove_release(&above, &other), Err(PartsError::RowMismatch));
}

#[test]
fn a_release_directory_holds_every_part() {
    let (pack, release) = slice_release();
    let directory =
        std::env::temp_dir().join(format!("vizier-release-parts-{}", std::process::id()));
    write_release_directory(&release, &directory).unwrap();
    let files = release_files(&release).unwrap();
    assert_eq!(files.len(), 3 + 256);
    let read = read_release_directory(&directory).unwrap();
    assert_eq!(read.root, release.root);
    prove_release(&read, &pack).unwrap();
    assert_eq!(release_files(&read).unwrap(), files);

    let shard = directory.join("shards/00.bin");
    let mut bytes = std::fs::read(&shard).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&shard, bytes).unwrap();
    assert_eq!(
        read_release_directory(&directory).map(|_| ()),
        Err(PartsError::HashMismatch)
    );
    std::fs::remove_file(&shard).unwrap();
    assert_eq!(
        read_release_directory(&directory).map(|_| ()),
        Err(PartsError::Io(std::io::ErrorKind::NotFound))
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

/// Set `VIZIER_OLD_PACK` and `VIZIER_NEW_PACK` to two packs, such as two
/// revisions of the supported pack, and read the printed counts.
#[test]
#[ignore = "measures two packs that the caller names"]
fn measure_the_bytes_that_new_cards_change() {
    let files = |variable: &str| {
        let path = std::env::var(variable).expect(variable);
        let pack = load_pack(path.as_ref()).unwrap();
        let count = pack.catalog.cards.len();
        (
            count,
            release_files(&produce_release(&pack).unwrap()).unwrap(),
        )
    };
    let (old_cards, old) = files("VIZIER_OLD_PACK");
    let (new_cards, new) = files("VIZIER_NEW_PACK");
    let total: usize = new.values().map(Vec::len).sum();
    let changed: Vec<_> = new
        .iter()
        .filter(|(name, bytes)| old.get(*name) != Some(*bytes))
        .collect();
    let rewritten: usize = changed.iter().map(|(_, bytes)| bytes.len()).sum();
    println!(
        "cards {old_cards} -> {new_cards}: {} of {} files changed, {rewritten} of {total} bytes",
        changed.len(),
        new.len()
    );
}
