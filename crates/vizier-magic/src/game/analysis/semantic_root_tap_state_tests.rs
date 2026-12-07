//! Twiddle's tap/untap choice rebinds its target in an independent root.

use super::*;
use crate::state::ZoneKind;
use crate::{MagicCommandMeta, ManaPaymentChoice, PuzzleCard, PuzzleSetup};
use vizier_core::ObjectId;

const TWIDDLE: &str = "773ad2ef-5acc-49ea-8d85-056330e87039";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: u64,
    action: MagicCommand,
) -> MagicOutcome {
    engine.submit(meta(engine, player, command), action)
}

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

fn suspended_twiddle() -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let island = pack.id_for_oracle(ISLAND).expect("Island");
    let twiddle = pack.id_for_oracle(TWIDDLE).expect("Twiddle");
    let mut cards = vec![
        card(island, PlayerId(1), ZoneKind::Battlefield),
        card(island, PlayerId(2), ZoneKind::Battlefield),
        card(twiddle, PlayerId(1), ZoneKind::Hand),
    ];
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..10).map(|_| card(island, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let spell: ObjectId = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(twiddle))
        .expect("Twiddle in hand");
    let target = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(PlayerId(2)))
        .expect("opponent Island");
    let MagicOutcome::Suspended(decision) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("target choice")
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            decision
                .choose_single(Target::Object(target))
                .expect("target")
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let payment = engine.pending_payment().expect("payment");
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedTapState(_)
    ));
    engine
}

#[test]
fn twiddle_tap_state_builds_an_independent_recipient_root() {
    crate::game::token_attachment_counters::runtime_tests::phased_host_uses_each_attachments_last_available_information();
    crate::game::token_attachment_counters::runtime_tests::removing_one_grant_keeps_both_triggers_and_counts_current_attachments();
    crate::game::token_attachment_counters::runtime_tests::independently_phased_equipment_does_not_count_as_attached();

    let engine = suspended_twiddle();
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_tap_state.as_ref().expect("tap-state choice");
    assert!(matches!(
        choice.subject,
        crate::SemanticPendingSubject::ResolutionSpell(_)
    ));
    assert!(
        graph
            .battlefield
            .iter()
            .any(|row| row.handle == choice.target)
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_tap_state.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([99; 16]),
        [99; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 98, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 99, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers
        .choices
        .into_iter()
        .find(|answer| {
            matches!(
                answer.kind,
                crate::SemanticDecisionKind::TappedState { tapped: true, .. }
            )
        })
        .expect("tap answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root answer did not complete")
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
}
