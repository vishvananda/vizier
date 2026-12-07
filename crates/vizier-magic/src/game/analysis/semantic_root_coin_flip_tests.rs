//! A real random spell's public repeat decision survives recipient-root rebinding.

use super::*;
use crate::{ManaPaymentChoice, PuzzleCard, PuzzleSetup};

const CHAOS: &str = "b6756608-a618-4e26-a090-ea8fc992def1";

fn card(definition: crate::DefinitionId, owner: PlayerId, zone: ZoneKind) -> PuzzleCard {
    PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn pending_chaos() -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let chaos = pack.id_for_oracle(CHAOS).expect("Game of Chaos");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let mut cards = vec![card(chaos, PlayerId(1), ZoneKind::Hand)];
    cards.extend((0..3).map(|_| card(mountain, PlayerId(1), ZoneKind::Battlefield)));
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..10).map(|_| card(mountain, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([140; 16]),
        [140; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let MagicOutcome::Suspended(targets) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Game of Chaos did not request a target")
    };
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: vec![TargetSelection {
                group_id: targets.groups[0].id,
                targets: vec![Target::Player(PlayerId(2))],
                divisions: Vec::new(),
            }],
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("Game of Chaos did not request payment: {outcome:?}")
    };
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    assert!(engine.pending_value_decision().is_some());
    engine
}

#[test]
fn game_of_chaos_coin_flip_builds_an_independent_root() {
    let engine = pending_chaos();
    let viewer = engine.pending_value_decision().expect("coin flip").player;
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_coin_flip
        .as_ref()
        .expect("coin flip continuation");
    assert_eq!(choice.stake, 1);
    assert_eq!(choice.controller, PlayerId(1));
    assert_eq!(choice.target, PlayerId(2));
    assert_eq!(
        graph.resolving,
        Some(crate::SemanticResolvingReference::Object(
            crate::SemanticObjectReference::Present(choice.spell)
        ))
    );
    let opponent = engine
        .semantic_reference_graph(engine.next_player(viewer))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_coin_flip.is_none());
    assert!(opponent.resolving.is_some());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([141; 16]),
        [141; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 140, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 141, bindings);
    let answers = original.pending_answers(4).expect("answers");
    assert_eq!(answers.choices.len(), 2);
    assert_eq!(rebuilt.pending_answers(4).expect("root answers"), answers);
    let rollout = original.legal_actions(4).expect("rollout choices");
    assert!(
        rollout
            .actions
            .iter()
            .any(|action| action.kind == crate::SimulationActionKind::ChooseBoolean(false))
    );
    let stop = answers
        .choices
        .iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Boolean(false)))
        .expect("stop");
    let actual = original
        .fork_after_answer(stop, 100_000)
        .expect("original stop");
    let hypothetical = rebuilt.fork_after_answer(stop, 100_000).expect("root stop");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (actual, hypothetical)
    else {
        panic!("stop did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
    let repeat = answers
        .choices
        .iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Boolean(true)))
        .expect("repeat");
    for next in [
        original
            .fork_after_answer(repeat, 100_000)
            .expect("original repeat"),
        rebuilt
            .fork_after_answer(repeat, 100_000)
            .expect("root repeat"),
    ] {
        let SimulationTransition::Complete { position, .. } = next else {
            panic!("repeat did not complete")
        };
        let next_graph = position
            .engine
            .semantic_reference_graph(position.actor())
            .expect("next graph");
        assert_eq!(next_graph.pending_coin_flip.expect("next flip").stake, 2);
    }
    let mut invalid_stake = graph.clone();
    invalid_stake
        .pending_coin_flip
        .as_mut()
        .expect("flip")
        .stake = 3;
    assert!(
        MagicEngine::from_semantic_graph(
            MatchId([142; 16]),
            [142; 32],
            original.engine.pack.clone(),
            &invalid_stake,
            &truth(&original.engine, &invalid_stake)
        )
        .is_err()
    );
    let mut missing_resolving = graph.clone();
    missing_resolving.resolving = None;
    assert!(
        MagicEngine::from_semantic_graph(
            MatchId([143; 16]),
            [143; 32],
            original.engine.pack.clone(),
            &missing_resolving,
            &truth(&original.engine, &missing_resolving)
        )
        .is_err()
    );
}
