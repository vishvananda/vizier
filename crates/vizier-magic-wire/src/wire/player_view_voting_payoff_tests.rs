//! Every ballot/payoff suspension crosses both the checkpoint and recipient wire.
use super::*;
use crate::{decode_checkpoint_bytes, encode_checkpoint_bytes};
use std::collections::BTreeMap;
use vizier_magic::{HypotheticalPosition, SemanticReferenceGraph, SimulationTransition};

type Decks = BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>;

fn fixture(control: bool) -> (MagicEngine, Decks) {
    let text = if control {
        "Council's dilemma — Starting with you, each player votes for time or money. For each time vote, take an extra turn after this one. For each money vote, choose a permanent owned by the voter and gain control of it. Exile Generic Ballot Source."
    } else {
        "Council's dilemma — Starting with you, each player votes for death or taxes. Each opponent sacrifices a creature of their choice for each death vote and discards a card for each taxes vote."
    };
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f51","name":"Generic Ballot Source","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":text,"keywords":["Council's dilemma"]});
    let prop = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f52","name":"Generic Ballot Prop","layout":"normal","type_line":"Artifact Creature","oracle_text":"Shroud","power":"2","toughness":"2"});
    let pack = CardPack::from_json_lines(&format!("{source}\n{prop}")).unwrap();
    let source = pack.id_for_name("Generic Ballot Source").unwrap();
    let prop = pack.id_for_name("Generic Ballot Prop").unwrap();
    let mut cards = Vec::new();
    for (owner, definition, zone, count) in [
        (PlayerId(1), source, ZoneKind::Hand, 1),
        (PlayerId(1), prop, ZoneKind::Battlefield, 2),
        (PlayerId(2), prop, ZoneKind::Battlefield, 2),
        (PlayerId(2), prop, ZoneKind::Hand, 2),
    ] {
        cards.extend(std::iter::repeat_n(
            PuzzleCard {
                definition,
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            },
            count,
        ));
    }
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|owner| {
            (
                owner,
                cards
                    .iter()
                    .filter(|c| c.owner == owner)
                    .map(|c| c.definition)
                    .collect(),
            )
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([151; 16]),
        [152; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, decks)
}
type OutcomeFacts = (Vec<(u32, Option<u32>)>, Vec<usize>, usize);

fn facts(graph: &SemanticReferenceGraph) -> OutcomeFacts {
    let mut board = graph
        .battlefield
        .iter()
        .map(|r| (r.owner.0, r.characteristics.controller.map(|p| p.0)))
        .collect::<Vec<_>>();
    board.sort_unstable();
    (
        board,
        graph.zones.iter().map(|z| z.cards.len()).collect(),
        graph.turn.upcoming_turns.len(),
    )
}
fn current_actor(engine: &MagicEngine) -> Option<PlayerId> {
    engine
        .pending_value_decision()
        .map(|d| d.player)
        .or_else(|| engine.pending_object_group_decision().map(|d| d.player))
        .or_else(|| engine.pending_object_choice_decision().map(|d| d.player))
}
fn verify_boundary(engine: &MagicEngine, decks: &Decks) {
    let restored =
        decode_checkpoint_bytes(&encode_checkpoint_bytes(engine), engine.card_pack().clone())
            .expect("ballot/payoff checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = view_for(engine, viewer);
        let bytes = encode_player_view(&view).unwrap();
        let view = decode_player_view(&bytes, engine.card_pack()).unwrap();
        let graph = view.recipient().graph();
        if current_actor(engine) != Some(viewer) {
            assert!(graph.voting_payoff.is_none());
            assert!(graph.pending_object_choice.is_none());
            continue;
        }
        let hypothesis = vizier_magic::sample_root_hypothesis(
            engine.card_pack(),
            graph,
            view.recipient().knowledge(),
            view.recipient().rights(),
            decks,
            [153; 32],
        )
        .unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([154; 16]),
            [153; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .expect("independent payoff root");
        let exported = root.semantic_reference_graph(viewer).unwrap();
        assert_eq!(exported.voting_payoff, graph.voting_payoff);
        assert_eq!(
            facts(&exported),
            facts(graph),
            "a committed payoff must not execute twice"
        );
        let native = HypotheticalPosition::from_engine(engine.clone());
        let rebuilt = HypotheticalPosition::from_engine(root);
        let expected = native.pending_answers(32).unwrap();
        let actual = rebuilt.pending_answers(32).unwrap();
        assert_eq!(actual.choices.len(), expected.choices.len());
        for (expected, actual) in expected.choices.iter().zip(&actual.choices).take(2) {
            let SimulationTransition::Complete {
                position: expected, ..
            } = native
                .fork_after_answer(expected, 100_000)
                .unwrap_or_else(|error| {
                    panic!(
                        "native fork {error:?}; vote={:?}; payoff={:?}; group={:?}; choice={:?}",
                        graph.pending_voting,
                        graph.voting_payoff,
                        graph.pending_object_group,
                        graph.pending_object_choice
                    )
                })
            else {
                panic!("native answer")
            };
            let SimulationTransition::Complete {
                position: actual, ..
            } = rebuilt.fork_after_answer(actual, 100_000).unwrap()
            else {
                panic!("recipient answer")
            };
            for observer in [PlayerId(1), PlayerId(2)] {
                assert_eq!(
                    facts(&actual.engine().semantic_reference_graph(observer).unwrap()),
                    facts(
                        &expected
                            .engine()
                            .semantic_reference_graph(observer)
                            .unwrap()
                    )
                );
            }
        }
        if graph.voting_payoff.is_some() {
            for mutate in 0..4 {
                let mut bad = graph.clone();
                let progress = bad.voting_payoff.as_mut().unwrap();
                match mutate {
                    0 => progress.index = u32::MAX,
                    1 => progress.answers[0] = u16::MAX,
                    2 => progress.voters.swap(0, 1),
                    3 => {
                        progress.stage = match progress.stage {
                            vizier_magic::VotingPayoffStage::Selection => {
                                vizier_magic::VotingPayoffStage::Discard
                            }
                            vizier_magic::VotingPayoffStage::Discard => {
                                vizier_magic::VotingPayoffStage::Selection
                            }
                        }
                    }
                    _ => unreachable!(),
                }
                assert!(
                    MagicEngine::from_semantic_graph(
                        MatchId([154; 16]),
                        [153; 32],
                        engine.card_pack().clone(),
                        &bad,
                        &hypothesis
                    )
                    .is_err(),
                    "forged payoff {mutate}"
                );
            }
        }
    }
}

fn run_payoffs(control: bool, answers: [u16; 2]) {
    let (mut engine, decks) = fixture(control);
    verify_boundary(&engine, &decks);
    let source = engine
        .state()
        .active_objects()
        .find_map(|(id, o)| {
            (engine
                .state()
                .root_instance()
                .regions
                .get(o.location.region)?
                .scope
                == vizier_magic::state::RegionScope::Player(PlayerId(1))
                && engine
                    .state()
                    .root_instance()
                    .regions
                    .get(o.location.region)?
                    .kind
                    == ZoneKind::Hand)
                .then_some(id)
        })
        .unwrap();
    let mut sequence = 1;
    crate::legend_wire_support::commit(
        &mut engine,
        PlayerId(1),
        &mut sequence,
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..4 {
        if current_actor(&engine).is_some() {
            break;
        }
        let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
        let meta = crate::legend_wire_support::meta(&engine, holder, sequence);
        let result = engine.submit(meta, MagicCommand::PassPriority);
        assert!(
            !matches!(result, MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)),
            "{result:?}"
        );
        sequence += 1;
    }
    while let Some(actor) = current_actor(&engine) {
        verify_boundary(&engine, &decks);
        let command = if let Some(d) = engine.pending_value_decision() {
            MagicCommand::ChooseValue {
                decision_id: d.id,
                decision_revision: d.expected_revision,
                value: vizier_magic::state::DecisionValue::VoteOption(
                    answers[(actor.0 - 1) as usize],
                ),
            }
        } else if let Some(d) = engine.pending_object_group_decision() {
            d.choose(d.candidates[..d.minimum as usize].to_vec())
                .unwrap()
        } else {
            let d = engine.pending_object_choice_decision().unwrap();
            d.choose(d.candidates[0]).unwrap()
        };
        let mut meta = crate::legend_wire_support::meta(&engine, actor, sequence);
        meta.command_id = engine.pending_command_id().unwrap();
        let result = engine.submit(meta, command.clone());
        assert!(
            !matches!(result, MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)),
            "{result:?}"
        );
        let before = engine.serialization_record();
        assert_eq!(engine.submit(meta, command.clone()), result);
        let mut stale = meta;
        stale.command_id = vizier_core::ClientCommandId(sequence + 10000);
        assert!(matches!(
            engine.submit(stale, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(
            engine.serialization_record(),
            before,
            "stale answer changes nothing"
        );
        sequence += 1;
    }
    verify_boundary(&engine, &decks);
}

pub(crate) fn resources_first_ballots_resume_through_both_recipient_wires() {
    run_payoffs(false, [0, 0]);
}

pub(crate) fn resources_split_ballots_resume_through_both_recipient_wires() {
    run_payoffs(false, [0, 1]);
}

pub(crate) fn resources_reverse_split_ballots_resume_through_both_recipient_wires() {
    run_payoffs(false, [1, 0]);
}

pub(crate) fn resources_second_ballots_resume_through_both_recipient_wires() {
    run_payoffs(false, [1, 1]);
}

pub(crate) fn control_first_ballots_resume_through_both_recipient_wires() {
    run_payoffs(true, [0, 0]);
}

pub(crate) fn control_split_ballots_resume_through_both_recipient_wires() {
    run_payoffs(true, [0, 1]);
}

pub(crate) fn control_reverse_split_ballots_resume_through_both_recipient_wires() {
    run_payoffs(true, [1, 0]);
}

pub(crate) fn control_second_ballots_resume_through_both_recipient_wires() {
    run_payoffs(true, [1, 1]);
}
