//! Production draw replacements and completed discard requests survive roots.
use std::sync::OnceLock;

use super::{projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticDiscardPlacementOrigin, SemanticPendingSubject, Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[derive(Clone, Copy, Debug)]
enum Request {
    Observation,
    Discard,
    Selection,
    EvaluatedSelection,
}

fn object(engine: &MagicEngine, name: &str, zone: ZoneKind) -> ObjectId {
    engine
        .objects_in(engine.location(zone, (zone != ZoneKind::Battlefield).then_some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == engine.pack.id_for_name(name))
        .unwrap()
}

fn pending(request: Request, twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-draw-requests.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let mut cards = Vec::new();
    let mut add = |name, player, zone, count| {
        cards.extend(std::iter::repeat_n(
            PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner: player,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            },
            count,
        ));
    };
    let name = match request {
        Request::Discard => "Bazaar of Baghdad",
        Request::Observation | Request::Selection | Request::EvaluatedSelection => {
            "Observation Device"
        }
    };
    add(name, PlayerId(1), ZoneKind::Battlefield, 1);
    add("Discard Library", PlayerId(1), ZoneKind::Battlefield, 1);
    add("Observation Fodder", PlayerId(1), ZoneKind::Hand, 2);
    add("Forest", PlayerId(1), ZoneKind::Hand, 1);
    add("Observation Fodder", PlayerId(1), ZoneKind::Library, 8);
    let hidden = if twin { "Mountain" } else { "Forest" };
    add(hidden, PlayerId(2), ZoneKind::Hand, 2);
    add(hidden, PlayerId(2), ZoneKind::Library, 8);
    if matches!(request, Request::Selection | Request::EvaluatedSelection) {
        add(
            "Library Selection Device",
            PlayerId(1),
            ZoneKind::Battlefield,
            1,
        );
        add("Observation Mana", PlayerId(1), ZoneKind::Battlefield, 1);
        add("Recipient Draw Proof", PlayerId(1), ZoneKind::Hand, 1);
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([229; 16]),
        [230; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    if matches!(request, Request::Selection | Request::EvaluatedSelection) {
        let activation = engine
            .available_mana_abilities(PlayerId(1))
            .into_iter()
            .next()
            .unwrap();
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation },
        );
        let source = object(&engine, "Library Selection Device", ZoneKind::Battlefield);
        let MagicOutcome::SuspendedVariables(choice) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        ) else {
            panic!("selection X");
        };
        driver.commit(&mut engine, PlayerId(1), choice.choose_x(2.into()).unwrap());
        driver.resolve(&mut engine);
        if matches!(request, Request::Selection) {
            let spell = object(&engine, "Recipient Draw Proof", ZoneKind::Hand);
            driver.cast_target(&mut engine, PlayerId(1), spell, Target::Player(PlayerId(1)));
        } else {
            let source = object(&engine, "Observation Device", ZoneKind::Battlefield);
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source,
                        ability_ordinal: 0,
                    },
                },
            );
        }
    } else {
        let source = object(&engine, name, ZoneKind::Battlefield);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
    }
    driver.pass_holder(&mut engine);
    let holder = engine.priority_holder().unwrap();
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        String::new(),
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "{outcome:?}"
    );
    if matches!(request, Request::Discard) {
        for _ in 0..3 {
            let choice = engine.pending_object_choice_decision().unwrap();
            let outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                choice.choose(choice.candidates[0]).unwrap(),
                String::new(),
            );
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::SuspendedObjectChoice(_)
                        | MagicOutcome::SuspendedDiscardPlacement(_)
                        | MagicOutcome::Committed(_)
                ),
                "{outcome:?}"
            );
        }
    }
    engine
}

fn roots(engine: &MagicEngine, request: Request) -> (MagicEngine, MagicEngine) {
    let player = projected_view(engine, PlayerId(1));
    let graph = player.recipient().graph();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([231; 16]),
        [232; 32],
        engine.pack.clone(),
        graph,
        &truth(engine, graph),
    )
    .unwrap_or_else(|error| panic!("complete draw-request {request:?}: {error:?}"));
    let (context, _) = Context::semantic_seed(&root, &bindings, PlayerId(1)).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        graph,
        player.recipient().knowledge(),
        player.recipient().rights(),
    )
    .unwrap();
    let (cost, cost_bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([231; 16]),
        [232; 32],
        engine.pack.clone(),
        graph,
        &facts,
    )
    .unwrap_or_else(|error| panic!("sparse draw-request {request:?}: {error:?}"));
    cost.validate_cost_query_regions().unwrap();
    let (cost_context, _) = Context::semantic_seed(&cost, &cost_bindings, PlayerId(1)).unwrap();
    assert_eq!(super::super::export(&cost, &cost_context).unwrap(), *graph);
    (root, cost)
}

fn answer(engine: &mut MagicEngine) {
    let mut driver = Driver::new();
    driver.checkpoint(engine);
    for _ in 0..2 {
        if let Some(cursor) = &engine.in_flight {
            driver.next_command = cursor.meta.command_id.0;
        }
        if let Some(choice) = engine.pending_discard_placement_decision() {
            driver.commit(
                engine,
                PlayerId(1),
                choice.choose(choice.cards.clone()).unwrap(),
            );
        } else if let Some(choice) = engine.pending_object_group_decision() {
            driver.commit(
                engine,
                PlayerId(1),
                choice.choose(vec![choice.candidates[1]]).unwrap(),
            );
        } else {
            break;
        }
    }
    assert!(engine.pending_discard_placement_decision().is_none());
    assert!(engine.pending_object_group_decision().is_none());
}

#[test]
fn draw_requests_rebuild_in_both_roots_without_reapplying_draws() {
    for request in [
        Request::Observation,
        Request::Discard,
        Request::Selection,
        Request::EvaluatedSelection,
    ] {
        let mut engine = pending(request, false);
        let (mut root, cost) = roots(&engine, request);
        let count = |candidate: &MagicEngine, zone| {
            candidate
                .objects_in(candidate.location(zone, Some(PlayerId(1))))
                .len()
        };
        assert_eq!(count(&cost, ZoneKind::Hand), count(&engine, ZoneKind::Hand));
        // Cost roots retain current facts, including unknown library counts,
        // but their query domain is ephemeral and cannot certify a future
        // library reorder or a complete native checkpoint.
        for candidate in [&mut engine, &mut root] {
            answer(candidate);
        }
        assert_eq!(
            projected_view(&root, PlayerId(1)).recipient().graph(),
            projected_view(&engine, PlayerId(1)).recipient().graph()
        );
        for zone in [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Graveyard] {
            assert_eq!(
                count(&root, zone),
                count(&engine, zone),
                "complete {request:?} {zone:?}"
            );
        }
    }
}

#[test]
fn draw_requests_hide_other_hands_and_library_twins() {
    for request in [
        Request::Observation,
        Request::Discard,
        Request::Selection,
        Request::EvaluatedSelection,
    ] {
        let engine = pending(request, false);
        let twin = pending(request, true);
        assert_eq!(
            projected_view(&engine, PlayerId(1)),
            projected_view(&twin, PlayerId(1))
        );
        let opponent = projected_view(&engine, PlayerId(2));
        assert!(
            opponent
                .recipient()
                .graph()
                .pending_discard_placement
                .is_none()
        );
        assert!(opponent.recipient().graph().pending_object_group.is_none());
        assert!(opponent.recipient().graph().visible_library.is_empty());
    }
}

#[test]
fn draw_observation_refuses_another_hand_card_or_provenance() {
    let engine = pending(Request::Observation, false);
    let player = projected_view(&engine, PlayerId(1));
    let graph = player.recipient().graph();
    assert_eq!(
        graph.pending_discard_placement.as_ref().unwrap().origin,
        SemanticDiscardPlacementOrigin::DrawObservation
    );
    for mutation in 0..6 {
        let mut invalid = graph.clone();
        let choice = invalid.pending_discard_placement.as_mut().unwrap();
        match mutation {
            0 => {
                choice.cards = vec![
                    graph
                        .recipient_hand
                        .iter()
                        .find(|row| !choice.cards.contains(&row.handle))
                        .unwrap()
                        .handle,
                ];
            }
            1 => choice.cards.push(choice.cards[0]),
            2 => choice.origin = SemanticDiscardPlacementOrigin::EvaluatedDiscard,
            3 => choice.decision_player = PlayerId(2),
            4 => choice.random_count = 1,
            5 => {
                choice.subject = SemanticPendingSubject::ResolutionSpell(match choice.subject {
                    SemanticPendingSubject::ResolutionAbility(handle) => handle,
                    SemanticPendingSubject::Cast(_)
                    | SemanticPendingSubject::CastBack(_)
                    | SemanticPendingSubject::CastFace { .. }
                    | SemanticPendingSubject::ResolutionSpell(_)
                    | SemanticPendingSubject::ReturnEntry(_)
                    | SemanticPendingSubject::RetainedResolutionAbility(_)
                    | SemanticPendingSubject::SpecialAction(_)
                    | SemanticPendingSubject::ActivatedAbility { .. }
                    | SemanticPendingSubject::CombatDeclaration
                    | SemanticPendingSubject::TurnBoundary => panic!("ability"),
                });
            }
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([233; 16]),
                [234; 32],
                engine.pack.clone(),
                &invalid,
                &truth(&engine, graph)
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}

#[test]
fn draw_selection_requires_exact_inspected_top_positions() {
    let engine = pending(Request::Selection, false);
    let player = projected_view(&engine, PlayerId(1));
    let graph = player.recipient().graph();
    assert_eq!(graph.visible_library.len(), 2);
    for mutation in 0..6 {
        let mut invalid = graph.clone();
        let choice = invalid.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.candidates.reverse(),
            1 => {
                choice.candidates.pop();
            }
            2 => choice.maximum = 2,
            3 => invalid.visible_library[0].depth = 7,
            4 => choice.decision_player = PlayerId(2),
            5 => {
                let crate::SemanticPriorityState::Window { passed, .. } = &mut invalid.priority
                else {
                    panic!("pending pass window");
                };
                passed.clear();
            }
            _ => unreachable!(),
        }
        if mutation != 5 {
            assert!(
                crate::RecipientCheckpoint::new(
                    player.recipient().knowledge().clone(),
                    invalid.clone(),
                    player.recipient().rights().clone(),
                )
                .is_err(),
                "checkpoint forgery {mutation}"
            );
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([233; 16]),
                [234; 32],
                engine.pack.clone(),
                &invalid,
                &truth(&engine, graph)
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}
