//! First Responder's end-step trigger across independent recipient roots.
use crate::common::{issued, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{DecisionValue, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RESPONDER: &str = "8f5aed57-d0f3-4fa8-826c-0d94fa143f08";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SOURCES: &str = r#"{"oracle_id":"8f5aed57-d0f3-4fa8-826c-0d94fa143f08","name":"First Responder","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Ogre Citizen","oracle_text":"Vigilance\nAt the beginning of your end step, you may return another creature you control to its owner's hand, then put a number of +1/+1 counters equal to that creature's power on this creature.","power":"3","toughness":"3","colors":["G"],"keywords":["Vigilance"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","colors":["G"]}
{"oracle_id":"bc71ebf6-2056-41f7-be35-b2e5c34afa99","name":"Plains","layout":"normal","mana_cost":"","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","colors":[],"produced_mana":["W"]}"#;

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (RESPONDER, A, ZoneKind::Battlefield, 0),
        (BEAR, A, ZoneKind::Battlefield, 3),
        (BEAR, B, ZoneKind::Battlefield, 0),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (PLAINS, player, ZoneKind::Library, 0),
            8,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([218; 16]),
        [218; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn pair(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "First Responder", stage);
        let result = root(game, viewer);
        if viewer == B
            && (game.pending_value_decision().is_some()
                || game.pending_object_group_decision().is_some())
        {
            assert!(
                matches!(result, Err(SimulationError::IncompleteKnowledge)),
                "concealed continuation for {viewer:?} at {stage}"
            );
        } else {
            result.unwrap_or_else(|error| {
                panic!("independent root for {viewer:?} at {stage}: {error:?}")
            });
        }
    }
}

#[test]
fn first_responder_end_step_trigger_recipient_roots() {
    let mut game = fixture();
    pair(&game, "initial");
    let mut id = 1;
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let stack = flow
            .objects_in(flow.location(ZoneKind::Stack, None).unwrap())
            .unwrap();
        if flow.flow().turn.player.active() == Some(A)
            && flow.flow().turn.step == Some(StepKind::End)
            && stack.len() == 1
        {
            pair(&game, "end-step trigger on stack");
            let responder = object_in(&game, None, ZoneKind::Battlefield, RESPONDER);
            assert_eq!(
                game.current_characteristics(responder)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                3
            );
            break;
        }
        let active = flow.flow().turn.player.active().unwrap();
        let command = if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            MagicCommand::DeclareAttackers {
                attackers: vec![],
                defender: if active == A { B } else { A },
                bands: vec![],
                attacker_defenders: vec![],
            }
        } else {
            MagicCommand::PassPriority
        };
        let player = match flow.flow().priority {
            PriorityState::Window { holder, .. } => holder,
            PriorityState::Unavailable => active,
            PriorityState::TriggerPlacement { .. } => {
                panic!("a lone end-step trigger needs no ordering")
            }
        };
        assert!(matches!(
            issued(&mut game, &mut id, player, &command),
            MagicOutcome::Committed(_)
        ));
    }
    // Resolution first asks whether to pay, then asks which object to return.
    for _ in 0..2 {
        let flow = game.state().active_flow_context().unwrap();
        let PriorityState::Window { holder, .. } = flow.flow().priority else {
            panic!("priority")
        };
        let outcome = issued(&mut game, &mut id, holder, &MagicCommand::PassPriority);
        assert!(matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ));
    }
    let offer = game
        .pending_value_decision()
        .expect("optional payment offer");
    assert_eq!(offer.player, A);
    pair(&game, "payment offer");
    {
        let viewer = A;
        for accept in [false, true] {
            let mut branch = root(&game, viewer).expect("offer continuation root");
            let pending = branch.pending_value_decision().expect("root offer");
            assert_eq!(pending.player, A);
            let command = MagicCommand::ChooseValue {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                value: DecisionValue::Bool(accept),
            };
            for viewer in [A, B] {
                assert_eq!(
                    branch
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(viewer, 7),
                            viewer,
                            &command
                        )
                        .is_ok(),
                    viewer == A
                );
            }
            {
                let mut branch_id = branch.pending_command_id().unwrap().0;
                let outcome = issued(&mut branch, &mut branch_id, A, &command);
                if accept {
                    assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
                    finish_selection(&mut branch);
                    assert_result(&branch);
                    pair(&branch, "root accepted payment");
                    hand_privacy(&branch);
                } else {
                    assert!(matches!(outcome, MagicOutcome::Committed(_)));
                    assert_declined(&branch);
                    pair(&branch, "root declined payment");
                }
            }
        }
    }
    let mut declined = game.clone();
    let mut decline_id = declined.pending_command_id().unwrap().0;
    let decline = MagicCommand::ChooseValue {
        decision_id: offer.id,
        decision_revision: offer.expected_revision,
        value: DecisionValue::Bool(false),
    };
    assert!(matches!(
        issued(&mut declined, &mut decline_id, A, &decline),
        MagicOutcome::Committed(_)
    ));
    assert_declined(&declined);
    pair(&declined, "declined payment");

    id = game.pending_command_id().unwrap().0;
    let accept = MagicCommand::ChooseValue {
        decision_id: offer.id,
        decision_revision: offer.expected_revision,
        value: DecisionValue::Bool(true),
    };
    let outcome = issued(&mut game, &mut id, A, &accept);
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    pair(&game, "payment object selection");
    {
        let viewer = A;
        let mut branch = root(&game, viewer).expect("selection continuation root");
        let pending = branch
            .pending_object_group_decision()
            .expect("root payment selection");
        assert_eq!(pending.authority, A);
        assert_eq!(pending.candidates.len(), 1);
        let candidate = pending.candidates[0];
        assert_eq!(
            branch
                .current_characteristics(candidate)
                .unwrap()
                .power
                .unwrap()
                .get(),
            5
        );
        let command = MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects: vec![candidate],
        };
        for viewer in [A, B] {
            assert_eq!(
                branch
                    .player_view_action_for_command(
                        &mut ViewerProjection::for_player_view(viewer, 7),
                        viewer,
                        &command
                    )
                    .is_ok(),
                viewer == A
            );
        }
        {
            let mut branch_id = branch.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut branch, &mut branch_id, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_result(&branch);
            pair(&branch, "root returned creature");
            hand_privacy(&branch);
        }
    }
    finish_selection(&mut game);
    assert_result(&game);
    pair(&game, "after return and counters");
    hand_privacy(&game);
}

fn finish_selection(game: &mut MagicEngine) {
    let choice = game
        .pending_object_group_decision()
        .expect("payment object selection");
    assert_eq!(choice.authority, A);
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert_eq!(
        choice.candidates.len(),
        1,
        "only another creature controlled by A is eligible"
    );
    let bear = choice.candidates[0];
    assert_eq!(
        game.current_characteristics(bear)
            .unwrap()
            .power
            .unwrap()
            .get(),
        5
    );
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: vec![bear],
    };
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn assert_declined(game: &MagicEngine) {
    let responder = object_in(game, None, ZoneKind::Battlefield, RESPONDER);
    assert_eq!(
        game.current_characteristics(responder)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
    let flow = game.state().active_flow_context().unwrap();
    let battlefield = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap();
    assert!(battlefield.iter().any(|object| {
        game.current_characteristics(*object)
            .ok()
            .and_then(|c| c.power)
            .is_some_and(|power| power.get() == 5)
    }));
    assert!(game.pending_object_group_decision().is_none());
}

fn assert_result(game: &MagicEngine) {
    let responder = object_in(game, None, ZoneKind::Battlefield, RESPONDER);
    assert_eq!(
        game.current_characteristics(responder)
            .unwrap()
            .power
            .unwrap()
            .get(),
        8
    );
    object_in(game, Some(A), ZoneKind::Hand, BEAR);
}

fn hand_privacy(game: &MagicEngine) {
    for viewer in [A, B] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: game.match_id().0,
                recipient: viewer,
                rules: game.card_pack().ruleset().hash(),
                content: game.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let view = game
            .player_view(&mut projection, cursor, |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let decoded = vizier_magic_wire::decode_player_view(
            &vizier_magic_wire::encode_player_view(&view).unwrap(),
            game.card_pack(),
        )
        .unwrap();
        let graph = decoded.recipient().graph();
        let hand = decoded
            .view()
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(A))
            .expect("owner's hand");
        let bear = game.card_pack().id_for_oracle(BEAR).unwrap();
        assert!(hand.count > 0);
        assert_eq!(
            hand.cards.iter().any(|card| card.definition == bear),
            viewer == A
        );
        assert_eq!(
            graph
                .recipient_hand
                .iter()
                .any(|card| card.definition == bear),
            viewer == A
        );
        assert!(graph.visible_other_hands.is_empty());
        if viewer == B {
            assert!(hand.cards.is_empty());
        }
    }
}
