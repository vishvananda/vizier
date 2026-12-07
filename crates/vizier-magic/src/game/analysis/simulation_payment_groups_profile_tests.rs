use super::*;

const OTHER_FOREST: &str = "00000000-0000-0000-0000-000000000901";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-0000-0000-000000000901","name":"Other Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[],"produced_mana":["G"]}"#;

fn aliased_pending(readiness_difference: bool) -> MagicEngine {
    let pack = crate::game::test_support::oracle_fixture_pack(&format!("{CARDS}\n{SOURCE}"));
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let other = pack.id_for_oracle(OTHER_FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let mut cards = vec![forest; 8];
    cards.extend([forest, forest, other, other, bears]);
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([119; 16]),
        [120; 32],
        pack,
        [(PlayerId(1), cards.clone()), (PlayerId(2), cards)],
        5,
    )
    .unwrap();
    let cards = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    for card in cards {
        if live.card_definition(card) != Some(bears) {
            move_card(&mut live, card, ZoneKind::Battlefield);
        }
    }
    make_sources_ready(&mut live);
    if readiness_difference {
        let object = live
            .objects_in(live.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| live.card_definition(*object) == Some(forest))
            .unwrap();
        let crate::state::ObjectRole::Permanent(before) =
            &live.rules_query().object(object).unwrap().role
        else {
            panic!("permanent")
        };
        let mut after = before.clone();
        after.controlled_since = live.state.next_timestamp;
        let event = crate::state::MagicEventKind::PermanentChanged {
            object,
            before: before.clone(),
            after,
            tapped_by: None,
        };
        super::super::super::super::materialize::setup_commit(&mut live, vec![event]).unwrap();
    }
    let object = live.objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        super::super::super::super::simulation_stack_root::submit(
            &mut live,
            PlayerId(1),
            MagicCommand::CastSpell { object }
        )
        .unwrap(),
        MagicOutcome::SuspendedPayment(_)
    ));
    live
}

#[test]
fn simulation_payment_groups_keep_printed_identity_in_every_admitted_profile() {
    let live = aliased_pending(false);
    let hypothesis = true_hypothesis(&live, PlayerId(1), 771);
    for profile in [
        SimulationProfileId::PrintedCombatV1,
        SimulationProfileId::DeclaredPrintedCombatV1,
        SimulationProfileId::DeclaredTapDamageV1,
        SimulationProfileId::DeclaredTargetedSpellsV1,
    ] {
        let observation = if profile == SimulationProfileId::PrintedCombatV1 {
            live.observe_for_simulation(PlayerId(1)).unwrap()
        } else {
            live.observe_for_simulation_with_profile(
                PlayerId(1),
                &hypothesis.declared_decks,
                profile,
            )
            .unwrap()
        };
        let world = ObservedSimulationPosition::import(live.pack.clone(), observation)
            .unwrap()
            .materialize(&hypothesis)
            .unwrap();
        let actions = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
        let groups = world.basic_payment_source_groups(&actions).unwrap();
        assert_eq!(groups.len(), 2);
        assert!(groups.iter().all(|group| group.len() == 2));
        assert_ne!(
            source_definition(&world, &groups[0][0]),
            source_definition(&world, &groups[1][0])
        );
        for group in groups {
            assert_eq!(
                source_definition(&world, &group[0]),
                source_definition(&world, &group[1])
            );
        }
    }
}

/// A basic land played this turn taps for mana like one that was not, so
/// readiness does not keep two otherwise identical lands apart. Keeping them
/// apart doubled every payment on the turn a second land came down.
#[test]
fn simulation_payment_groups_ignore_readiness_of_a_land_that_is_not_a_creature() {
    let live = aliased_pending(true);
    let world = position(&live);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let readiness = observation
        .battlefield
        .iter()
        .filter(|card| card.facts.identity == crate::AnalysisIdentity::Card(forest))
        .map(|card| card.controlled_since_turn_start)
        .collect::<BTreeSet<_>>();
    assert_eq!(readiness, BTreeSet::from([false, true]));
    let actions = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    let groups = world.basic_payment_source_groups(&actions).unwrap();
    assert_eq!(groups.len(), 2);
    for group in &groups {
        assert_eq!(group.len(), 2);
        assert_eq!(
            source_definition(&world, &group[0]),
            source_definition(&world, &group[1])
        );
    }
    assert_ne!(
        source_definition(&world, &groups[0][0]),
        source_definition(&world, &groups[1][0])
    );
}

#[test]
fn simulation_payment_groups_require_current_profile_certification() {
    let live = aliased_pending(false);
    let mut world = position(&live);
    let actions = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    world.planning_certified = false;
    assert!(
        world
            .basic_payment_source_groups(&actions)
            .unwrap()
            .is_empty()
    );
    world.planning_certified = true;
    world.profile = SimulationProfileId::Unsupported;
    assert!(
        world
            .basic_payment_source_groups(&actions)
            .unwrap()
            .is_empty()
    );
}
