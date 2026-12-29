//! Helpers for the literal-color public-wire replay tests.
use crate::game::hand_discard_player_view_tests::{pass, submit, view_roundtrip_and_root};
use vizier_core::{ActorId, ClientCommandId, Hash256, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{CardLikeRepresentation, PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PaymentOutcomeScope, PaymentPlanningLimits,
    RecipientPaymentFactsSource, SemanticLocation, SemanticRegionHandle, ViewerProjection,
    plan_recipient_payment,
};

pub(super) fn object_in(
    engine: &MagicEngine,
    owner: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> ObjectId {
    let definition = engine.card_pack().id_for_oracle(oracle).unwrap();
    let context = engine.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(zone, owner).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|id| {
            context
                .objects()
                .find(|(candidate, _)| candidate == id)
                .and_then(|(_, object)| object.representation.card_like())
                .and_then(CardLikeRepresentation::card_definition)
                == Some(definition)
        })
        .expect("fixture object")
}

pub(super) fn roots(engine: &MagicEngine, stage: &str) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        view_roundtrip_and_root(engine, viewer, "", stage);
    }
}

pub(super) fn commit(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: MagicCommand,
) {
    let outcome = submit(engine, id, player, command);
    complete_payment(engine, id, player, outcome);
}

fn complete_payment(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    mut outcome: MagicOutcome,
) {
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: player,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = ViewerProjection::for_player_view(player, 7);
        let view = engine
            .player_view(&mut projection, cursor, |seat, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(seat.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
        let view = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
        let request =
            view.recipient()
                .search_request(&RecipientPaymentFactsSource, &[], 1, [65; 32]);
        let plan = plan_recipient_payment(
            engine.card_pack(),
            &request,
            PaymentPlanningLimits {
                outcome_scope: PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .expect("recipient payment search")
        .plan
        .expect("recipient payment plan");
        for action in plan.decision.steps {
            let (meta, command) = engine
                .player_view_dispatch(
                    &mut projection,
                    &action,
                    ActorId(100 + u64::from(player.0)),
                    ClientCommandId(*id),
                )
                .expect("recipient payment dispatch");
            outcome = engine.submit(meta, command);
            assert!(
                !matches!(
                    outcome,
                    MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
                ),
                "{outcome:?}"
            );
        }
        if matches!(outcome, MagicOutcome::Committed(_)) {
            *id += 1;
        }
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn issued(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = engine
        .player_view_action_for_command(&mut projection, player, command)
        .expect("issued recipient action");
    let (meta, command) = engine
        .player_view_dispatch(
            &mut projection,
            &action,
            ActorId(100 + u64::from(player.0)),
            ClientCommandId(*id),
        )
        .expect("recipient action dispatch");
    let outcome = engine.submit(meta, command);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    outcome
}

pub(super) fn commit_issued(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) {
    let outcome = issued(engine, id, player, command);
    complete_payment(engine, id, player, outcome);
}

pub(super) fn enter_main(engine: &mut MagicEngine, id: &mut u64) {
    while {
        let context = engine.state().active_flow_context().unwrap();
        context.flow().turn.phase != PhaseKind::PrecombatMain || context.flow().turn.step.is_some()
    } {
        assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
    }
}

pub(super) fn resolve(engine: &mut MagicEngine, id: &mut u64) {
    let count = |engine: &MagicEngine| {
        let context = engine.state().active_flow_context().unwrap();
        context
            .objects_in(context.location(ZoneKind::Stack, None).unwrap())
            .unwrap()
            .len()
    };
    let before = count(engine);
    assert!(before > 0);
    for _ in 0..4 {
        assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
        if count(engine) < before {
            return;
        }
    }
    panic!("resolution did not complete");
}

pub(super) fn finish_turn(engine: &mut MagicEngine, id: &mut u64) {
    let active = PlayerId(1);
    let initial_turn = engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .player;
    loop {
        let context = engine.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.player != initial_turn {
            break;
        }
        match flow.priority {
            PriorityState::Window { .. } => {
                assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
            }
            PriorityState::Unavailable => {
                use vizier_magic_wire::state::StepKind;
                let command = match flow.turn.step {
                    Some(StepKind::DeclareAttackers) => MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: PlayerId(2),
                        bands: Vec::new(),
                    },
                    Some(StepKind::DeclareBlockers) => {
                        MagicCommand::DeclareBlockers { blocks: Vec::new() }
                    }
                    step => panic!("unexpected step {step:?}"),
                };
                let player = if matches!(flow.turn.step, Some(StepKind::DeclareBlockers)) {
                    PlayerId(2)
                } else {
                    active
                };
                commit(engine, id, player, command);
            }
            PriorityState::TriggerPlacement { .. } => {
                let pending = engine.pending_trigger_order_decision().unwrap();
                let command = pending.choose(pending.candidates.clone()).unwrap();
                commit(engine, id, pending.player, command);
            }
        }
    }
}
