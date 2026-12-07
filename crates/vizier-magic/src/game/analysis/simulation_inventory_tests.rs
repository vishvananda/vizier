use super::*;
use crate::bot_search::sample_hypothesis;

fn fixture(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let deck = vec![
        forest, bears, forest, bears, forest, bears, forest, forest, bears,
    ];
    let declared = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .collect::<Vec<_>>();
    let mut hidden = deck.clone();
    if twin {
        hidden[..6].reverse();
        // Deliberately violate the caller's prior inside a hidden zone. The
        // observer must not inspect that fact for admission: analysis is
        // conditional on the explicit public prior in both twins.
        hidden[0] = pack
            .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
            .unwrap();
    }
    let live = MagicEngine::new_with_opening_hands(
        MatchId([if twin { 22 } else { 21 }; 16]),
        [if twin { 24 } else { 23 }; 32],
        pack,
        [(PlayerId(1), hidden.clone()), (PlayerId(2), hidden)],
        3,
    )
    .unwrap();
    (live, declared)
}

fn imported(live: &MagicEngine, decks: &[SimulationDecklist]) -> HypotheticalPosition {
    let observation = live
        .observe_for_simulation_with_decks(PlayerId(1), decks)
        .unwrap();
    let assumed = sample_hypothesis(&live.pack, &observation, decks, [71; 32], 41).unwrap();
    ObservedSimulationPosition::import(live.pack.clone(), observation)
        .unwrap()
        .materialize(&assumed)
        .unwrap()
}

#[test]
fn simulation_declared_inventory_runs_in_full_catalog_without_widening_v2() {
    let (mut live, decks) = fixture(false);
    assert!(matches!(
        live.simulation_root(PlayerId(1)),
        Err(SimulationError::UnsupportedProfile)
    ));
    assert!(matches!(
        ObservedCombatPosition::import(
            live.pack.clone(),
            live.observe_combat_for_analysis(PlayerId(1)).unwrap()
        ),
        Err(CombatAnalysisError::UnsupportedProfile)
    ));
    let root = live
        .simulation_root_with_decks(PlayerId(1), &decks)
        .unwrap();
    assert_eq!(
        root.observation().profile,
        SimulationProfileId::DeclaredPrintedCombatV1
    );
    assert!(root.observation().declared_prior_commitment().is_some());
    let world = imported(&live, &decks);
    let action = world
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .unwrap();
    let dispatched = crate::game::test_support::dispatch(
        &root,
        &live,
        &action,
        (ActorId(1), ClientCommandId(63)),
    );
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::Committed(_)
    ));
    let child = apply(&world, &action);
    assert_eq!(
        child.simulation_export(PlayerId(1)).unwrap().observation,
        live.observe_for_simulation_with_decks(PlayerId(1), &decks)
            .unwrap()
    );
    assert_eq!(child.prior_commitment, world.prior_commitment);
    assert!(!child.declared_decks.is_empty());
}

#[test]
fn simulation_declared_inventory_hidden_twins_do_not_scan_actual_decks() {
    let (left, prior) = fixture(false);
    let (right, _) = fixture(true);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            left.observe_for_simulation_with_decks(viewer, &prior)
                .unwrap(),
            right
                .observe_for_simulation_with_decks(viewer, &prior)
                .unwrap()
        );
    }
    let a = imported(&left, &prior);
    let b = imported(&right, &prior);
    assert_eq!(
        a.information_key(PlayerId(1)),
        b.information_key(PlayerId(1))
    );
    assert_eq!(
        a.legal_actions(64).unwrap().actions,
        b.legal_actions(64).unwrap().actions
    );
    assert!(
        right
            .simulation_root_with_decks(PlayerId(1), &prior)
            .is_ok()
    );
}

#[test]
fn simulation_declared_inventory_rejects_unsupported_prior_and_changed_hypothesis() {
    let (live, decks) = fixture(false);
    let mut unsupported = decks.clone();
    unsupported[1].definitions[0] = live
        .pack
        .id_for_oracle("5ba73182-30a7-4bad-9cb6-c0feecc2db33")
        .unwrap();
    assert!(matches!(
        live.simulation_root_with_decks(PlayerId(1), &unsupported),
        Err(SimulationError::UnsupportedProfile)
    ));
    let observation = live
        .observe_for_simulation_with_decks(PlayerId(1), &decks)
        .unwrap();
    let mut malformed = observation.clone();
    malformed.declared_decks[0].definitions.pop();
    assert!(ObservedSimulationPosition::import(live.pack.clone(), malformed).is_err());
    let mut malformed = observation.clone();
    malformed.declared_decks.reverse();
    assert!(ObservedSimulationPosition::import(live.pack.clone(), malformed).is_err());
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation.clone()).unwrap();
    let mut assumption = sample_hypothesis(&live.pack, &observation, &decks, [71; 32], 41).unwrap();
    assumption.declared_decks[0].definitions.pop();
    assert!(root.materialize(&assumption).is_err());
    let mut too_large = decks;
    for deck in &mut too_large {
        deck.definitions
            .resize(MAX_COMBAT_ANALYSIS_CARDS / 2 + 1, deck.definitions[0]);
    }
    assert!(
        live.observe_for_simulation_with_decks(PlayerId(1), &too_large)
            .is_err()
    );
}

#[test]
fn simulation_declared_inventory_rejects_tampered_reachable_mana_capability() {
    let (live, decks) = fixture(false);
    let original = live.pack.ruleset();
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let mechanic = live.pack.abilities(forest)[0].mechanic;
    let mut builder = vizier_rules::RulesetBuilder::new(original.version());
    for capability in original.capabilities() {
        builder.provide_capability(*capability);
    }
    for (id, signature) in original.native_registry().iter() {
        builder.register_native(id, signature.clone()).unwrap();
    }
    for descriptor in original.semantics() {
        let mut descriptor = descriptor.clone();
        if descriptor.namespace == vizier_rules::SemanticNamespace::Mechanic
            && live
                .pack
                .catalog()
                .registries
                .mechanics
                .id_for(&descriptor.external_id)
                == Some(mechanic)
        {
            descriptor
                .required_capabilities
                .insert(vizier_rules::Capability::LifeChangeProposal);
        }
        builder.register_semantic(descriptor).unwrap();
    }
    let pack = CardPack::from_compiled_catalog(
        live.pack.catalog().clone(),
        builder.freeze().unwrap(),
        vizier_core::Hash256([51; 32]),
    )
    .unwrap();
    let mut observation = live
        .observe_for_simulation_with_decks(PlayerId(1), &decks)
        .unwrap();
    observation.cardpack_hash = pack.canonical_hash();
    assert!(matches!(
        ObservedSimulationPosition::import(pack, observation),
        Err(SimulationError::UnsupportedProfile)
    ));
}
