use super::*;
use crate::{CardPack, MagicEngine};
use vizier_core::{Hash256, MatchId, PlayerId};

const BASIC: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.vzc"
));

fn empty(pack: CardPack) -> MagicEngine {
    MagicEngine::new(
        MatchId([1; 16]),
        [2; 32],
        pack,
        [(PlayerId(1), vec![]), (PlayerId(2), vec![])],
    )
    .unwrap()
}

#[test]
fn analysis_public_full_pack_rejection_does_not_depend_on_visible_cards() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .unwrap();
    let bolt = pack
        .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
        .unwrap();
    let growth = pack
        .id_for_oracle("5748ebf1-24e3-499d-ab7c-c2cebd462a24")
        .unwrap();
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .unwrap();
    let mut observations = Vec::new();
    for card in [forest, bolt, growth] {
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId([1; 16]),
            [2; 32],
            pack.clone(),
            [
                (PlayerId(1), vec![forest, bears]),
                (PlayerId(2), vec![card, bears]),
            ],
            1,
        )
        .unwrap();
        for player in [PlayerId(1), PlayerId(2)] {
            let object =
                engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(player)))[0];
            crate::game::tests::instance_isolation::move_card(
                &mut engine,
                object,
                crate::state::ZoneKind::Battlefield,
            );
        }
        let observation = engine.observe_combat_for_analysis(PlayerId(1)).unwrap();
        assert_eq!(
            ObservedCombatPosition::import(pack.clone(), observation.clone()).unwrap_err(),
            CombatAnalysisError::UnsupportedProfile
        );
        observations.push(observation);
    }
    assert_eq!(observations[0], observations[1]);
    assert_eq!(observations[0], observations[2]);
}

#[test]
fn analysis_custom_public_ruleset_and_format_are_never_admitted() {
    let pack = CardPack::from_artifact(BASIC).unwrap();
    let mut builder = pack.ruleset().to_builder();
    builder
        .register_semantic(vizier_rules::SemanticDescriptor {
            namespace: vizier_rules::SemanticNamespace::Mechanic,
            external_id: "analysis-test-extension".to_owned(),
            schema_version: 1,
            content_hash: Hash256([3; 32]),
            required_capabilities: std::collections::BTreeSet::new(),
        })
        .unwrap();
    let custom = CardPack::from_compiled_catalog(
        pack.catalog().clone(),
        builder.freeze().unwrap(),
        Hash256([4; 32]),
    )
    .unwrap();
    let engine = empty(custom.clone());
    assert_eq!(
        ObservedCombatPosition::import(
            custom,
            engine.observe_combat_for_analysis(PlayerId(1)).unwrap()
        )
        .unwrap_err(),
        CombatAnalysisError::UnsupportedProfile
    );
    for extension in [false, true] {
        let mut engine = empty(pack.clone());
        if extension {
            engine.state.header.extension_hashes.push(Hash256([1; 32]));
        } else {
            engine.state.header.format_hash = Hash256([2; 32]);
        }
        let observation = engine.observe_combat_for_analysis(PlayerId(1)).unwrap();
        assert_eq!(observation.profile, CombatAnalysisProfileId::Unsupported);
        assert_eq!(
            ObservedCombatPosition::import(pack.clone(), observation).unwrap_err(),
            CombatAnalysisError::UnsupportedProfile
        );
    }
}

#[test]
fn analysis_native_import_checks_pins_players_references_and_limits() {
    let pack = CardPack::from_artifact(BASIC).unwrap();
    let observation = empty(pack.clone())
        .observe_combat_for_analysis(PlayerId(1))
        .unwrap();
    let mut bad = observation.clone();
    bad.cardpack_hash = Hash256([9; 32]);
    assert_eq!(
        ObservedCombatPosition::import(pack.clone(), bad).unwrap_err(),
        CombatAnalysisError::CardpackMismatch
    );
    let mut bad = observation.clone();
    bad.viewer = PlayerId(3);
    assert_eq!(
        ObservedCombatPosition::import(pack.clone(), bad).unwrap_err(),
        CombatAnalysisError::InvalidViewer
    );
    let mut bad = observation.clone();
    bad.players[0].id = bad.players[1].id;
    assert_eq!(
        ObservedCombatPosition::import(pack.clone(), bad).unwrap_err(),
        CombatAnalysisError::InvalidPlayers
    );
    let mut bad = observation.clone();
    bad.zones[0].cards = vec![crate::AnalysisCardSlot::Unknown; MAX_COMBAT_ANALYSIS_CARDS + 1];
    assert_eq!(
        ObservedCombatPosition::import(pack.clone(), bad).unwrap_err(),
        CombatAnalysisError::LimitExceeded
    );
    let mut bad = observation;
    let card = crate::AnalysisCardSlot::Known(crate::AnalysisKnownCard {
        handle: AnalysisHandle(1),
        definition: pack.catalog().cards[0].id,
        owner: PlayerId(1),
    });
    bad.zones[0].cards = vec![card.clone(), card];
    assert_eq!(
        ObservedCombatPosition::import(pack, bad).unwrap_err(),
        CombatAnalysisError::InvalidHandle
    );
}

#[test]
fn analysis_existing_v1_remains_uniformly_unavailable() {
    let engine = empty(CardPack::from_artifact(BASIC).unwrap());
    assert_eq!(
        engine
            .observe_for_analysis(PlayerId(1))
            .unwrap()
            .simulation_admission(),
        crate::AnalysisUnavailable::PublicSemanticsIncomplete
    );
    for viewer in [PlayerId(0), PlayerId(3), PlayerId(u32::MAX)] {
        assert!(engine.observe_combat_for_analysis(viewer).is_err());
    }
}

#[test]
fn analysis_shared_semantic_hash_preserves_frozen_artifact_bytes() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/printed-combat.jsonl"
    ));
    let rebuilt = crate::game::test_support::oracle_fixture_artifact(source);
    assert_eq!(rebuilt.as_slice(), BASIC);
}

#[test]
fn analysis_vocabulary_capabilities_and_core_version_are_pinned() {
    let original = CardPack::from_artifact(BASIC).unwrap();
    for changed_core in [false, true] {
        let ruleset = original.ruleset();
        let mut builder =
            vizier_rules::RulesetBuilder::new(ruleset.version() + u32::from(changed_core));
        for capability in ruleset.capabilities() {
            builder.provide_capability(*capability);
        }
        for (id, signature) in ruleset.native_registry().iter() {
            builder.register_native(id, signature.clone()).unwrap();
        }
        for descriptor in ruleset.semantics() {
            let mut descriptor = descriptor.clone();
            if !changed_core && descriptor.namespace == vizier_rules::SemanticNamespace::CardName {
                descriptor
                    .required_capabilities
                    .insert(vizier_rules::Capability::LifeChangeProposal);
            }
            builder.register_semantic(descriptor).unwrap();
        }
        let ruleset = builder.freeze();
        if changed_core {
            assert!(matches!(
                ruleset,
                Err(vizier_rules::RulesetError::UnsupportedVersion(1))
            ));
            continue;
        }
        let pack = CardPack::from_compiled_catalog(
            original.catalog().clone(),
            ruleset.unwrap(),
            Hash256([1; 32]),
        )
        .unwrap();
        let observation = empty(pack.clone())
            .observe_combat_for_analysis(PlayerId(1))
            .unwrap();
        assert_eq!(
            ObservedCombatPosition::import(pack, observation).unwrap_err(),
            CombatAnalysisError::UnsupportedProfile
        );
    }
}
