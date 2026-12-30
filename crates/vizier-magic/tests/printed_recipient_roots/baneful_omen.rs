//! Printed Baneful Omen's optional reveal from serialized recipient roots.
use crate::common::{issued, pass, region, submit, wire_pack};
use crate::knight::{root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    CardObservation, DecisionValue, MagicEventKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OMEN: &str = "dc1711cf-c62b-436b-ba35-56bef8ef14d0";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("baneful_omen_sources.jsonl"));
    // Puzzle libraries are bottom-to-top: the different bottom card catches
    // accidental disclosure of an unrelated hidden card.
    let mut rows = vec![
        (OMEN, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Library), 8));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 8));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([219; 16]),
        [219; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn end_step_trigger(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..120 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        let stack = flow
            .objects_in(flow.location(ZoneKind::Stack, None).unwrap())
            .unwrap();
        if turn.player.active() == Some(A) && turn.step == Some(StepKind::End) && !stack.is_empty()
        {
            assert_eq!(stack.len(), 1);
            return;
        }
        if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let player = turn.player.active().unwrap();
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![],
                defender: if player == A { B } else { A },
                bands: vec![],
                attacker_defenders: vec![],
            };
            assert!(matches!(
                issued(game, id, player, &command),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("missing Baneful Omen end-step trigger");
}

fn privacy_and_roots(game: &MagicEngine, stage: &str, revealed: bool) {
    let bear = game.card_pack().id_for_oracle(BEAR).unwrap();
    for viewer in [A, B] {
        let pending = game.pending_value_decision().is_some();
        let decoded = root_with_graph(game, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            if pending {
                assert_eq!(graph.decision_control.unwrap().authority, A);
                assert_eq!(graph.pending_value_choice.is_some(), viewer == A);
                assert_eq!(graph.is_private_wait_for(viewer), viewer == B);
            }
            if revealed {
                assert!(graph.visible_library.len() <= 1);
                assert!(
                    graph
                        .visible_library
                        .iter()
                        .all(|card| card.owner == A && card.definition == bear)
                );
            } else {
                assert!(
                    graph.visible_library.is_empty(),
                    "library is private before reveal or after decline"
                );
            }
        });
        if pending && viewer == B {
            // The observer sees the wait, with no authority to resume it.
            assert!(matches!(
                decoded,
                Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
            ));
        } else {
            decoded.unwrap_or_else(|error| panic!("{stage} for {viewer:?}: {error:?}"));
        }
    }
}

fn offer(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("missing optional reveal decision");
}

#[test]
fn printed_baneful_omen_optional_reveal_and_decline_from_recipient_roots() {
    let mut initial = fixture();
    let mut setup_id = 1;
    end_step_trigger(&mut initial, &mut setup_id);
    privacy_and_roots(&initial, "end step", false);
    for viewer in [A, B] {
        let mut offered = root(&initial, viewer).expect("pre-resolution decoded root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        offer(&mut offered, &mut id);
        privacy_and_roots(&offered, "optional decision", false);
        let pending = root(&offered, A).expect("controller's decoded decision");
        for pending_viewer in [A, B] {
            let choice = pending.pending_value_decision().expect("optional decision");
            assert_eq!((choice.player, choice.authority), (A, A));
            let command = MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: DecisionValue::Bool(true),
            };
            let result = pending.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(pending_viewer, 7),
                pending_viewer,
                &command,
            );
            assert_eq!(
                result.is_ok(),
                pending_viewer == A,
                "only the controller may answer"
            );
        }
        for accept in [false, true] {
            let mut branch = root(&offered, A).expect("decision authority root");
            let choice = branch.pending_value_decision().unwrap();
            let command = MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: DecisionValue::Bool(accept),
            };
            let mut command_id = branch.pending_command_id().unwrap().0;
            let revision = branch.state().revision();
            let unauthorized = submit(&mut branch, &mut command_id, B, command.clone());
            assert!(matches!(unauthorized, MagicOutcome::Rejected(_)));
            assert_eq!(branch.state().revision(), revision);
            let top = *region(&branch, A, ZoneKind::Library).last().unwrap();
            let flow = branch.state().active_flow_context().unwrap();
            let top_definition = flow
                .objects()
                .find(|(id, _)| *id == top)
                .unwrap()
                .1
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                .unwrap();
            assert_eq!(
                top_definition,
                branch.card_pack().id_for_oracle(BEAR).unwrap()
            );
            let batches = branch.batches().len();
            let outcome = issued(&mut branch, &mut command_id, A, &command);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "answer: {outcome:?}"
            );
            assert_eq!(branch.state().root_instance().players[&A].life.get(), 20);
            assert_eq!(
                branch.state().root_instance().players[&B].life.get(),
                if accept { 18 } else { 20 }
            );
            assert_eq!(region(&branch, A, ZoneKind::Library).last(), Some(&top));
            for recipient in [A, B] {
                let reveals = branch
                    .batches()
                    .iter()
                    .skip(batches)
                    .flat_map(|batch| &batch.events)
                    .filter_map(|event| {
                        if let MagicEventKind::ObjectKnowledgeGranted {
                            viewer,
                            grants,
                            observation,
                            ..
                        } = &event.kind
                            && *viewer == recipient
                            && (recipient == B || *observation == Some(CardObservation::Revealed))
                        {
                            return Some(
                                grants.iter().map(|grant| grant.object).collect::<Vec<_>>(),
                            );
                        }
                        None
                    })
                    .flatten()
                    .collect::<Vec<_>>();
                assert_eq!(reveals, if accept { vec![top] } else { vec![] });
            }
            privacy_and_roots(
                &branch,
                if accept { "revealed" } else { "declined" },
                accept,
            );
            for final_viewer in [A, B] {
                let final_root = root(&branch, final_viewer).expect("resolved decoded root");
                assert_eq!(
                    final_root.state().root_instance().players[&A].life.get(),
                    20
                );
                assert_eq!(
                    final_root.state().root_instance().players[&B].life.get(),
                    if accept { 18 } else { 20 }
                );
                assert_eq!(
                    region(&final_root, A, ZoneKind::Library).len(),
                    region(&branch, A, ZoneKind::Library).len()
                );
            }
        }
    }
}
