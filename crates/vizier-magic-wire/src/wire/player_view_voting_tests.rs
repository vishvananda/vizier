//! Paired recipient serialization, independently rebuilt ballots and issued answers.
use super::*;
use std::collections::BTreeMap;
use vizier_magic::{HypotheticalPosition, SimulationTransition};

fn fixture(
    text: &str,
    creature: bool,
) -> (
    MagicEngine,
    BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>,
) {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f01", "name":"Generic Voting Source", "layout":"normal", "mana_cost":"{0}", "type_line":if creature {"Creature — Scout"} else {"Sorcery"}, "power":if creature {Some("5")} else {None}, "toughness":if creature {Some("5")} else {None}, "oracle_text":text, "keywords":["Will of the council"]});
    let prop = r#"{"oracle_id":"00000000-0000-4000-8000-000000001f02","name":"Generic Public Artifact","layout":"normal","type_line":"Artifact Creature — Golem","power":"1","toughness":"1","oracle_text":""}"#;
    let pack = CardPack::from_json_lines(&format!("{source}\n{prop}")).unwrap();
    let subject = pack.id_for_name("Generic Voting Source").unwrap();
    let artifact = pack.id_for_name("Generic Public Artifact").unwrap();
    let mut cards = vec![PuzzleCard {
        definition: subject,
        owner: PlayerId(1),
        zone: ZoneKind::Hand,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }];
    for owner in [PlayerId(1), PlayerId(2)] {
        for zone in [ZoneKind::Battlefield, ZoneKind::Graveyard]
            .into_iter()
            .chain(std::iter::repeat_n(ZoneKind::Library, 6))
        {
            cards.push(PuzzleCard {
                definition: artifact,
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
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
        MatchId([229; 16]),
        [230; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, decks)
}

fn checked_view(engine: &MagicEngine, viewer: PlayerId) -> PlayerView {
    let view = view_for(engine, viewer);
    let bytes = encode_player_view(&view).unwrap();
    let restored = decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(restored, view);
    restored
}

#[derive(Debug, PartialEq, Eq)]
struct VoteFacts {
    voters: Vec<PlayerId>,
    answers: Vec<Option<vizier_magic::SemanticVoteAnswer>>,
    values: Vec<vizier_magic::state::DecisionValue>,
    objects: usize,
}
fn vote_facts(graph: &vizier_magic::SemanticReferenceGraph) -> Option<VoteFacts> {
    graph.pending_voting.as_ref().map(|vote| VoteFacts {
        voters: vote.voters.clone(),
        answers: vote.answers.clone(),
        values: vote.values.clone(),
        objects: vote.objects.len(),
    })
}

fn verify_boundary(
    engine: &MagicEngine,
    decks: &BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>,
    actor: PlayerId,
) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = checked_view(engine, viewer);
        let recipient = view.recipient();
        assert_eq!(recipient.graph().pending_voting.is_some(), viewer == actor);
        if viewer != actor {
            continue;
        }
        let hypothesis = vizier_magic::sample_root_hypothesis(
            engine.card_pack(),
            recipient.graph(),
            recipient.knowledge(),
            recipient.rights(),
            decks,
            [231; 32],
        )
        .unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([232; 16]),
            [231; 32],
            engine.card_pack().clone(),
            recipient.graph(),
            &hypothesis,
        )
        .unwrap();
        assert_eq!(
            vote_facts(&root.semantic_reference_graph(viewer).unwrap()),
            vote_facts(recipient.graph())
        );
        let native = HypotheticalPosition::from_engine(engine.clone());
        let rebuilt = HypotheticalPosition::from_engine(root);
        let answers = native.pending_answers(64).unwrap();
        let rebound_answers = rebuilt.pending_answers(64).unwrap();
        assert_eq!(rebound_answers.choices.len(), answers.choices.len());
        for (answer, rebound_answer) in answers.choices.iter().zip(&rebound_answers.choices).take(2)
        {
            let SimulationTransition::Complete {
                position: expected, ..
            } = native.fork_after_answer(answer, 100_000).unwrap()
            else {
                panic!("native answer");
            };
            let SimulationTransition::Complete {
                position: actual, ..
            } = rebuilt.fork_after_answer(rebound_answer, 100_000).unwrap()
            else {
                panic!("recipient answer");
            };
            for observer in [PlayerId(1), PlayerId(2)] {
                let actual = actual.engine().semantic_reference_graph(observer).unwrap();
                let expected = expected
                    .engine()
                    .semantic_reference_graph(observer)
                    .unwrap();
                assert_eq!(vote_facts(&actual), vote_facts(&expected));
                assert_eq!(actual.players, expected.players);
                assert_eq!(actual.battlefield.len(), expected.battlefield.len());
                assert_eq!(
                    actual
                        .zones
                        .iter()
                        .map(|zone| zone.cards.len())
                        .collect::<Vec<_>>(),
                    expected
                        .zones
                        .iter()
                        .map(|zone| zone.cards.len())
                        .collect::<Vec<_>>()
                );
            }
        }
        let mut malformed = recipient.graph().clone();
        malformed.pending_voting.as_mut().unwrap().answers[0] =
            Some(vizier_magic::SemanticVoteAnswer::Alternative(u16::MAX));
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([232; 16]),
                [231; 32],
                engine.card_pack().clone(),
                &malformed,
                &hypothesis
            )
            .is_err()
        );
    }
}

pub(super) fn voting_survives_views_roots_and_issued_answers() {
    for (text, creature) in [
        (
            "Will of the council — Starting with you, each player votes for a nonland permanent you don't control. Exile each permanent with the most votes or tied for most votes.",
            false,
        ),
        (
            "Will of the council — Starting with you, each player votes for time or knowledge. If time gets more votes, take an extra turn after this one. If knowledge gets more votes or the vote is tied, draw three cards.",
            false,
        ),
        (
            "Will of the council — When this creature enters, starting with you, each player votes for blue, black, red, or green. This creature gains protection from each color with the most votes or tied for most votes.",
            true,
        ),
        (
            "Will of the council — When this creature enters, starting with you, each player votes for an artifact, creature, or enchantment card in your graveyard. Return each card with the most votes or tied for most votes to your hand.",
            true,
        ),
    ] {
        let (mut engine, decks) = fixture(text, creature);
        for viewer in [PlayerId(1), PlayerId(2)] {
            checked_view(&engine, viewer);
        }
        let source = engine
            .state()
            .active_objects()
            .find_map(|(id, object)| {
                let region = engine
                    .state()
                    .root_instance()
                    .regions
                    .get(object.location.region)?;
                (region.kind == ZoneKind::Hand).then_some(id)
            })
            .unwrap();
        let mut command = 1;
        crate::legend_wire_support::commit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object: source },
        );
        for _ in 0..8 {
            if engine.pending_value_decision().is_some()
                || engine.pending_object_group_decision().is_some()
            {
                break;
            }
            let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
            let result = engine.submit(
                crate::legend_wire_support::meta(&engine, holder, command),
                MagicCommand::PassPriority,
            );
            assert!(
                !matches!(result, MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)),
                "pass {result:?}"
            );
            command += 1;
        }
        for actor in [PlayerId(1), PlayerId(2)] {
            verify_boundary(&engine, &decks, actor);
            let mut projection = ViewerProjection::for_player_view(actor, 9);
            let issued = super::mixed_clause::issue_view(&engine, &mut projection);
            let kind = if let Some(decision) = &issued.view().value_choice {
                SimulationActionKind::ChooseScalar(decision.candidates[0])
            } else {
                SimulationActionKind::SelectCards(vec![vizier_magic::AnalysisHandle(
                    issued.view().object_group.as_ref().unwrap().candidates[0],
                )])
            };
            let action = vizier_magic::SimulationAction {
                player: actor,
                kind,
            };
            let (meta, command) = engine
                .player_view_dispatch(&mut projection, &action, ActorId(9), ClientCommandId(999))
                .unwrap();
            let outcome = engine.submit(meta, command);
            assert!(
                !matches!(
                    outcome,
                    MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
                ),
                "{outcome:?}"
            );
            assert!(
                engine
                    .player_view_dispatch(
                        &mut projection,
                        &action,
                        ActorId(9),
                        ClientCommandId(999)
                    )
                    .is_err()
            );
        }
        for viewer in [PlayerId(1), PlayerId(2)] {
            checked_view(&engine, viewer);
        }
    }
}

/// The second voter of a secret vote learns that the first one has answered,
/// and no more. A state rebuilt from that view refuses the ballot that would
/// need a tally, and an answer of another player that names a word.
#[test]
fn a_secret_ballot_shows_no_other_answer() {
    let (mut engine, decks) = fixture(
        "Secret council — Each player secretly votes for truth or consequences, then those votes are revealed. You draw cards equal to the number of truth votes.",
        false,
    );
    let source = engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)?;
            (region.kind == ZoneKind::Hand).then_some(id)
        })
        .unwrap();
    let mut command = 1;
    crate::legend_wire_support::commit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..8 {
        if engine.pending_value_decision().is_some() {
            break;
        }
        let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
        engine.submit(
            crate::legend_wire_support::meta(&engine, holder, command),
            MagicCommand::PassPriority,
        );
        command += 1;
    }
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 9);
    let issued = super::mixed_clause::issue_view(&engine, &mut projection);
    let candidates = &issued.view().value_choice.as_ref().unwrap().candidates;
    assert_eq!(candidates.len(), 2, "the hidden answer is never offered");
    let action = vizier_magic::SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::ChooseScalar(candidates[1]),
    };
    let (meta, answer) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(9), ClientCommandId(999))
        .unwrap();
    engine.submit(meta, answer);

    let view = checked_view(&engine, PlayerId(2));
    let recipient = view.recipient();
    assert_eq!(
        vote_facts(recipient.graph()).unwrap().answers,
        vec![Some(vizier_magic::SemanticVoteAnswer::Hidden), None]
    );
    assert!(
        checked_view(&engine, PlayerId(1))
            .recipient()
            .graph()
            .pending_voting
            .is_none()
    );
    let hypothesis = vizier_magic::sample_root_hypothesis(
        engine.card_pack(),
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        &decks,
        [231; 32],
    )
    .unwrap();
    let rebuild = |graph| {
        MagicEngine::from_semantic_graph(
            MatchId([232; 16]),
            [231; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        )
    };
    let root = HypotheticalPosition::from_engine(rebuild(recipient.graph()).unwrap());
    let answers = root.pending_answers(64).unwrap();
    assert!(matches!(
        root.fork_after_answer(&answers.choices[0], 100_000),
        Err(vizier_magic::SimulationError::IncompleteKnowledge)
    ));
    let mut named = recipient.graph().clone();
    named.pending_voting.as_mut().unwrap().answers[0] =
        Some(vizier_magic::SemanticVoteAnswer::Alternative(1));
    assert!(rebuild(&named).is_err());
}
