use super::*;
use crate::game::test_support::{Driver, object_in, recipient_truth};
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicOutcome, SemanticIncarnation, SemanticTriggerCapture, Target,
};
use vizier_core::{MatchId, ObjectId};

const DISCARD: &str = "00000000-0000-4000-8000-000000008281";
const MAD: &str = "00000000-0000-4000-8000-000000008282";
const SPARE: &str = "00000000-0000-4000-8000-000000008283";
const LAND: &str = "00000000-0000-4000-8000-000000008284";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008281","name":"Public Discard Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player discards a card."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008282","name":"Public Madness Creature","layout":"normal","mana_cost":"{5}","type_line":"Creature — Vampire","oracle_text":"Madness {0}","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008283","name":"Unrelated Hidden Card","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008284","name":"Public Cost Land","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":""}"#,
);

fn announced() -> (MagicEngine, LastKnownId, ObjectId) {
    announced_with_cost("0")
}

fn announced_with_cost(cost: &str) -> (MagicEngine, LastKnownId, ObjectId) {
    let source = CARDS.replace("Madness {0}", &format!("Madness {{{cost}}}"));
    let pack = CardPack::from_json_lines(&source).unwrap();
    let cards = [(DISCARD, 1), (MAD, 1), (SPARE, 1), (SPARE, 2), (LAND, 1)]
        .map(|(oracle, owner)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(owner),
            zone: if oracle == LAND {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Hand
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([228; 16]),
        [228; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DISCARD);
    let mad = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, MAD);
    let mut driver = Driver::new();
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Player(PlayerId(1)));
    advance_to_choice(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    let command = if let Some(choice) = engine.pending_object_choice_decision() {
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: mad,
        }
    } else {
        let choice = engine
            .pending_object_group_decision()
            .expect("discard subset");
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![mad],
        }
    };
    driver.next_command = engine.pending_command_id().expect("discard command").0;
    driver.commit(&mut engine, PlayerId(1), command);
    let stack = *engine.stack_objects().last().unwrap();
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("Madness trigger");
    };
    let ObjectReference::LastKnown(retained) = ability.source else {
        panic!("discard capture");
    };
    (engine, retained, stack)
}

fn finish(engine: &mut MagicEngine, cast: bool) {
    let mut driver = Driver::new();
    driver.next_command = 1_000;
    driver.checkpoint(engine);
    advance_to_choice(engine, &mut driver);
    let choice = engine
        .pending_object_choice_decision()
        .expect("Madness decision");
    let command = if cast {
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: choice.candidates[0],
        }
    } else {
        MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
        }
    };
    driver.next_command = engine.pending_command_id().expect("Madness command").0;
    driver.commit(engine, choice.player, command);
}

fn advance_to_choice(engine: &mut MagicEngine, driver: &mut Driver) {
    for _ in 0..8 {
        if engine.pending_object_choice_decision().is_some()
            || engine.pending_object_group_decision().is_some()
        {
            return;
        }
        let outcome = driver.pass_holder(engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "advance: {outcome:?}"
        );
    }
    panic!("choice did not arrive");
}

#[test]
fn madness_payment_preserves_transaction_player_and_rejects_missing_instruction() {
    crate::game::madness_foundation_tests::madness_target_choice_preserves_caster_after_checkpoint(
    );
    let (mut engine, _, _) = announced_with_cost("1");
    let mut driver = Driver::new();
    driver.next_command = 2_000;
    advance_to_choice(&mut engine, &mut driver);
    let choice = engine.pending_object_choice_decision().unwrap();
    driver.next_command = engine.pending_command_id().unwrap().0;
    let outcome = driver.submit(
        &mut engine,
        choice.player,
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: choice.candidates[0],
        },
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    driver.checkpoint(&engine);
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let payment = graph.pending_payment.as_ref().unwrap();
    assert_eq!(payment.decision_player, viewer);
    assert_ne!(payment.command_player, payment.decision_player);
    let hypothesis = recipient_truth(&engine, &graph);
    let root = MagicEngine::from_semantic_graph(
        MatchId([233; 16]),
        [233; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("independent instructed payment");
    let cursor = root.in_flight.as_ref().unwrap();
    assert_eq!(cursor.meta.player, payment.command_player);
    assert_eq!(cursor.decision_player, payment.decision_player);
    assert_eq!(
        root.pending_payment_requirements(),
        engine.pending_payment_requirements()
    );
    for missing_instruction in [false, true] {
        let mut denied = graph.clone();
        if missing_instruction {
            denied.stack.clear();
        } else {
            denied.pending_payment.as_mut().unwrap().decision_player = payment.command_player;
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([234; 16]),
                [234; 32],
                engine.pack.clone(),
                &denied,
                &hypothesis,
            )
            .is_err()
        );
    }
}

#[test]
fn madness_disclosure_keeps_private_captures_isolated_and_rebuilds_both_roots() {
    let (engine, retained, _) = announced();
    assert!(engine.public_discard_trigger_snapshot(retained));
    assert!(!engine.public_discard_cost_snapshot(retained));
    assert!(!engine.public_discard_source_snapshot(retained));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let snapshot = graph
            .snapshots
            .iter()
            .find(|snapshot| {
                snapshot.representation.card_definition() == engine.pack.id_for_oracle(MAD)
            })
            .unwrap();
        assert!(matches!(
            snapshot.incarnation,
            SemanticIncarnation::Departed(_)
        ));
        assert!(graph.visible_other_hands.is_empty());
        // Madness has an implicit resolving-context dependency even though
        // its action has no explicit object operand. Its disclosure/grant
        // must retain the exact discarded capture, never an unused slot.
        let mut forged = graph.clone();
        let capture = &mut forged
            .stack
            .iter_mut()
            .find_map(|entry| entry.references.triggered.as_mut())
            .unwrap()
            .captures;
        assert!(matches!(
            capture.as_slice(),
            [SemanticTriggerCapture::Object(_)]
        ));
        *capture = vec![SemanticTriggerCapture::UnusedObject];
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([235; 16]),
                [235; 32],
                engine.pack.clone(),
                &forged,
                &recipient_truth(&engine, &graph),
            )
            .is_err()
        );
        let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([229; 16]),
            [229; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(&engine, &graph),
        )
        .expect("fresh Madness root");
        for cast in [false, true] {
            let mut native = engine.clone();
            let mut rebuilt = root.clone();
            finish(&mut native, cast);
            finish(&mut rebuilt, cast);
            assert!(native.public_discard_trigger_snapshot(retained));
            for owner in [PlayerId(1), PlayerId(2)] {
                for zone in [
                    ZoneKind::Hand,
                    ZoneKind::Graveyard,
                    ZoneKind::Exile,
                    ZoneKind::Stack,
                ] {
                    let scope =
                        (!matches!(zone, ZoneKind::Exile | ZoneKind::Stack)).then_some(owner);
                    assert_eq!(
                        native.objects_in(native.location(zone, scope)).len(),
                        rebuilt.objects_in(rebuilt.location(zone, scope)).len(),
                        "{viewer:?} {cast} {zone:?}"
                    );
                }
                native.semantic_reference_graph(owner).unwrap();
                rebuilt.semantic_reference_graph(owner).unwrap();
            }
        }
    }
}

#[test]
fn madness_source_grant_rejects_malformed_announcements_and_modified_captures() {
    let (engine, retained, stack) = announced();
    for mutation in 0..6 {
        let mut denied = engine.clone();
        let ObjectRole::StackAbility(ability) =
            &mut denied.state.objects_mut().get_mut(stack).unwrap().role
        else {
            panic!("trigger");
        };
        match mutation {
            0 => ability.kind = StackAbilityKind::Activated,
            1 => ability.owner = PlayerId(2),
            2 => ability.controller = PlayerId(2),
            3 => ability.captured = vec![TypedValue::Bool(true)],
            4 => ability.program = vizier_content_magic::ProgramId::from_index(u32::MAX),
            5 => ability.definition = vizier_content_magic::AbilityDefId::from_index(u32::MAX),
            _ => unreachable!("bounded mutation"),
        }
        assert!(!denied.public_discard_trigger_snapshot(retained));
        assert!(
            denied
                .recipient_retained_state(PlayerId(2), retained)
                .is_none()
        );
        assert!(denied.semantic_reference_graph(PlayerId(2)).is_err());
    }
    let mut modified = engine.clone();
    std::sync::Arc::make_mut(&mut modified.state.last_known).edit(retained, |snapshot| {
        snapshot.object.location = engine.location(ZoneKind::Battlefield, None);
    });
    assert!(!modified.public_discard_trigger_snapshot(retained));
    let mut retired = engine;
    finish(&mut retired, false);
    let announcements = retired
        .state
        .last_known
        .iter()
        .filter_map(|(id, snapshot)| {
            matches!(snapshot.object.role, ObjectRole::StackAbility(_)).then_some(id)
        })
        .collect::<Vec<_>>();
    for id in announcements {
        std::sync::Arc::make_mut(&mut retired.state.last_known).edit(id, |snapshot| {
            snapshot.visibility = VisibilityScope::Private;
        });
    }
    assert!(!retired.public_discard_trigger_snapshot(retained));
    assert!(
        retired
            .recipient_retained_state(PlayerId(2), retained)
            .is_none()
    );
}
