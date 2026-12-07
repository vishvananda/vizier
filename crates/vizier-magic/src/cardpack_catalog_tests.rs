#[test]
fn typed_catalog_admission_caches_verified_reports_and_rejects_invalid_programs() {
    use crate::state::profile::{begin_transition_counts, finish_transition_counts};
    super::static_restrictions::tests::selected_restrictions_keep_their_subject_instead_of_leaking_to_source_or_controller();
    super::flash::tests::printed_flash_grants_instant_timing_to_any_card_type();
    super::split::assert_split_halves_keep_distinct_costs_types_and_spell_programs();
    crate::state::room_doors::tests::full_unlock_observes_each_crossing_once_in_either_order();
    crate::state::room_doors::tests::simultaneous_unlock_and_new_incarnation_do_not_duplicate_observations();
    let ruleset = vizier_content_magic_compiler::default_ruleset().unwrap();
    let card = vizier_content_magic_compiler::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_json_line(
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000331","name":"Generic Catalog Bolt","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Generic Catalog Bolt deals 2 damage to any target."}"#,
                &ruleset,
            )
            .unwrap();
    let model = vizier_content_magic_compiler::compile_catalog(
        &ruleset,
        vec![card],
        None,
        vizier_content_magic_compiler::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    begin_transition_counts();
    let pack = super::CardPack::from_compiled_catalog(
        model.catalog.clone(),
        model.ruleset.clone(),
        model.canonical_hash,
    )
    .unwrap();
    let loaded = finish_transition_counts();
    assert_eq!(
        loaded.programs_verified_at_load,
        model.catalog.programs.len()
    );
    // Sparse storage must not enter the existing dense execution caches,
    // even when an otherwise unchanged prefix qualifies for fast admission.
    let mut sparse = model.catalog.clone();
    let mut rows = sparse
        .programs
        .indexed()
        .map(|(id, row)| (id, row.clone()))
        .collect::<Vec<_>>();
    rows.push((sparse.programs.len() + 10, sparse.programs[0].clone()));
    sparse.programs = vizier_content_magic::CatalogTable::from_indexed(rows)
        .unwrap()
        .into();
    assert!(sparse.extends_without_relinking(pack.catalog()));
    assert!(matches!(
        super::CardPack::from_compiled_catalog(
            sparse.clone(),
            model.ruleset.clone(),
            model.canonical_hash
        ),
        Err(super::CardPackError::Catalog(
            vizier_content_magic::CatalogError::InvalidReference
        ))
    ));
    assert!(matches!(
        super::CardPack::from_compiled_catalog_extending(
            &pack,
            sparse,
            model.ruleset.clone(),
            model.canonical_hash
        ),
        Err(super::CardPackError::Catalog(
            vizier_content_magic::CatalogError::InvalidReference
        ))
    ));
    for (index, program) in model.catalog.programs.iter().enumerate() {
        let id = vizier_content_magic::ProgramId::from_index(u32::try_from(index).unwrap());
        let expected = model.ruleset.verify(program).unwrap();
        begin_transition_counts();
        assert_eq!(pack.verified_program(id), Some((program, expected)));
        assert_eq!(pack.verified_program(id), Some((program, expected)));
        let lookups = finish_transition_counts();
        assert_eq!(lookups.programs_verified_at_load, 0);
        assert_eq!(lookups.programs_verified_during_evaluation, 0);
    }
    let mut invalid = model.catalog;
    invalid.programs[0].required_capabilities.clear();
    assert!(
        super::CardPack::from_compiled_catalog(invalid, model.ruleset, model.canonical_hash)
            .is_err()
    );
}

#[test]
fn subgame_pack_uses_normal_source_and_artifact_admission() {
    let source = include_str!("../../../fixtures/cards/subgame.jsonl");
    let pack = super::CardPack::from_json_lines(source).expect("normal source admission");
    assert!(
        pack.ruleset()
            .capabilities()
            .contains(&vizier_rules::Capability::Subgames)
    );
    let artifact = super::CardPack::from_artifact(include_bytes!(
        "../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("normal artifact admission");
    assert!(
        artifact
            .catalog()
            .abilities
            .iter()
            .any(|ability| ability.resolution_subgame.is_some())
    );
}
use std::error::Error;

use super::{CardPack, CardPackError};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const ARTIFACT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/vertical-slice.vzc"
));

#[test]
fn checked_artifact_loads_without_source_compilation() {
    use crate::state::profile::{begin_transition_counts, finish_transition_counts};

    begin_transition_counts();
    let pack = CardPack::from_artifact(ARTIFACT).expect("checked artifact");
    let load_counts = finish_transition_counts();
    let loaded = vizier_content_magic::load_cardpack(ARTIFACT).expect("same checked artifact");
    assert_eq!(pack.catalog().cards.len(), 11);
    assert_eq!(
        pack.canonical_hash(),
        vizier_content_magic::artifact_hash(ARTIFACT)
    );
    assert_eq!(
        load_counts.programs_verified_at_load,
        loaded.catalog.programs.len()
    );
    for (index, program) in loaded.catalog.programs.iter().enumerate() {
        let id = vizier_content_magic::ProgramId::from_index(u32::try_from(index).unwrap());
        let expected = loaded.ruleset.verify(program).unwrap();
        assert_eq!(pack.verified_program(id), Some((program, expected)));
    }
}

#[test]
fn canonical_names_round_trip_through_definitions() {
    let pack = CardPack::from_artifact(ARTIFACT).expect("checked artifact");
    let definition = pack.id_for_name("Lightning Bolt").expect("Bolt name");

    assert_eq!(pack.name_for_definition(definition), Some("Lightning Bolt"));
    assert!(pack.id_for_name("lightning bolt").is_none());
}

#[test]
fn artifact_failure_preserves_the_loader_source() {
    let error = CardPack::from_artifact(b"broken").expect_err("invalid cardpack artifact");
    assert!(matches!(&error, CardPackError::Artifact(_)));
    assert!(error.source().is_some());
    assert!(!crate::discovery_artifact_test::unsupported_pack_version(
        &error
    ));
    let unsupported = CardPackError::Artifact(
        vizier_content_magic::ArtifactError::UnsupportedArtifactVersion(89),
    );
    assert!(crate::discovery_artifact_test::unsupported_pack_version(
        &unsupported
    ));
}

#[test]
fn cardpack_keeps_complete_registered_characteristics() {
    let pack = CardPack::from_json_lines(CARDS).expect("vertical card pack");
    let bolt = pack
        .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
        .expect("Lightning Bolt Oracle ID");
    let plains = pack
        .id_for_oracle("bc71ebf6-2056-41f7-be35-b2e5c34afa99")
        .expect("Plains Oracle ID");
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .expect("Grizzly Bears Oracle ID");

    assert_eq!(pack.get(bolt).expect("definition").id, bolt);
    assert!(pack.is_card_type(bolt, "Instant"));
    assert!(pack.has_supertype(plains, "Basic"));
    assert!(pack.has_subtype(plains, "Plains"));
    assert_eq!(pack.base_power_toughness(bears), Some((2, 2)));
    assert!(!pack.abilities(bolt).is_empty());
}

#[test]
fn intrinsic_basic_land_mana_is_available_without_source_annotation() {
    crate::game::assert_companion_contract();
    super::companion::tests::mana_symbols_are_compared_per_card_and_without_flattening();
    super::companion::tests::split_costs_combine_but_modal_back_faces_do_not_contribute();
    super::companion::tests::nonland_mana_value_conditions_include_zero_and_ignore_lands();
    super::companion::tests::maximum_permanent_mana_value_does_not_restrict_instants();
    super::companion::tests::creature_subtype_condition_includes_changeling_and_ignores_noncreatures();
    super::companion::tests::distinct_names_counts_copies_and_exempts_lands();
    super::companion::tests::common_card_type_is_one_intersection_across_the_whole_nonland_deck();
    super::companion::tests::activated_ability_condition_includes_intrinsic_land_mana_and_ignores_instants();
    super::companion::tests::additional_deck_cards_uses_the_formats_minimum_and_checks_overflow();
    super::companion::tests::unknown_definitions_are_errors_even_for_a_size_only_condition();

    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000099","name":"Test Plains","layout":"normal","type_line":"Basic Land — Plains"}"#;
    let pack = CardPack::from_json_lines(source).expect("basic land pack");
    let plains = pack.id_for_name("Test Plains").expect("basic land");

    assert_eq!(
        pack.produced_mana_kinds(plains),
        vec![crate::state::ManaKind::White]
    );
    crate::cardpack_generic_hybrid_assertions::generic_hybrid_cost_has_colored_and_generic_interpretations();
    super::cost_options::hybrid_tests::oracle_hybrid_order_lowers_to_canonical_payment_order();
}

#[test]
fn each_basic_land_type_adds_a_distinct_mana_ability() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000098","name":"Test Tundra","layout":"normal","type_line":"Land — Plains Island"}"#;
    let pack = CardPack::from_json_lines(source).expect("dual land pack");
    let tundra = pack.id_for_name("Test Tundra").expect("dual land");
    let abilities = pack.mana_ability_definitions(tundra);

    assert_eq!(
        pack.produced_mana_kinds(tundra),
        vec![crate::state::ManaKind::White, crate::state::ManaKind::Blue]
    );
    assert_eq!(
        abilities
            .into_iter()
            .map(|ability| ability.ordinal)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
}

#[test]
fn entry_counter_replacements_accumulate_by_kind() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000097","name":"Double Clockwork Entry","layout":"normal","type_line":"Artifact Creature — Beast","oracle_text":"This creature enters with seven +1/+0 counters on it.\nThis creature enters with seven +1/+0 counters on it.","power":"0","toughness":"4"}"#;
    let pack = CardPack::from_json_lines(source).expect("entry-counter card pack");
    let definition = pack.id_for_name("Double Clockwork Entry").expect("card");

    assert_eq!(
        pack.entry_counters(definition)
            .expect("entry counters")
            .get(&crate::game::PLUS_ONE_PLUS_ZERO_COUNTER)
            .copied(),
        Some(14_i64.into())
    );
}

#[test]
fn variable_entry_counters_use_the_cast_spells_chosen_x() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000096","name":"Variable Counter Entry","layout":"normal","mana_cost":"{X}","type_line":"Creature — Hydra","oracle_text":"This creature enters with X +1/+1 counters on it.","power":"0","toughness":"1"}"#;
    let pack = CardPack::from_json_lines(source).expect("variable entry-counter card pack");
    let definition = pack.id_for_name("Variable Counter Entry").expect("card");

    assert_eq!(
        pack.entry_counters_with_chosen_x(definition, Some(3_i64.into()))
            .expect("entry counters")
            .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
            .copied(),
        Some(3_i64.into())
    );
    assert!(
        pack.entry_counters(definition)
            .expect("non-spell entry counters")
            .is_empty(),
        "an entering copy or non-spell has no chosen X"
    );
}

#[test]
fn complete_catalog_hash_is_deterministic_and_semantic() {
    let first = CardPack::from_json_lines(CARDS).expect("first card pack");
    let second = CardPack::from_json_lines(CARDS).expect("second card pack");
    let renamed = CardPack::from_json_lines(&CARDS.replace("Grizzly Bears", "Runeclaw Bears"))
        .expect("renamed card pack");

    assert_eq!(first.canonical_hash(), second.canonical_hash());
    assert_ne!(first.canonical_hash(), renamed.canonical_hash());
}
