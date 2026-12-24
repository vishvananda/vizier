use super::*;
use crate::game::hand_size::{self, CleanupDiscardPlan};
use crate::state::{
    CHOSEN_PLAYER_DESIGNATION, DesignationOccurrenceId, DesignationState, Timestamp,
};

#[path = "draw_observation_composition_tests.rs"]
mod draw_composition;

const LIBRARY_OF_LENG: &str = "867def48-4be8-4056-bcf1-d6b00450b9a3";
const CURSED_RACK: &str = "4f04603f-8f91-405b-b6ac-d2b66f05e32f";
const RANDOM_TWO: &str = "00000000-0000-4000-8000-000000000241";
const TIME_VAULT: &str = "99d4d99d-cf56-45aa-aa39-a250695612f2";
const SINDBAD: &str = "dc81069b-b2cf-44b3-98fc-45bb24b815cb";
const DRAW_DENIAL: &str = "00000000-0000-4000-8000-000000000318";
const REVELATION: &str = "251ff4e4-3be4-424e-8dd7-eb4ede7b415c";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"867def48-4be8-4056-bcf1-d6b00450b9a3","name":"Library of Leng","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"You have no maximum hand size.\nIf an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000241","name":"Random Test","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target player discards two cards at random.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"99d4d99d-cf56-45aa-aa39-a250695612f2","name":"Time Vault","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\nThis artifact doesn't untap during your untap step.\nIf you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact.\n{T}: Take an extra turn after this one.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"4f04603f-8f91-405b-b6ac-d2b66f05e32f","name":"Cursed Rack","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"As this artifact enters, choose an opponent.\nThe chosen player's maximum hand size is four.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"dc81069b-b2cf-44b3-98fc-45bb24b815cb","name":"Sindbad","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human","oracle_text":"{T}: Draw a card and reveal it. If it isn't a land card, discard it.","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
    )
}

fn draw_denial_cards() -> String {
    format!(
        "{}\n{}",
        cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000318","name":"Generic Revealed Draw Denial","layout":"normal","mana_cost":"{3}{U}","type_line":"Enchantment","oracle_text":"Players play with their hands revealed.\nIf a player would draw a card, they reveal it instead. Then any other player may pay 3 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card.","keywords":[],"produced_mana":null}"#,
    )
}

fn resolve_sindbad(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    sindbad: ObjectId,
) -> MagicOutcome {
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: sindbad,
                ability_ordinal: 0,
            },
        },
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("first Sindbad priority pass")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second Sindbad priority pass")
    };
    driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "resolve Sindbad".to_owned(),
    )
}

fn advance_to_cleanup_choice(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingObjectGroupDecision {
    let active = engine.active_player().expect("active player");
    loop {
        if engine.active_flow().turn.phase == PhaseKind::Ending
            && engine.active_flow().turn.step == Some(StepKind::End)
        {
            let PriorityState::Window {
                holder, ref passed, ..
            } = engine.active_flow().priority
            else {
                panic!("end-step priority")
            };
            if passed.is_empty() {
                driver.commit(engine, holder, MagicCommand::PassPriority);
                continue;
            }
            let outcome = driver.submit(
                engine,
                holder,
                MagicCommand::PassPriority,
                "cleanup discard".to_owned(),
            );
            let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
                panic!("cleanup choice: {outcome:?}")
            };
            return decision;
        }
        match engine.active_flow().priority {
            PriorityState::Window { .. } => driver.pass_window(engine),
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => driver.commit(
                    engine,
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => driver.commit(
                    engine,
                    engine.next_player(active),
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
}

#[test]
fn unlimited_hand_size_suppresses_cleanup_discard() {
    let source = cards();
    let first_cards = [
        LIBRARY_OF_LENG,
        BEARS,
        BEARS,
        BEARS,
        BEARS,
        BEARS,
        BEARS,
        BEARS,
        BEARS,
    ];
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId(*b"leng-hand-test01"), &source, &first_cards, &[]);
    for (index, object) in first.iter().skip(1).copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            900 + u64::try_from(index).unwrap(),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        8
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn maximum_hand_size_effects_apply_in_timestamp_order() {
    let source = cards();
    let first_cards = [LIBRARY_OF_LENG, BEARS, BEARS, BEARS, BEARS, BEARS, BEARS];
    let (mut engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"hand-size-order1"),
        &source,
        &first_cards,
        &[CURSED_RACK],
    );
    for (index, object) in first.iter().skip(1).copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            910 + u64::try_from(index).unwrap(),
        );
    }
    let rack = second[0];
    engine
        .state
        .objects_mut()
        .get_mut(rack)
        .expect("rack")
        .designations
        .push(DesignationState {
            id: DesignationOccurrenceId(1),
            kind: CHOSEN_PLAYER_DESIGNATION,
            slot: 0,
            value: TypedValue::Player(PlayerId(1)),
            source: RulesSource::Rule(RuleTag(999)),
            created_at: Timestamp(1),
            duration: Duration::Permanent,
        });
    let latest = engine.state.next_timestamp;
    let ObjectRole::Permanent(library) = &mut engine
        .state
        .objects_mut()
        .get_mut(first[0])
        .expect("library")
        .role
    else {
        panic!("library permanent")
    };
    library.battlefield_timestamp = Timestamp(1);
    let ObjectRole::Permanent(rack_state) =
        &mut engine.state.objects_mut().get_mut(rack).expect("rack").role
    else {
        panic!("rack permanent")
    };
    rack_state.battlefield_timestamp = latest;

    let CleanupDiscardPlan::Choice(choice) = hand_size::plan(&engine).expect("fixed maximum")
    else {
        panic!("Cursed Rack should require cleanup discard")
    };
    assert_eq!((choice.minimum, choice.maximum), (2, 2));

    let ObjectRole::Permanent(library) = &mut engine
        .state
        .objects_mut()
        .get_mut(first[0])
        .expect("library")
        .role
    else {
        panic!("library permanent")
    };
    library.battlefield_timestamp = latest;
    let ObjectRole::Permanent(rack_state) =
        &mut engine.state.objects_mut().get_mut(rack).expect("rack").role
    else {
        panic!("rack permanent")
    };
    rack_state.battlefield_timestamp = Timestamp(1);
    assert!(matches!(
        hand_size::plan(&engine).expect("unlimited maximum"),
        CleanupDiscardPlan::Complete(ref requests) if requests.is_empty()
    ));
}

#[test]
fn ordinary_cleanup_uses_one_simultaneous_turn_based_discard() {
    let source = cards();
    let first_cards = [BEARS, BEARS, BEARS, BEARS, BEARS, BEARS, BEARS, BEARS];
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId(*b"cleanup-test-001"), &source, &first_cards, &[]);
    for (index, object) in first.iter().copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            920 + u64::try_from(index).unwrap(),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    let decision = advance_to_cleanup_choice(&mut engine, &mut driver);
    assert_eq!(decision.kind, crate::ObjectGroupChoiceKind::CleanupDiscard);
    assert_eq!((decision.minimum, decision.maximum), (1, 1));
    let discarded = decision.candidates[0];
    let command = decision.choose(vec![discarded]).expect("cleanup answer");
    let meta = driver.meta(&engine, decision.player);
    let outcome = engine.submit(meta, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.submit(meta, command),
        outcome,
        "resume is idempotent"
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        7
    );
    let transition = engine
        .batches()
        .last()
        .unwrap()
        .events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == discarded),
            _ => None,
        })
        .expect("cleanup discard transition");
    assert_eq!(
        transition.reason,
        crate::state::ZoneMoveReason::Discard(crate::state::DiscardCause::TurnBased)
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn random_effect_discard_offers_one_private_ordered_placement_choice() {
    let source = cards();
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId(*b"leng-random-0001"),
        &source,
        &[RANDOM_TWO],
        &[LIBRARY_OF_LENG, BEARS, BEARS, BEARS],
    );
    move_to_zone(
        &mut engine,
        first[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        950,
    );
    for (index, object) in second.iter().skip(1).copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            951 + u64::try_from(index).unwrap(),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, RANDOM_TWO);
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Player(PlayerId(2)));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("spell priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second spell priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve random discard".to_owned(),
    );
    let MagicOutcome::SuspendedDiscardPlacement(decision) = outcome else {
        panic!("discard placement: {outcome:?}")
    };
    assert_eq!(decision.player, PlayerId(2));
    assert_eq!(decision.cards.len(), 2);
    assert!(engine.project(PlayerId(1)).discard_placement.is_none());
    let witness = engine
        .in_flight
        .as_ref()
        .expect("suspended transaction")
        .random_discard_witnesses
        .first()
        .expect("retained random selection")
        .event
        .clone();
    assert_eq!(witness.selected, decision.cards);
    let graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("chooser graph");
    assert_eq!(graph.stack.len(), 1);
    assert!(graph.resolving.is_none());
    let library_top = vec![decision.cards[1], decision.cards[0]];
    let command = decision
        .choose(library_top.clone())
        .expect("placement answer");
    let meta = driver.meta(&engine, PlayerId(2));
    let outcome = engine.submit(meta, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.submit(meta, command),
        outcome,
        "resume is idempotent"
    );
    assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
        matches!(&event.kind, MagicEventKind::RegionRandomSelection(selection) if selection.as_ref() == &witness)
    }));
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))));
    let top_two = library.iter().rev().take(2).copied().collect::<Vec<_>>();
    let prior_slots = library_top
        .iter()
        .map(|object| object.slot)
        .collect::<Vec<_>>();
    assert_eq!(
        top_two.iter().map(|object| object.slot).collect::<Vec<_>>(),
        prior_slots
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

/// Advances to `player`'s draw-step draw and returns the replacement choice
/// the draw offers, with the player the engine asks for it.
fn draw_step_replacement_choice(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingReplacementDecision {
    driver.finish_turn(engine);
    loop {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("draw-step priority")
        };
        let outcome = driver.submit(
            engine,
            holder,
            MagicCommand::PassPriority,
            format!("advance to the draw {holder:?}"),
        );
        match outcome {
            MagicOutcome::SuspendedReplacement(decision) => return decision,
            MagicOutcome::Committed(_) => {
                assert!(
                    engine.active_flow().turn.phase == PhaseKind::Beginning,
                    "the draw offered no replacement"
                );
            }
            other => panic!("advance to the draw: {other:?}"),
        }
    }
}

/// A revealed-draw denial offers its life payment to another player, shows the
/// drawn card to everyone, and charges exactly the life its Oracle text names.
fn revealed_draw_denial_offers_another_player_the_named_life_cost() {
    fn opponent_hand_size(engine: &MagicEngine) -> usize {
        engine
            .project(PlayerId(2))
            .players
            .into_iter()
            .find(|player| player.id == PlayerId(1))
            .expect("Revelation controller")
            .hand
            .len()
    }
    let source = format!(
        "{}\n{}",
        cards(),
        r#"{"oracle_id":"251ff4e4-3be4-424e-8dd7-eb4ede7b415c","name":"Revelation","layout":"normal","mana_cost":"{G}","type_line":"World Enchantment","oracle_text":"Players play with their hands revealed."}"#
    );
    let (mut revelation_engine, _, _, first, _) = setup_battlefield(
        MatchId(*b"revelation-hand1"),
        &source,
        &[REVELATION, BEARS],
        &[],
    );
    move_to_zone(
        &mut revelation_engine,
        first[1],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        960,
    );
    assert_eq!(
        opponent_hand_size(&revelation_engine),
        1,
        "Revelation reveals the hand"
    );
    move_to_zone(
        &mut revelation_engine,
        first[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        961,
    );
    assert_eq!(
        opponent_hand_size(&revelation_engine),
        0,
        "the hand becomes hidden when Revelation leaves"
    );

    for pay in [false, true] {
        let source = draw_denial_cards();
        let (mut engine, _, mut driver, first, _) = setup_battlefield(
            MatchId(if pay {
                *b"draw-denial-pay1"
            } else {
                *b"draw-denial-keep"
            }),
            &source,
            &[DRAW_DENIAL, BEARS],
            &[],
        );
        let concealed = first[1];
        move_to_zone(
            &mut engine,
            concealed,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            960,
        );
        engine.batches.clear();
        engine.idempotency.clear();
        engine.initial_state = crate::game::share_state(engine.state.clone());
        let initial = engine.state.clone();
        let drawing = PlayerId(2);
        let opponent = engine
            .project(PlayerId(2))
            .players
            .into_iter()
            .find(|state| state.id == PlayerId(1))
            .expect("projected opponent");
        assert_eq!(opponent.hand_size, 1);
        assert_eq!(
            opponent.hand.len(),
            1,
            "revealed hands project every card to every viewer"
        );
        let decision = draw_step_replacement_choice(&mut engine, &mut driver);
        assert_eq!(
            decision.player,
            PlayerId(1),
            "only another player may pay the life"
        );
        let library = engine.location(ZoneKind::Library, Some(drawing));
        let top = *engine.objects_in(library).last().expect("library card");
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert!(
                engine
                    .visible_region_objects(library.region, viewer)
                    .contains(&top),
                "the card is revealed before anyone chooses whether to pay"
            );
        }
        let batches = engine.batches().len();
        let option = u32::from(pay);
        driver.commit(
            &mut engine,
            decision.player,
            decision.choose(option).expect("replacement choice"),
        );
        let drawn = engine.batches()[batches..]
            .iter()
            .flat_map(|batch| &batch.events)
            .find_map(|event| match &event.kind {
                MagicEventKind::CardsDrawn { cards, .. } => cards
                    .transitions
                    .first()
                    .and_then(|transition| transition.successors.first())
                    .map(|successor| successor.object.id),
                _ => None,
            });
        assert_eq!(
            engine.player(PlayerId(1)).expect("payer").life.get(),
            if pay { 17 } else { 20 },
            "the payment costs the life the rule names"
        );
        assert_eq!(
            engine.player(drawing).expect("drawing player").life.get(),
            20
        );
        if pay {
            assert!(drawn.is_none(), "a denied draw never happens");
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(drawing)))
                    .len(),
                1,
                "the denied card goes to its owner's graveyard"
            );
        } else {
            let drawn = drawn.expect("the declined draw happens");
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(drawing)))
                    .contains(&drawn)
            );
            for viewer in [PlayerId(1), PlayerId(2)] {
                assert!(
                    engine
                        .batches()
                        .iter()
                        .flat_map(|batch| &batch.events)
                        .any(|event| matches!(
                            &event.kind,
                            MagicEventKind::ObjectKnowledgeGranted {
                                viewer: event_viewer,
                                grants,
                                ..
                            } if *event_viewer == viewer
                                && grants.iter().any(|grant| grant.object == drawn)
                        )),
                    "every player sees the revealed draw"
                );
            }
        }
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).expect("denial replay"),
            engine.state
        );
    }
}

#[test]
fn sindbad_reveals_the_exact_drawn_card_and_discards_only_nonlands() {
    revealed_draw_denial_offers_another_player_the_named_life_cost();
    for draw_nonland in [false, true] {
        let source = cards();
        let first_cards = if draw_nonland {
            vec![SINDBAD, BEARS]
        } else {
            vec![SINDBAD]
        };
        let (mut engine, _, mut driver, first, _) = setup_battlefield(
            MatchId(if draw_nonland {
                *b"sindbad-nonland1"
            } else {
                *b"sindbad-land-001"
            }),
            &source,
            &first_cards,
            &[],
        );
        let sindbad = first[0];
        if draw_nonland {
            move_to_zone(
                &mut engine,
                first[1],
                ZoneKind::Library,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                970,
            );
        }
        engine.batches.clear();
        engine.idempotency.clear();
        engine.initial_state = crate::game::share_state(engine.state.clone());
        let initial = engine.state.clone();
        let outcome = resolve_sindbad(&mut engine, &mut driver, sindbad);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let revealed = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .find_map(|event| match &event.kind {
                MagicEventKind::CardsDrawn { cards, .. } => cards
                    .transitions
                    .first()
                    .and_then(|transition| transition.successors.first())
                    .map(|successor| successor.object.id),
                _ => None,
            })
            .expect("drawn successor");
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert!(
                engine
                    .batches()
                    .iter()
                    .flat_map(|batch| &batch.events)
                    .any(|event| matches!(
                        &event.kind,
                        MagicEventKind::ObjectKnowledgeGranted {
                            viewer: event_viewer,
                            grants,
                            ..
                        } if *event_viewer == viewer
                            && grants.iter().any(|grant| grant.object == revealed)
                    ))
            );
        }
        if draw_nonland {
            assert!(engine.state.objects().get(revealed).is_none());
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                    .len(),
                1
            );
        } else {
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                    .contains(&revealed)
            );
        }
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).expect("Sindbad replay"),
            engine.state
        );
    }
}

#[test]
fn sindbad_discard_is_still_replaced_by_library_of_leng() {
    let source = cards();
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId(*b"sindbad-leng-001"),
        &source,
        &[SINDBAD, LIBRARY_OF_LENG, BEARS],
        &[],
    );
    move_to_zone(
        &mut engine,
        first[2],
        ZoneKind::Library,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        971,
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let outcome = resolve_sindbad(&mut engine, &mut driver, first[0]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let decision = engine
        .pending_discard_placement_decision()
        .expect("Library of Leng should replace Sindbad's discard");
    assert_eq!(decision.cards.len(), 1);
    let drawn = decision.cards[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose(vec![drawn]).expect("put discard on top"),
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .last()
            .is_some_and(
                |object| engine.card_definition(*object) == engine.pack.id_for_oracle(BEARS)
            )
    );
}

#[test]
fn cleanup_answer_composes_with_a_prospective_turn_replacement() {
    let source = cards();
    let first_cards = [BEARS, BEARS, BEARS, BEARS, BEARS, BEARS, BEARS, BEARS];
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId(*b"cleanup-vault-01"),
        &source,
        &first_cards,
        &[TIME_VAULT],
    );
    for (index, object) in first.iter().copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            980 + u64::try_from(index).unwrap(),
        );
    }
    let ObjectRole::Permanent(vault) =
        &mut engine.state.objects_mut().get_mut(second[0]).unwrap().role
    else {
        panic!("Time Vault permanent")
    };
    vault.tapped = true;
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let cleanup = advance_to_cleanup_choice(&mut engine, &mut driver);
    let outcome = engine.submit(
        driver.meta(&engine, cleanup.player),
        cleanup
            .choose(vec![cleanup.candidates[0]])
            .expect("cleanup answer"),
    );
    let MagicOutcome::SuspendedReplacement(replacement) = outcome else {
        panic!("turn replacement after cleanup: {outcome:?}")
    };
    assert!(matches!(
        crate::game::hand_size::plan(&engine),
        Ok(crate::game::hand_size::CleanupDiscardPlan::Complete(_))
    ));
    let outcome = engine.submit(
        driver.meta(&engine, replacement.player),
        replacement.choose(0).expect("decline Time Vault"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        7
    );
}
