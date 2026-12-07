//! Numeric vote outcomes through live ballots, retained records and recipient roots.
use super::{projected_view, truth};
use crate::game::test_support::Driver;
use crate::state::{DecisionValue, ZoneKind};
use crate::{
    CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};
#[path = "semantic_root_council_dilemma_spells.rs"]
mod spells;

fn fixture(tokens: bool) -> (MagicEngine, Driver) {
    let payoff = if tokens {
        "Put a +1/+1 counter on this creature for each strength vote and create a 1/1 white Soldier creature token for each numbers vote."
    } else {
        "Put two +1/+1 counters on this creature for each strength vote. You gain 3 life for each numbers vote."
    };
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f31", "name":"Generic Ballot Host", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":format!("Council's dilemma — When this creature enters, starting with you, each player votes for strength or numbers. {payoff}"), "keywords":["Council's dilemma"]});
    let pack = CardPack::from_json_lines(&source.to_string()).unwrap();
    let definition = pack.id_for_name("Generic Ballot Host").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([137; 16]),
        [138; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..8 {
        if engine.pending_value_decision().is_some() {
            break;
        }
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            !matches!(
                outcome,
                MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.pending_value_decision().is_some());
    (engine, driver)
}

fn assert_recipient_boundary(engine: &MagicEngine, actor: PlayerId) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = projected_view(engine, viewer);
        let graph = view.recipient().graph();
        assert_eq!(graph.pending_voting.is_some(), viewer == actor);
        if viewer != actor {
            continue;
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([139; 16]),
            [140; 32],
            engine.card_pack().clone(),
            graph,
            &truth(engine, graph),
        )
        .unwrap();
        assert_eq!(
            root.semantic_reference_graph(viewer)
                .unwrap()
                .pending_voting,
            graph.pending_voting
        );
        assert_eq!(
            HypotheticalPosition::from_engine(root)
                .pending_answers(16)
                .unwrap()
                .choices
                .len(),
            2
        );
    }
}

pub(super) fn numeric_ballots_resolve_ties_unanimity_and_zero_counts_from_recipient_roots() {
    spells::spell_payoff_choices_resume_after_completed_ballots();
    for tokens in [false, true] {
        for votes in [[0, 0], [0, 1], [1, 1]] {
            let (mut engine, driver) = fixture(tokens);
            for (actor, option) in [PlayerId(1), PlayerId(2)].into_iter().zip(votes) {
                assert_recipient_boundary(&engine, actor);
                let mut restored = MagicEngine::from_serialization_record(
                    engine.card_pack().clone(),
                    engine.serialization_record(),
                )
                .unwrap();
                let decision = engine.pending_value_decision().unwrap();
                assert_eq!(decision.player, actor);
                let mut meta = driver.meta(&engine, actor);
                meta.command_id = engine.pending_command_id().unwrap();
                let command = MagicCommand::ChooseValue {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    value: DecisionValue::VoteOption(option),
                };
                let outcome = engine.submit(meta, command.clone());
                assert!(
                    !matches!(
                        outcome,
                        MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
                    ),
                    "{outcome:?}"
                );
                assert_eq!(restored.submit(meta, command), outcome);
                assert_eq!(
                    restored.serialization_record(),
                    engine.serialization_record()
                );
            }
            let growth = i64::try_from(votes.iter().filter(|v| **v == 0).count()).unwrap();
            let aid = 2 - growth;
            assert_eq!(
                engine.player(PlayerId(1)).unwrap().life.get(),
                20 + if tokens { 0 } else { 3 * aid }
            );
            let objects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
            assert_eq!(
                objects.len(),
                1 + if tokens {
                    usize::try_from(aid).unwrap()
                } else {
                    0
                }
            );
            let host = objects
                .iter()
                .find(|object| {
                    engine.card_definition(**object)
                        == engine.card_pack().id_for_name("Generic Ballot Host")
                })
                .unwrap();
            assert_eq!(
                engine
                    .rules_query()
                    .current_characteristics(*host)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                2 + growth * if tokens { 1 } else { 2 }
            );
            for viewer in [PlayerId(1), PlayerId(2)] {
                projected_view(&engine, viewer);
            }
        }
    }
}
