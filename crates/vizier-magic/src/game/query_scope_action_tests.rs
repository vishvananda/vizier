use super::*;
use crate::game::random_discard::RandomDiscardWitnessExt as _;
use crate::game::{
    command::BoundaryPlan, discard_replacement, hand_reset, knowledge, life_replacement, loss,
    object_owner, payment::ManaSourcePaymentPlan, trigger_tapped,
};
use crate::state::{EndReason, MagicEventKind, RulesSource};

const DEVICE: &str = "00000000-0000-4000-8000-000000000959";
const DEVICE_SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000959","name":"Scope Rules Device","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"You don't lose the game for having 0 or less life.\nIf you would gain life, draw that many cards instead.\nYou have no maximum hand size.\nIf an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard."}"#;

struct Board {
    engine: MagicEngine,
    parent: FlowAddress,
    watchers: [ObjectId; 2],
    cards: [ObjectId; 2],
}

fn board() -> Board {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{DEVICE_SOURCE}")).unwrap();
    let device = pack.id_for_oracle(DEVICE).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let deck = vec![device, device, forest, forest];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"actions-scope-01"),
        [31; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        4,
    )
    .unwrap();
    let parent = engine.state.active_flow_address();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let devices = hand
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == Some(device))
        .collect::<Vec<_>>();
    let cards = hand
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == Some(forest))
        .collect::<Vec<_>>();
    let a = move_card(&mut engine, devices[0], ZoneKind::Battlefield);
    select_child(&mut engine);
    let b = move_card(&mut engine, devices[1], ZoneKind::Battlefield);
    let child_card = move_card(&mut engine, cards[1], ZoneKind::Hand);
    Board {
        engine,
        parent,
        watchers: [a, b],
        cards: [cards[0], child_card],
    }
}

#[test]
fn tap_planning_checks_scope_before_reading_pending_payment_mutations() {
    let (mut engine, parent, a, b) = effects::board();
    for (query, own, foreign) in [
        (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a, b),
        (engine.rules_query(), b, a),
    ] {
        for target in [
            own,
            foreign,
            ObjectId::from_parts(own.slot, own.generation + 1),
        ] {
            let ObjectRole::Permanent(current) = &query.object(own).unwrap().role else {
                panic!("own permanent");
            };
            let mut tapped = current.clone();
            tapped.set_tapped(true, query.next_timestamp());
            let plan = ManaSourcePaymentPlan {
                mutations: vec![MagicEventKind::PermanentChanged {
                    object: target,
                    before: current.clone(),
                    after: tapped.clone(),
                    tapped_by: None,
                }],
                ..Default::default()
            };
            let mutation =
                trigger_tapped::mutation(query, Some(&plan), &TargetRef::Object(target), false)
                    .unwrap();
            if target == own {
                let Some(MagicEventKind::PermanentChanged { before, after, .. }) = mutation else {
                    panic!("planned untap");
                };
                assert_eq!(before, tapped);
                assert!(!after.tapped);
                let departing = ManaSourcePaymentPlan {
                    zone_change_batches: vec![vec![ZoneChangeRequest::retire(own)]],
                    ..plan
                };
                assert!(
                    trigger_tapped::mutation(
                        query,
                        Some(&departing),
                        &TargetRef::Object(own),
                        false
                    )
                    .unwrap()
                    .is_none()
                );
            } else {
                assert!(mutation.is_none());
            }
        }
    }
    assert!(
        engine
            .set_tapped_mutation(&TargetRef::Object(a), true, None)
            .unwrap()
            .is_none()
    );
    let ObjectRole::Permanent(permanent) = &mut engine.state.objects_mut().get_mut(b).unwrap().role
    else {
        panic!("child permanent");
    };
    permanent.phased_out = true;
    assert!(
        engine
            .set_tapped_mutation(&TargetRef::Object(b), true, None)
            .unwrap()
            .is_none()
    );
}

#[test]
fn scoped_knowledge_and_ownership_proposals_preserve_both_games_and_replay() {
    let Board {
        engine: base,
        parent,
        watchers,
        cards,
    } = board();
    let mut results = Vec::new();
    for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
        let mut engine = base.clone();
        engine.set_execution_mode(mode);
        let mut events = Vec::new();
        for (query, watcher, card, foreign) in [
            (
                RulesQuery::for_engine_flow(&engine, parent).unwrap(),
                watchers[0],
                cards[0],
                cards[1],
            ),
            (engine.rules_query(), watchers[1], cards[1], cards[0]),
        ] {
            let source = RulesSource::Rule(RuleTag(998));
            for object in [
                foreign,
                ObjectId::from_parts(card.slot, card.generation + 1),
            ] {
                assert_eq!(
                    knowledge::objects_mutations(query, &source, &[PlayerId(2)], &[object]),
                    Err(crate::EngineFault::InvalidResolutionEffect)
                );
                assert_eq!(
                    object_owner::change(query, &TargetRef::Object(object), PlayerId(2)),
                    Err(crate::EngineFault::InvalidResolutionEffect)
                );
            }
            assert_eq!(
                knowledge::objects_mutations(query, &source, &[PlayerId(99)], &[card]),
                Err(crate::EngineFault::InvalidResolutionEffect)
            );
            assert_eq!(
                object_owner::change(query, &TargetRef::Object(watcher), PlayerId(99)),
                Err(crate::EngineFault::InvalidResolutionEffect)
            );
            events.extend(
                knowledge::objects_mutations(query, &source, &[PlayerId(2)], &[card]).unwrap(),
            );
            events.extend(
                object_owner::change(query, &TargetRef::Object(watcher), PlayerId(2)).unwrap(),
            );
        }
        committed(&engine.commit(
            meta(&engine, PlayerId(1), 10),
            RulesSource::Rule(RuleTag(998)),
            events,
        ));
        for (query, watcher, card) in [
            (
                RulesQuery::for_engine_flow(&engine, parent).unwrap(),
                watchers[0],
                cards[0],
            ),
            (engine.rules_query(), watchers[1], cards[1]),
        ] {
            assert_eq!(query.owner(watcher), Some(PlayerId(2)));
            let grants = &query.active_game().knowledge.viewers[&PlayerId(2)].object_grants;
            assert_eq!(grants.len(), 1);
            assert_eq!(grants[0].object, card);
            assert_eq!(grants[0].game, query.address().game);
        }
        let replayed =
            MagicEngine::production_replay(base.state.clone(), engine.batches()).unwrap();
        assert_eq!(replayed, engine.state);
        assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
        results.push((engine.state, engine.batches));
    }
    assert_eq!(results[0], results[1]);
}

fn life_gain(game: GameInstanceId, amount: i64) -> MagicEventKind {
    MagicEventKind::LifeChanged {
        game,
        player: PlayerId(1),
        before: 20.into(),
        after: (20 + amount).into(),
    }
}

#[test]
fn life_replacement_keeps_non_gains_and_foreign_gains_in_order() {
    let Board { engine, parent, .. } = board();
    let child = engine.state.active_flow_address();
    let events = vec![
        life_gain(child.game, -3),
        life_gain(parent.game, 5),
        life_gain(child.game, 0),
    ];
    let plan = life_replacement::plan(
        &engine,
        BoundaryPlan {
            before: events.clone(),
            middle: events.clone(),
            post_middle: events.clone(),
            after: events.clone(),
            draws: vec![crate::state::DrawInstruction {
                player: PlayerId(2),
                count: 1,
                observation: None,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    for retained in [plan.before, plan.middle, plan.post_middle, plan.after] {
        assert_eq!(retained, events);
    }
    assert_eq!(plan.draws.len(), 1);
    assert_eq!(plan.draws[0].player, PlayerId(2));
    assert_eq!(plan.draws[0].count, 1);
}

#[test]
fn empty_discard_plan_rejects_unused_answers_and_a_foreign_cursor() {
    use crate::game::in_flight::{InFlightAction, InFlightSubject, RandomDiscardWitness};
    let Board {
        mut engine,
        parent,
        watchers,
        cards,
    } = board();
    let address = engine.state.active_flow_address();
    let mut cursor = InFlightAction::for_discard_placement_choice(
        &engine.state,
        meta(&engine, PlayerId(1), 10),
        PlayerId(1),
        InFlightSubject::TurnBoundary,
        Some(watchers[1]),
        vec![cards[1]],
    )
    .unwrap();
    cursor.select_discard_placement(Vec::new()).unwrap();
    engine.in_flight = Some(cursor);
    assert!(matches!(
        discard_replacement::plan(&engine, BoundaryPlan::default()),
        Err(crate::EngineFault::InvalidInFlightChoices)
    ));
    let witness = RandomDiscardWitness::select(
        &crate::state::RandomDiscardInstruction {
            player: PlayerId(1),
            count: 1,
            cause: crate::state::DiscardCause::Effect,
            library_top: Vec::new(),
            selection: None,
        },
        address.game,
        engine.location(ZoneKind::Hand, Some(PlayerId(1))).region,
        vec![cards[1]],
        engine.state.rng,
    )
    .unwrap()
    .unwrap();
    let cursor = engine.in_flight.as_mut().unwrap();
    cursor.discard_placement_selections.clear();
    cursor.random_discard_witnesses.push(witness);
    cursor.refresh_hash();
    assert!(matches!(
        discard_replacement::plan(&engine, BoundaryPlan::default()),
        Err(crate::EngineFault::InvalidInFlightChoices)
    ));
    let cursor = engine.in_flight.as_mut().unwrap();
    cursor.random_discard_witnesses.clear();
    cursor.address = parent;
    cursor.refresh_hash();
    assert!(matches!(
        discard_replacement::plan(&engine, BoundaryPlan::default()),
        Err(crate::EngineFault::InvalidInFlightCursor)
    ));
    let cursor = engine.in_flight.as_mut().unwrap();
    cursor.address = address;
    cursor.refresh_hash();
    assert!(matches!(
        discard_replacement::plan(&engine, BoundaryPlan::default()),
        Ok(discard_replacement::DiscardReplacementPlan::Complete(_))
    ));
}

#[test]
fn loss_and_life_gain_replacement_do_not_alias_players_between_games() {
    let Board {
        mut engine,
        parent,
        watchers,
        ..
    } = board();
    let child = engine.state.active_flow_address();
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(watchers[1])
        .unwrap()
        .role
    else {
        panic!("child device");
    };
    permanent.phased_out = true;
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    assert!(
        loss::attempt(parent_query, PlayerId(1), EndReason::LifeTotal)
            .unwrap()
            .is_none()
    );
    assert!(
        loss::attempt(parent_query, PlayerId(1), EndReason::EmptyLibrary)
            .unwrap()
            .is_some()
    );
    let loss = loss::attempt(engine.rules_query(), PlayerId(1), EndReason::LifeTotal)
        .unwrap()
        .unwrap();
    assert!(
        matches!(loss, MagicEventKind::ParticipationChanged { game, .. } if game == child.game)
    );
    for query in [parent_query, engine.rules_query()] {
        let events = vec![life_gain(parent.game, 3), life_gain(child.game, 5)];
        let plan = life_replacement::plan(
            query,
            BoundaryPlan {
                before: events.clone(),
                middle: events.clone(),
                post_middle: events.clone(),
                after: events.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        if query.address() == parent {
            assert_eq!(plan.draws.len(), 4);
            assert!(
                plan.draws
                    .iter()
                    .all(|draw| draw.player == PlayerId(1) && draw.count == 3)
            );
            for remaining in [plan.before, plan.middle, plan.post_middle, plan.after] {
                assert_eq!(remaining, vec![life_gain(child.game, 5)]);
            }
        } else {
            assert!(plan.draws.is_empty());
            for remaining in [plan.before, plan.middle, plan.post_middle, plan.after] {
                assert_eq!(remaining, events);
            }
        }
    }
}

#[test]
fn hand_and_discard_planners_ignore_foreign_cards_and_destinations() {
    let Board {
        engine,
        parent,
        watchers,
        cards,
    } = board();
    let mut requests = Vec::new();
    for (query, card, foreign) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            cards[0],
            cards[1],
        ),
        (engine.rules_query(), cards[1], cards[0]),
    ] {
        assert!(discard_replacement::card_in_hand(query, PlayerId(1), card));
        assert_eq!(
            hand_reset::discard_hands(query, &[PlayerId(99)]),
            Err(crate::EngineFault::DrawPlayer)
        );
        assert_eq!(
            hand_reset::move_hands_to_libraries(
                query,
                &[PlayerId(99)],
                vizier_rules::HandLibraryTransfer::HandAndGraveyard
            ),
            Err(crate::EngineFault::DrawPlayer)
        );
        assert!(!discard_replacement::card_in_hand(
            query,
            PlayerId(1),
            foreign
        ));
        assert_eq!(
            discard_replacement::request(query, &ObjectReference::Live(foreign)),
            Err(crate::EngineFault::SpellOwner)
        );
        let request = discard_replacement::request(query, &ObjectReference::Live(card))
            .unwrap()
            .unwrap();
        assert_eq!(
            hand_reset::discard_hands(query, &[PlayerId(1)]).unwrap(),
            vec![request.clone()]
        );
        let library = hand_reset::move_hands_to_libraries(
            query,
            &[PlayerId(1)],
            vizier_rules::HandLibraryTransfer::HandAndGraveyard,
        )
        .unwrap();
        assert_eq!(library.len(), 1);
        assert_eq!(library[0].object, card);
        assert!(
            matches!(library[0].destination, crate::state::ZoneDestination::Move { game, .. } if game == query.address().game)
        );
        requests.push(request);
    }
    let result = discard_replacement::plan(
        &engine,
        BoundaryPlan {
            zone_change_batches: vec![requests.clone()],
            ..Default::default()
        },
    )
    .unwrap();
    let discard_replacement::DiscardReplacementPlan::Choice {
        source,
        cards: selected,
        ..
    } = result
    else {
        panic!("child discard choice");
    };
    assert_eq!(source, watchers[1]);
    assert_eq!(selected, vec![cards[1]]);
    let mut wrong_destination = requests[1].clone();
    let crate::state::ZoneDestination::Move { game, .. } = &mut wrong_destination.destination
    else {
        panic!("discard move");
    };
    *game = parent.game;
    let originals = vec![requests[0].clone(), wrong_destination];
    let result = discard_replacement::plan(
        &engine,
        BoundaryPlan {
            zone_change_batches: vec![originals.clone()],
            ..Default::default()
        },
    )
    .unwrap();
    let discard_replacement::DiscardReplacementPlan::Complete(plan) = result else {
        panic!("foreign moves do not create a child choice");
    };
    assert_eq!(plan.zone_change_batches, vec![originals]);
}

#[test]
fn planned_zone_knowledge_requires_own_transfer_and_canonical_creation() {
    let Board {
        mut engine,
        parent,
        cards,
        ..
    } = board();
    let source = RulesSource::Rule(RuleTag(998));
    let query = engine.rules_query();
    let request = ZoneChangeRequest::move_to(
        cards[1],
        query.address().game,
        query.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(std::slice::from_ref(&request)).unwrap();
    let successor = batch.transitions[0].successors[0].object.id;
    assert_eq!(
        knowledge::objects_mutation(query, &source, PlayerId(2), &[successor]),
        Err(crate::EngineFault::InvalidResolutionEffect)
    );
    let event = knowledge::moved_object_mutation(query, &source, PlayerId(2), &request, successor)
        .unwrap()
        .unwrap();
    let mut foreign = request.clone();
    foreign.object = cards[0];
    assert_eq!(
        knowledge::moved_object_mutation(query, &source, PlayerId(2), &foreign, successor),
        Err(crate::EngineFault::InvalidResolutionEffect)
    );
    foreign = request.clone();
    let crate::state::ZoneDestination::Move { game, .. } = &mut foreign.destination else {
        panic!("move");
    };
    *game = parent.game;
    assert_eq!(
        knowledge::moved_object_mutation(query, &source, PlayerId(2), &foreign, successor),
        Err(crate::EngineFault::InvalidResolutionEffect)
    );
    let before = engine.state.clone();
    let outcome = engine.commit(
        meta(&engine, PlayerId(1), 10),
        source.clone(),
        vec![event.clone()],
    );
    assert!(
        !matches!(outcome, MagicOutcome::Committed(_)),
        "uncreated grant must reject: {outcome:?}"
    );
    assert_eq!(engine.state, before);
    assert!(engine.batches().is_empty());
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 11),
        source,
        vec![MagicEventKind::ZoneChanged(batch), event],
    ));
    assert_eq!(
        MagicEngine::production_replay(before, engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn mass_land_tapping_and_mana_queries_use_the_selected_game() {
    let Board {
        mut engine,
        parent,
        cards,
        ..
    } = board();
    let child = engine.state.active_flow_address();
    let mut lands = Vec::new();
    for (address, card) in [(parent, cards[0]), (child, cards[1])] {
        let query = RulesQuery::for_engine_flow(&engine, address).unwrap();
        let request = ZoneChangeRequest::move_to(
            card,
            address.game,
            query.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            crate::game::actions::permanent(PlayerId(1), query.next_timestamp(), false),
        );
        let batch = engine.zone_batch(&[request]).unwrap();
        lands.push(batch.transitions[0].successors[0].object.id);
        committed(&engine.commit(
            meta(
                &engine,
                PlayerId(1),
                10 + u64::try_from(lands.len()).unwrap(),
            ),
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(batch)],
        ));
    }
    for (query, own, foreign) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            lands[0],
            lands[1],
        ),
        (engine.rules_query(), lands[1], lands[0]),
    ] {
        assert!(!query.effective_mana_ability_definitions(own).is_empty());
        assert!(query.effective_mana_ability_definitions(foreign).is_empty());
        for mana_only in [false, true] {
            let mutations =
                crate::game::target_player_mana::tap_land_mutations(query, PlayerId(1), mana_only)
                    .unwrap();
            assert_eq!(mutations.len(), 1);
            assert!(
                matches!(&mutations[0], MagicEventKind::PermanentChanged { object, before, after, .. }
                if *object == own && !before.tapped && after.tapped)
            );
        }
    }
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(lands[1]).unwrap().role
    else {
        panic!("child land");
    };
    permanent.phased_out = true;
    assert!(
        crate::game::target_player_mana::tap_land_mutations(
            engine.rules_query(),
            PlayerId(1),
            false
        )
        .unwrap()
        .is_empty()
    );
    assert!(
        crate::game::target_player_mana::empty_mana_pool_mutation(
            engine.rules_query(),
            PlayerId(1)
        )
        .unwrap()
        .is_none()
    );
    reset_history(&mut engine);
    let initial = engine.state.clone();
    let source = ObjectReference::Live(lands[1]);
    let resource = crate::game::core_action_plan::resource_mutation(
        engine.rules_query(),
        source,
        PlayerId(1),
        crate::state::ManaKind::Green,
        3,
        &[],
    )
    .unwrap();
    assert!(matches!(resource, MagicEventKind::ManaChanged { game, .. } if game == child.game));
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 20),
        RulesSource::Rule(RuleTag(998)),
        vec![resource],
    ));
    assert!(
        crate::game::target_player_mana::empty_mana_pool_mutation(
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            PlayerId(1),
        )
        .unwrap()
        .is_none()
    );
    let empty = crate::game::target_player_mana::empty_mana_pool_mutation(
        engine.rules_query(),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    assert!(
        matches!(&empty, MagicEventKind::ManaChanged { game, before, after, .. }
        if *game == child.game && before.len() == 1 && after.is_empty())
    );
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 21),
        RulesSource::Rule(RuleTag(998)),
        vec![empty],
    ));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn single_hand_restock_has_only_one_discard_placement() {
    use crate::game::in_flight::{InFlightAction, InFlightSubject};
    let Board { mut engine, .. } = board();
    let player = PlayerId(1);
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let before = engine.objects_in(hand).to_vec();
    let requests = hand_reset::discard_hands(engine.rules_query(), &[player]).unwrap();
    assert!(!requests.is_empty());
    let plan = || BoundaryPlan {
        before_zone_change_batches: vec![requests.clone()],
        ..BoundaryPlan::default()
    };
    let discard_replacement::DiscardReplacementPlan::Choice {
        player: offered_player,
        source,
        cards,
        ..
    } = discard_replacement::plan(&engine, plan()).unwrap()
    else {
        panic!("whole-hand placement should be offered");
    };
    assert_eq!(offered_player, player);
    assert_eq!(
        cards,
        requests
            .iter()
            .map(|request| request.object)
            .collect::<Vec<_>>()
    );
    assert_eq!(engine.objects_in(hand), before.as_slice());

    let mut cursor = InFlightAction::for_discard_placement_choice(
        &engine.state,
        meta(&engine, player, 29),
        player,
        InFlightSubject::TurnBoundary,
        Some(source),
        cards.clone(),
    )
    .unwrap();
    cursor.select_discard_placement(vec![cards[0]]).unwrap();
    engine.in_flight = Some(cursor);
    assert!(matches!(
        discard_replacement::plan(&engine, plan()),
        Ok(discard_replacement::DiscardReplacementPlan::Complete(_))
    ));
    assert_eq!(engine.objects_in(hand), before.as_slice());

    let cursor = engine.in_flight.as_mut().unwrap();
    let correct = cursor.discard_placement_selections[0].clone();
    cursor.discard_placement_selections[0].source = None;
    cursor.refresh_hash();
    assert!(matches!(
        discard_replacement::plan(&engine, plan()),
        Err(crate::EngineFault::InvalidInFlightChoices)
    ));
    let cursor = engine.in_flight.as_mut().unwrap();
    cursor.discard_placement_selections[0] = correct;
    cursor.refresh_hash();

    let cursor = engine.in_flight.as_mut().unwrap();
    let extra = cursor.discard_placement_selections[0].clone();
    cursor.discard_placement_selections.push(extra);
    cursor.refresh_hash();
    assert!(matches!(
        discard_replacement::plan(&engine, plan()),
        Err(crate::EngineFault::InvalidInFlightChoices)
    ));
}
