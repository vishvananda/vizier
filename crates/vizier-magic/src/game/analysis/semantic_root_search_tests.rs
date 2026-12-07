use super::*;

struct CountingHypothesisSource<'a> {
    decks: &'a BTreeMap<PlayerId, Vec<crate::DefinitionId>>,
    calls: std::cell::Cell<usize>,
}

impl crate::RecipientHypothesisSource for CountingHypothesisSource<'_> {
    fn sample_root(
        &self,
        pack: &CardPack,
        graph: &crate::SemanticReferenceGraph,
        knowledge: &crate::recipient::knowledge_batch::RecipientKnowledge,
        rights: &BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        seed: [u8; 32],
    ) -> Result<crate::SemanticRootHypothesis, crate::SimulationError> {
        self.calls.set(self.calls.get() + 1);
        crate::sample_root_hypothesis(pack, graph, knowledge, rights, self.decks, seed)
    }
}

#[test]
fn semantic_belief_search_picks_an_action_the_recipient_can_dispatch() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let decklists = BTreeMap::from([
        (PlayerId(1), deck(RED_GREEN)),
        (PlayerId(2), deck(WHITE_GREEN)),
    ]);
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([61; 16]),
        [62; 32],
        pack.clone(),
        [
            (PlayerId(1), decklists[&PlayerId(1)].clone()),
            (PlayerId(2), decklists[&PlayerId(2)].clone()),
        ],
        7,
    )
    .expect("engine");
    // Pass until the first player holds priority in their second main phase
    // with a land drop available, at a stable decision.
    let mut position = HypotheticalPosition::new(engine, 0, BTreeMap::new());
    loop {
        let engine = &position.engine;
        let flow = engine.active_flow();
        if flow.turn.ordinal == 3
            && flow.turn.phase == crate::state::PhaseKind::PrecombatMain
            && position.actor() == PlayerId(1)
            && engine.in_flight.is_none()
        {
            break;
        }
        let actions = position.legal_actions(64).expect("actions");
        let pass = actions
            .actions
            .iter()
            .find(|action| {
                matches!(
                    action.kind,
                    crate::SimulationActionKind::Pass | crate::SimulationActionKind::Keep
                )
            })
            .unwrap_or(&actions.actions[0])
            .clone();
        let Ok(SimulationTransition::Complete { position: next, .. }) =
            position.fork_after(&pass, 1_000_000)
        else {
            panic!("transition");
        };
        position = next;
    }
    let engine = &position.engine;
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let scope = crate::recipient::StreamScope {
        session: [3; 16],
        recipient: viewer,
        rules: vizier_core::Hash256::ZERO,
        content: vizier_core::Hash256::ZERO,
        schema: crate::recipient::CURSOR_SCHEMA,
    };
    let cursor = crate::recipient::ObservationCursor::new(
        scope,
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    let knowledge = engine
        .recipient_knowledge_export(viewer, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64),
                container: None,
            })
        })
        .expect("knowledge");
    let rights = engine.recipient_hidden_rights(viewer).expect("rights");
    let constraints = crate::recipient_card_constraints(&graph, &knowledge, &rights)
        .expect("recipient card constraints");
    let visible_hand = graph
        .recipient_hand
        .iter()
        .fold(BTreeMap::new(), |mut counts, card| {
            *counts.entry(card.definition).or_insert(0_u32) += 1;
            counts
        });
    assert_eq!(constraints.hand[&viewer], visible_hand);
    for (player, deck) in &decklists {
        let actual = deck.iter().fold(BTreeMap::new(), |mut counts, card| {
            *counts.entry(*card).or_insert(0_u32) += 1;
            counts
        });
        for (card, count) in constraints.necessary_copies(*player).expect("copy bounds") {
            assert!(count <= actual.get(&card).copied().unwrap_or(0));
        }
    }
    let source = CountingHypothesisSource {
        decks: &decklists,
        calls: std::cell::Cell::new(0),
    };
    let report = crate::semantic_belief_search(
        &pack,
        &crate::SemanticSearchRequest {
            object_coin_receipt: None,
            called_coin_receipt: None,
            library_mill_receipt: None,
            milled_selection_receipt: None,
            graph: &graph,
            knowledge: &knowledge,
            rights: &rights,
            hypothesis_source: &source,
            prefix: &[],
            worlds: 4,
            seed: [5; 32],
            objective: None,
            decision_horizon: false,
            memo: None,
            quick_order: false,
        },
        crate::bot_search::SearchLimits {
            max_depth: 2,
            ..crate::bot_search::SearchLimits::default()
        },
    )
    .expect("search");
    assert_eq!(report.samples, 4);
    assert_eq!(source.calls.get(), 4);
    let decision = report.action.expect("decision");
    assert!(decision.steps.iter().all(|step| step.player == viewer));
    // The worlds share the recipient's handles, so the chosen decision is one
    // the recipient can carry out, step by step, in the game it came from.
    let legal = position.legal_actions(64).expect("source actions");
    assert!(legal.actions.contains(&decision.steps[0]), "{decision:?}");
    let mut position = position;
    for step in &decision.steps {
        position = match position.fork_after(step, 1_000_000) {
            Ok(SimulationTransition::Complete { position, .. }) => position,
            other => panic!("{step:?}: {:?}", other.map(|_| ())),
        };
    }
}

#[test]
fn semantic_roots_preserve_kept_opening_hands_after_mulligans() {
    use crate::state::{OpeningHandState, OpeningHandStatus};
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
    )
    .expect("pack");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let live = MagicEngine::new_with_opening_hands(
        MatchId([75; 16]),
        [75; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![forest; 10]),
            (PlayerId(2), vec![forest; 10]),
        ],
        3,
    )
    .expect("live");
    for (starting_size, free_mulligans, mulligans_taken) in [(7, 0, 1), (7, 0, 2), (3, 1, 2)] {
        let mut graph = live.semantic_reference_graph(PlayerId(2)).expect("graph");
        graph.players[0].opening_hand = OpeningHandState {
            starting_size,
            free_mulligans,
            mulligans_taken,
            status: OpeningHandStatus::Kept,
        };
        let root = MagicEngine::from_semantic_graph(
            MatchId([76; 16]),
            [76; 32],
            pack.clone(),
            &graph,
            &truth(&live, &graph),
        )
        .expect("a kept mulligan is an initial fact, not a new opening-round action");
        let rebuilt = root
            .semantic_reference_graph(PlayerId(2))
            .expect("rebuilt graph");
        assert_eq!(rebuilt.players, graph.players);
    }
}

#[test]
fn semantic_search_answers_a_pending_target_after_replaying_its_cast() {
    const SHOCK: &str = "00000000-0000-4000-8000-000000009991";
    const CUB: &str = "00000000-0000-4000-8000-000000009992";
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009991","name":"Audit Shock","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Audit Shock deals 2 damage to any target."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009992","name":"Audit Cub","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    ))
    .expect("pack");
    let card = |oracle| pack.id_for_oracle(oracle).expect("card");
    let decklists = BTreeMap::from([
        (
            PlayerId(1),
            vec![card(CUB), card(CUB), card(CUB), card(SHOCK)],
        ),
        (PlayerId(2), vec![card(CUB); 4]),
    ]);
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([81; 16]),
        [82; 32],
        pack.clone(),
        [
            (PlayerId(1), decklists[&PlayerId(1)].clone()),
            (PlayerId(2), decklists[&PlayerId(2)].clone()),
        ],
        1,
    )
    .expect("engine");
    let viewer = PlayerId(1);
    // The recipient's last stable decision.
    let graph = live.semantic_reference_graph(viewer).expect("graph");
    assert!(!graph.pending);
    let scope = crate::recipient::StreamScope {
        session: [4; 16],
        recipient: viewer,
        rules: vizier_core::Hash256::ZERO,
        content: vizier_core::Hash256::ZERO,
        schema: crate::recipient::CURSOR_SCHEMA,
    };
    let cursor = crate::recipient::ObservationCursor::new(
        scope,
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    let knowledge = live
        .recipient_knowledge_export(viewer, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64),
                container: None,
            })
        })
        .expect("knowledge");
    let rights = live.recipient_hidden_rights(viewer).expect("rights");
    // The recipient casts its Shock through the native dispatch.
    let actions = HypotheticalPosition::new(live.clone(), 0, BTreeMap::new())
        .legal_actions(64)
        .expect("actions");
    let cast = actions
        .actions
        .iter()
        .find(|action| {
            matches!(action.kind, crate::SimulationActionKind::Cast(_))
                && live
                    .semantic_dispatch(
                        action,
                        vizier_core::ActorId(1),
                        vizier_core::ClientCommandId(1),
                    )
                    .is_ok_and(|(_, command)| {
                        matches!(command, crate::MagicCommand::CastSpell { object }
                            if live.card_definition(object) == Some(card(SHOCK)))
                    })
        })
        .expect("cast Shock")
        .clone();
    let (meta, command) = live
        .semantic_dispatch(
            &cast,
            vizier_core::ActorId(1),
            vizier_core::ClientCommandId(1),
        )
        .expect("dispatch");
    assert!(matches!(
        live.submit(meta, command),
        crate::MagicOutcome::Suspended(_)
    ));
    assert!(
        live.semantic_reference_graph(viewer)
            .expect("graph")
            .pending
    );
    // Every world replays the cast from the stable graph and answers the
    // pending target choice the same way.
    let report = crate::semantic_belief_search(
        &pack,
        &crate::SemanticSearchRequest {
            object_coin_receipt: None,
            called_coin_receipt: None,
            library_mill_receipt: None,
            milled_selection_receipt: None,
            graph: &graph,
            knowledge: &knowledge,
            rights: &rights,
            hypothesis_source: &decklists,
            prefix: std::slice::from_ref(&cast),
            worlds: 3,
            seed: [9; 32],
            objective: None,
            decision_horizon: false,
            memo: None,
            quick_order: false,
        },
        crate::bot_search::SearchLimits {
            max_depth: 2,
            ..crate::bot_search::SearchLimits::default()
        },
    )
    .expect("search");
    // The worlds stand at the target choice: every candidate finishes the
    // cast from there, starting with a target.
    assert!(report.candidates.iter().all(|candidate| matches!(
        candidate.action.steps[0].kind,
        crate::SimulationActionKind::ChooseTarget(_)
    )));
    let answer = report.action.expect("answer");
    // The live game accepts each step, which resumes the pending cast.
    for (offset, step) in answer.steps.iter().enumerate() {
        let (meta, command) = live
            .semantic_dispatch(
                step,
                vizier_core::ActorId(1),
                vizier_core::ClientCommandId(2 + offset as u64),
            )
            .expect("dispatch answer");
        let outcome = live.submit(meta, command);
        assert!(
            !matches!(outcome, crate::MagicOutcome::Rejected(_)),
            "{step:?} {outcome:?}"
        );
    }
}
