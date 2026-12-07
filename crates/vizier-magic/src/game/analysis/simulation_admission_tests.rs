use super::*;
use crate::game::analysis::MAX_COMBAT_ANALYSIS_CARDS;
use vizier_core::{Hash256, PlayerId};

const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const COUNTER: &str = "cc187110-1148-4090-bbb8-e205694a39f5";

fn pack() -> CardPack {
    CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap()
}

fn decks(definitions: Vec<CardDefId>) -> Vec<SimulationDecklist> {
    vec![
        SimulationDecklist {
            player: PlayerId(1),
            definitions: definitions.clone(),
        },
        SimulationDecklist {
            player: PlayerId(2),
            definitions,
        },
    ]
}

#[test]
fn simulation_admission_uses_whole_inventory_and_preserves_old_profiles() {
    let pack = pack();
    let all = decks(pack.catalog().cards.iter().map(|card| card.id).collect());
    let report = SimulationProfileId::DeclaredTargetedSpellsV1
        .audit_decks(&pack, &all)
        .unwrap();
    assert!(report.admitted && report.profile_supported);
    assert!(report.unsupported_definitions.is_empty());
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let counter = pack.id_for_oracle(COUNTER).unwrap();
    let mixed = decks(vec![forest, counter, bolt, bolt]);
    for profile in [
        SimulationProfileId::DeclaredPrintedCombatV1,
        SimulationProfileId::DeclaredTapDamageV1,
    ] {
        let report = profile.audit_decks(&pack, &mixed).unwrap();
        assert!(!report.admitted && report.profile_supported);
        let expected = BTreeSet::from([bolt, counter])
            .into_iter()
            .collect::<Vec<_>>();
        assert_eq!(report.unsupported_definitions, expected);
        assert!(
            profile
                .audit_decks(&pack, &decks(vec![forest]))
                .unwrap()
                .admitted
        );
    }
}

#[test]
fn simulation_admission_reports_unsupported_v8_mechanics_without_dropping_copies() {
    let source = format!(
        "{}\n{}",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/analysis/targeted-spells.jsonl"
        )),
        r#"{"oracle_id":"837182db-1bf3-4a2c-bd01-1af9d9873561","name":"Unsummon","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand.","colors":["U"]}"#
    );
    let pack = crate::game::test_support::oracle_fixture_pack(&source);
    let bounce = pack
        .id_for_oracle("837182db-1bf3-4a2c-bd01-1af9d9873561")
        .unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let mut declared = decks(vec![bounce, forest, bounce]);
    let original = declared.clone();
    let profile = SimulationProfileId::DeclaredTargetedSpellsV1;
    let report = profile.audit_decks(&pack, &declared).unwrap();
    assert!(!report.admitted && report.profile_supported);
    assert_eq!(report.unsupported_definitions, vec![bounce]);
    assert_eq!(declared, original);
    declared.reverse();
    for deck in &mut declared {
        deck.definitions.reverse();
    }
    assert_eq!(profile.audit_decks(&pack, &declared).unwrap(), report);
}

#[test]
fn simulation_admission_rejects_invalid_inventory_before_probing_definitions() {
    let pack = pack();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let valid = decks(vec![forest]);
    let mut same_player = valid.clone();
    same_player[1].player = same_player[0].player;
    let mut zero_player = valid.clone();
    zero_player[0].player = PlayerId(0);
    let oversized = decks(vec![forest; MAX_COMBAT_ANALYSIS_CARDS / 2 + 1]);
    let mut oversized_single = decks(Vec::new());
    oversized_single[0].definitions = vec![forest; MAX_COMBAT_ANALYSIS_CARDS + 1];
    for invalid in [
        Vec::new(),
        valid[..1].to_vec(),
        same_player,
        zero_player,
        oversized,
        oversized_single,
        decks(vec![CardDefId::from_index(u32::MAX)]),
    ] {
        assert_eq!(
            SimulationProfileId::DeclaredTargetedSpellsV1.audit_decks(&pack, &invalid),
            Err(SimulationError::InvalidObservation)
        );
    }
    let boundary = decks(vec![forest; MAX_COMBAT_ANALYSIS_CARDS / 2]);
    assert!(
        SimulationProfileId::DeclaredTargetedSpellsV1
            .audit_decks(&pack, &boundary)
            .unwrap()
            .admitted
    );
}

#[test]
fn simulation_admission_does_not_blame_cards_for_unsupported_profile_selection() {
    let pack = pack();
    let declared = decks(vec![pack.id_for_oracle(FOREST).unwrap()]);
    for profile in [
        SimulationProfileId::PrintedCombatV1,
        SimulationProfileId::Unsupported,
    ] {
        assert_eq!(
            profile.audit_decks(&pack, &declared).unwrap(),
            SimulationAdmissionReport {
                admitted: false,
                profile_supported: false,
                unsupported_definitions: Vec::new(),
            }
        );
    }
}

#[test]
fn simulation_admission_reports_global_rules_failure_separately() {
    let original = pack();
    let ruleset = original.ruleset();
    let mut builder = vizier_rules::RulesetBuilder::new(ruleset.version());
    for capability in ruleset.capabilities() {
        builder.provide_capability(*capability);
    }
    for (id, signature) in ruleset.native_registry().iter() {
        builder.register_native(id, signature.clone()).unwrap();
    }
    for descriptor in ruleset.semantics() {
        let mut descriptor = descriptor.clone();
        if descriptor.namespace == vizier_rules::SemanticNamespace::CardName {
            descriptor
                .required_capabilities
                .insert(vizier_rules::Capability::LifeChangeProposal);
        }
        builder.register_semantic(descriptor).unwrap();
    }
    let changed = CardPack::from_compiled_catalog(
        original.catalog().clone(),
        builder.freeze().unwrap(),
        Hash256([92; 32]),
    )
    .unwrap();
    let declared = decks(vec![changed.id_for_oracle(FOREST).unwrap()]);
    let report = SimulationProfileId::DeclaredTargetedSpellsV1
        .audit_decks(&changed, &declared)
        .unwrap();
    assert!(!report.admitted && !report.profile_supported);
    assert!(report.unsupported_definitions.is_empty());
}

#[test]
fn simulation_admission_includes_the_production_unit_mana_gate() {
    let original = pack();
    let forest = original.id_for_oracle(FOREST).unwrap();
    let program = original.abilities(forest)[0].programs.resolution.unwrap();
    let mut catalog = original.catalog().clone();
    let vizier_rules::Operation::ConstInt { value, .. } =
        &mut catalog.programs[usize::try_from(program.index()).unwrap()].operations[1]
    else {
        panic!("mana amount constant");
    };
    *value = 2;
    let changed =
        CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), Hash256([93; 32]))
            .unwrap();
    let profile = SimulationProfileId::DeclaredTargetedSpellsV1;
    simulation_inventory::validate_profile(&changed, profile, &BTreeSet::from([forest])).unwrap();
    let report = profile.audit_decks(&changed, &decks(vec![forest])).unwrap();
    assert!(!report.admitted && report.profile_supported);
    assert_eq!(report.unsupported_definitions, vec![forest]);
}
