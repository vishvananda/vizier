use super::domain_codec::{decode_duration, encode_duration};
use vizier_core::ObjectId;
use vizier_magic::state::{Duration, FlowId, GameInstanceId, ObjectReference, TurnId, TurnIdRef};

pub(crate) fn forecast_duration_round_trips() {
    let duration = Duration::ForecastReveal {
        source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
        scope: TurnIdRef {
            game: GameInstanceId::from_index(0),
            flow: FlowId::from_parts(0, 1),
            turn: TurnId(2),
        },
    };
    assert_eq!(
        decode_duration(encode_duration(&duration)).unwrap(),
        duration
    );
}

use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{PriorityState, StepKind};
use crate::{
    AbilityActivation, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaPaymentChoice, SemanticLocation, SemanticRegionHandle, ViewerProjection,
};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};

fn submit(engine: &mut MagicEngine, id: &mut u64, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(*id),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    match engine.submit(meta, command) {
        MagicOutcome::Committed(_) => *id += 1,
        MagicOutcome::SuspendedPayment(payment) => submit(
            engine,
            id,
            player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        ),
        other => panic!("forecast command: {other:?}"),
    }
}

fn assert_views_roundtrip(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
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
        let view = engine
            .player_view(
                &mut ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(SemanticLocation {
                        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                        container: None,
                    })
                },
            )
            .unwrap();
        let bytes = super::encode_player_view(&view).unwrap();
        assert_eq!(
            super::decode_player_view(&bytes, engine.card_pack()).unwrap(),
            view
        );
    }
}

pub(crate) fn forecast_player_views_roundtrip_before_during_and_after_reveal() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f057","name":"Generic Forecast Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Forecast — {0}, Reveal this creature from your hand: You gain 2 life.","power":"1","toughness":"1","keywords":["Forecast"]}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    let definition = pack.id_for_name("Generic Forecast Subject").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([59; 16]),
        [59; 32],
        pack,
        [
            (PlayerId(1), vec![definition; 12]),
            (PlayerId(2), vec![definition; 12]),
        ],
        1,
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..100 {
        let view = engine.project(PlayerId(1));
        if view.turn.step == Some(StepKind::Upkeep) && view.turn.active_player == Some(PlayerId(1))
        {
            break;
        }
        if let Some(holder) = view.priority.holder {
            submit(&mut engine, &mut id, holder, MagicCommand::PassPriority);
        } else {
            let active = view.turn.active_player.unwrap();
            let defender = PlayerId(active.0 % 2 + 1);
            if view.turn.step == Some(StepKind::DeclareBlockers) {
                submit(
                    &mut engine,
                    &mut id,
                    defender,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                );
            } else {
                assert_eq!(view.turn.step, Some(StepKind::DeclareAttackers));
                submit(
                    &mut engine,
                    &mut id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender,
                        bands: Vec::new(),
                    },
                );
            }
        }
    }
    assert_eq!(
        engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step,
        Some(StepKind::Upkeep)
    );
    assert_views_roundtrip(&engine);
    let context = engine.state().active_flow_context().unwrap();
    let hand = context
        .objects_in(
            context
                .location(crate::state::ZoneKind::Hand, Some(PlayerId(1)))
                .unwrap(),
        )
        .unwrap()[0];
    submit(
        &mut engine,
        &mut id,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: hand,
                ability_ordinal: 0,
            },
        },
    );
    assert_views_roundtrip(&engine);
    for _ in 0..2 {
        let PriorityState::Window { holder, .. } = engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .priority
        else {
            panic!("priority");
        };
        submit(&mut engine, &mut id, holder, MagicCommand::PassPriority);
    }
    assert_views_roundtrip(&engine);
    for _ in 0..2 {
        let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
        submit(&mut engine, &mut id, holder, MagicCommand::PassPriority);
    }
    assert_views_roundtrip(&engine);
}
