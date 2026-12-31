use super::*;
use crate::game::{phasing, test_support};
use crate::state::{
    CauseRef, DesignationKindId, DesignationOccurrenceId, DesignationState, Duration,
    EventTransaction, MemoVerification,
};
use crate::{CardPack, ExecutionMode, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, ClientCommandId, MatchId};

struct Fixture {
    engine: MagicEngine,
    bears: Vec<ObjectId>,
    aura: ObjectId,
    hand: ObjectId,
}

fn fixture(unused: usize) -> Fixture {
    let source = concat!(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )),
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad27","name":"Scan Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature","keywords":["Enchant"]}"#
    );
    let pack = CardPack::from_json_lines(source).unwrap();
    let bear = pack.id_for_name("Grizzly Bears").unwrap();
    let aura = pack.id_for_name("Scan Aura").unwrap();
    let land = pack.id_for_name("Mountain").unwrap();
    let card = |definition, zone, owner, attached_to| PuzzleCard {
        definition,
        owner,
        zone,
        attached_to,
        tapped: false,
        plus_one_counters: 0,
    };
    let mut cards = vec![
        card(bear, ZoneKind::Battlefield, PlayerId(1), None),
        card(bear, ZoneKind::Battlefield, PlayerId(1), None),
        card(bear, ZoneKind::Battlefield, PlayerId(2), None),
        card(aura, ZoneKind::Battlefield, PlayerId(2), Some(0)),
        card(land, ZoneKind::Hand, PlayerId(1), None),
    ];
    cards.extend((0..unused).map(|_| card(land, ZoneKind::Library, PlayerId(1), None)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([127; 16]),
        [127; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    engine.execution_mode = ExecutionMode::Search;
    let mut bears = engine
        .state
        .active_objects()
        .filter_map(|(id, _)| (engine.card_definition(id) == Some(bear)).then_some(id))
        .collect::<Vec<_>>();
    bears.sort_unstable();
    let aura = engine
        .state
        .active_objects()
        .find_map(|(id, _)| (engine.card_definition(id) == Some(aura)).then_some(id))
        .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    Fixture {
        engine,
        bears,
        aura,
        hand,
    }
}

fn marker(
    engine: &MagicEngine,
    id: u64,
    kind: DesignationKindId,
    player: PlayerId,
) -> DesignationState {
    DesignationState {
        id: DesignationOccurrenceId(id),
        kind,
        slot: 0,
        value: TypedValue::Player(player),
        source: RulesSource::Rule(RuleTag(998)),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    }
}

fn commit(engine: &mut MagicEngine, mutations: Vec<MagicEventKind>) {
    let mode = engine.execution_mode;
    engine.execution_mode = ExecutionMode::Production;
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(10_000 + engine.state.next_transaction.0),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        mutations,
    );
    engine.execution_mode = mode;
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn designate(engine: &mut MagicEngine, object: ObjectId, after: Vec<DesignationState>) {
    let before = engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .designations
        .clone();
    commit(
        engine,
        vec![MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after: after.into(),
        }],
    );
}

fn phase_out(engine: &mut MagicEngine, targets: &[ObjectId], player: PlayerId) {
    let mutations = phasing::phase_out_until_next_turn_mutations(engine, targets, player).unwrap();
    commit(engine, mutations);
}

fn assert_same(engine: &MagicEngine) {
    let _verify = MemoVerification::enter();
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            engine.clear_upkeep_combat_history(player),
            engine.clear_upkeep_combat_history_reference(player)
        );
        assert_eq!(
            phasing::next_turn_phase_in_mutations(&engine.state, player),
            phasing::next_turn_phase_in_reference(&engine.state, player)
        );
    }
}

#[test]
fn upkeep_block_history_reads_the_requested_players_window() {
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::ObjectReference;

    let mut f = fixture(0);
    let object = f.bears[0];
    let controller = f.engine.controller(object).expect("creature controller");
    let other = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .find(|player| *player != controller)
        .expect("other player");
    let history = marker(&f.engine, 500, BLOCKED_SINCE_UPKEEP_DESIGNATION, other);
    designate(&mut f.engine, object, vec![history]);
    let subject = ObjectReference::Live(object);
    let query = f.engine.rules_query();
    assert_eq!(
        query.object_blocked_or_was_blocked_since_last_upkeep(&subject, other),
        Some(true)
    );
    assert_eq!(
        query.object_blocked_or_was_blocked_since_last_upkeep(&subject, controller),
        Some(false)
    );
}

#[test]
fn upkeep_retains_other_players_and_unrelated_markers_in_object_order() {
    let mut f = fixture(8);
    let matching = marker(
        &f.engine,
        501,
        BLOCKED_SINCE_UPKEEP_DESIGNATION,
        PlayerId(1),
    );
    let other = marker(
        &f.engine,
        502,
        BLOCKED_SINCE_UPKEEP_DESIGNATION,
        PlayerId(2),
    );
    let unrelated = marker(&f.engine, 503, DesignationKindId(991), PlayerId(1));
    let matching_again = DesignationState {
        id: DesignationOccurrenceId(504),
        ..matching.clone()
    };
    for object in [f.hand, f.bears[2], f.bears[0]] {
        designate(
            &mut f.engine,
            object,
            vec![
                other.clone(),
                matching.clone(),
                unrelated.clone(),
                matching_again.clone(),
            ],
        );
    }
    designate(&mut f.engine, f.bears[1], vec![unrelated.clone()]);
    assert_same(&f.engine);
    let mutations = f.engine.clear_upkeep_combat_history(PlayerId(1));
    let mut expected_ids = vec![f.hand, f.bears[2], f.bears[0]];
    expected_ids.sort_unstable();
    assert_eq!(mutations.len(), expected_ids.len());
    for (mutation, expected) in mutations.iter().zip(expected_ids) {
        let MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        } = mutation
        else {
            panic!("designation event")
        };
        assert_eq!(*object, expected);
        assert_eq!(
            before.as_slice(),
            &[
                other.clone(),
                matching.clone(),
                unrelated.clone(),
                matching_again.clone()
            ]
        );
        assert_eq!(after.as_slice(), &[other.clone(), unrelated.clone()]);
    }
    commit(&mut f.engine, mutations);
    assert!(f.engine.clear_upkeep_combat_history(PlayerId(1)).is_empty());
    assert_eq!(f.engine.clear_upkeep_combat_history(PlayerId(2)).len(), 3);
    assert_same(&f.engine);
}

#[test]
fn phase_in_keeps_attachment_order_and_player_specific_selection() {
    let mut f = fixture(8);
    phase_out(&mut f.engine, &[f.bears[0]], PlayerId(1));
    phase_out(&mut f.engine, &[f.bears[2]], PlayerId(2));
    assert_same(&f.engine);
    let mutations = phasing::next_turn_phase_in_mutations(&f.engine.state, PlayerId(1)).unwrap();
    let mut expected_ids = vec![f.bears[0], f.aura];
    expected_ids.sort_unstable();
    let actual_ids = mutations
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::PermanentChanged { object, .. } => Some(*object),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(actual_ids, expected_ids);
    let mut restored = MagicEngine::from_serialization_record(
        f.engine.pack.clone(),
        f.engine.serialization_record(),
    )
    .unwrap();
    restored.execution_mode = ExecutionMode::Search;
    assert_same(&restored);
    assert_eq!(
        phasing::next_turn_phase_in_mutations(&restored.state, PlayerId(1)).unwrap(),
        mutations
    );
    commit(&mut restored, mutations);
    assert!(
        phasing::next_turn_phase_in_mutations(&restored.state, PlayerId(1))
            .unwrap()
            .is_empty()
    );
    assert!(
        !phasing::next_turn_phase_in_mutations(&f.engine.state, PlayerId(1))
            .unwrap()
            .is_empty()
    );
    assert_same(&restored);
    assert_same(&f.engine);
}

#[test]
fn phase_in_ignores_unphased_and_nonpermanent_designated_objects() {
    let mut f = fixture(8);
    // Selection-only fixture: these markers intentionally do not describe a
    // legal phase-out. The old predicate must still skip both object roles.
    let marker = marker(&f.engine, 601, phasing::NEXT_TURN_PHASE_IN, PlayerId(1));
    for object in [f.hand, f.bears[0]] {
        f.engine
            .state
            .objects_mut()
            .get_mut(object)
            .unwrap()
            .designations
            .push(marker.clone());
    }
    assert_same(&f.engine);
    assert!(
        phasing::next_turn_phase_in_mutations(&f.engine.state, PlayerId(1))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn rollback_discards_staged_markers_after_warming_the_candidate_index() {
    let mut f = fixture(8);
    assert_same(&f.engine);
    let before = f.engine.state.clone();
    let mutations =
        phasing::phase_out_until_next_turn_mutations(&f.engine, &[f.bears[0]], PlayerId(1))
            .unwrap();
    {
        let mut transaction = EventTransaction::new_production(&mut f.engine.state, 128);
        for kind in mutations {
            let event = crate::game::command::boundary_event(
                transaction.state(),
                RulesSource::Rule(RuleTag(998)),
                CauseRef::Rule(RuleTag(998)),
                None,
                kind,
            );
            transaction.stage(&event).unwrap();
        }
        let _verify = MemoVerification::enter();
        assert!(
            !phasing::next_turn_phase_in_mutations(transaction.state(), PlayerId(1))
                .unwrap()
                .is_empty()
        );
        // Dropping an ordinary transaction restores all staged state and
        // advances invalidation even though the staged index was queried.
    }
    assert_eq!(f.engine.state, before);
    assert_same(&f.engine);
    assert!(
        phasing::next_turn_phase_in_mutations(&f.engine.state, PlayerId(1))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn fork_slot_reuse_and_expired_change_logs_keep_complete_candidates() {
    let mut f = fixture(32);
    let history = marker(
        &f.engine,
        701,
        BLOCKED_SINCE_UPKEEP_DESIGNATION,
        PlayerId(1),
    );
    designate(&mut f.engine, f.bears[1], vec![history.clone()]);
    assert_same(&f.engine);
    let parent = f.engine.clone();
    test_support::move_to_zone(
        &mut f.engine,
        f.bears[1],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    assert!(f.engine.state.objects().get(f.bears[1]).is_none());
    let successor = f
        .engine
        .objects_in(f.engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    assert_same(&f.engine);
    test_support::move_to_zone(
        &mut f.engine,
        successor,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        901,
    );
    let reused = f
        .engine
        .objects_in(f.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|id| id.slot == f.bears[1].slot)
        .expect("departed slot reused");
    assert_ne!(reused, f.bears[1]);
    designate(&mut f.engine, reused, vec![history]);
    let game = f.engine.state.active_game_id();
    f.engine.state.objects_with_designations_in(game);
    for _ in 0..16 {
        // A mutable access ages the bounded change log even when the value is
        // unchanged, forcing the index's complete fallback on its next read.
        assert!(f.engine.state.objects_mut().get_mut(f.hand).is_some());
    }
    assert_same(&f.engine);
    assert_same(&parent);
    assert_eq!(f.engine.clear_upkeep_combat_history(PlayerId(1)).len(), 1);
    assert_eq!(parent.clear_upkeep_combat_history(PlayerId(1)).len(), 1);
}

#[test]
fn selected_game_excludes_parent_markers_for_the_same_player() {
    let mut f = fixture(8);
    let history = marker(
        &f.engine,
        751,
        BLOCKED_SINCE_UPKEEP_DESIGNATION,
        PlayerId(1),
    );
    designate(&mut f.engine, f.bears[1], vec![history.clone()]);
    phase_out(&mut f.engine, &[f.bears[0]], PlayerId(1));
    assert_same(&f.engine);
    let parent = f.engine.clone();
    crate::game::tests::instance_isolation::select_child(&mut f.engine);
    assert_same(&f.engine);
    assert!(f.engine.clear_upkeep_combat_history(PlayerId(1)).is_empty());
    assert!(
        phasing::next_turn_phase_in_mutations(&f.engine.state, PlayerId(1))
            .unwrap()
            .is_empty()
    );
    let child_object = crate::game::tests::instance_isolation::move_card(
        &mut f.engine,
        f.hand,
        ZoneKind::Battlefield,
    );
    designate(&mut f.engine, child_object, vec![history]);
    phase_out(&mut f.engine, &[child_object], PlayerId(1));
    assert_same(&f.engine);
    assert!(matches!(
        f.engine.clear_upkeep_combat_history(PlayerId(1)).as_slice(),
        [MagicEventKind::ObjectDesignationsChanged { object, .. }] if *object == child_object
    ));
    assert_same(&parent);
}

#[test]
fn warm_queries_scale_with_marked_objects_instead_of_unused_libraries() {
    for unused in [0, 32, 240] {
        let mut f = fixture(unused);
        phase_out(&mut f.engine, &[f.bears[0]], PlayerId(1));
        let history = marker(
            &f.engine,
            801,
            BLOCKED_SINCE_UPKEEP_DESIGNATION,
            PlayerId(1),
        );
        designate(&mut f.engine, f.bears[1], vec![history]);
        let unrelated = marker(&f.engine, 802, DesignationKindId(991), PlayerId(2));
        designate(&mut f.engine, f.bears[2], vec![unrelated]);
        assert_same(&f.engine);
        crate::state::profile::begin_transition_counts();
        #[cfg(feature = "scan-profiling")]
        crate::state::scan_profile::begin();
        for _ in 0..16 {
            assert_eq!(f.engine.clear_upkeep_combat_history(PlayerId(1)).len(), 1);
            assert!(
                !phasing::next_turn_phase_in_mutations(&f.engine.state, PlayerId(1))
                    .unwrap()
                    .is_empty()
            );
        }
        #[cfg(feature = "scan-profiling")]
        assert_eq!(
            crate::state::scan_profile::finish()
                .iter()
                .map(|row| row.counts.rows_visited)
                .sum::<u64>(),
            0
        );
        let counts = crate::state::profile::finish_transition_counts();
        assert_eq!(counts.upkeep_history_queries, 16);
        assert_eq!(counts.phase_in_queries, 16);
        assert_eq!(counts.upkeep_history_candidates, 64);
        assert_eq!(counts.phase_in_candidates, 64);
        assert_eq!(counts.upkeep_history_reference_objects, 0);
        assert_eq!(counts.phase_in_reference_objects, 0);
        crate::state::profile::begin_transition_counts();
        for _ in 0..16 {
            f.engine.clear_upkeep_combat_history_reference(PlayerId(1));
            phasing::next_turn_phase_in_reference(&f.engine.state, PlayerId(1)).unwrap();
        }
        let full = crate::state::profile::finish_transition_counts();
        assert_eq!(full.upkeep_history_reference_objects, (unused + 5) * 16);
        assert_eq!(full.phase_in_reference_objects, (unused + 5) * 16);
    }
}
