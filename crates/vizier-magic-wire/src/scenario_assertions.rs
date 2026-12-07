use std::fmt;

use prost::Message;
use vizier_core::PlayerId;
use vizier_protocol::vizier::{core::v1 as core, protocol::v1 as protocol, test::v1 as test};

use super::{MagicEngine, MagicOutcome, active_game, object_definition};
use crate::state::{EndReason, MatchStatus, RegionScope, WinLossDraw, ZoneKind};
use crate::{CommandRejection, ScenarioError, decode_view, encode_view};

pub(super) fn assert_transition(
    engine: &MagicEngine,
    outcome: &MagicOutcome,
    expected: &test::MagicExpectedTransition,
) -> Result<(), ScenarioError> {
    let actual = match outcome {
        MagicOutcome::Rejected(_) => core::TransitionKind::Rejected,
        MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_) => core::TransitionKind::Suspended,
        MagicOutcome::Committed(_) => core::TransitionKind::Committed,
        MagicOutcome::Faulted(_) => core::TransitionKind::Faulted,
        MagicOutcome::DecisionAborted => core::TransitionKind::Cancelled,
        MagicOutcome::WorkYield(_) => {
            return Err(ScenarioError::UnexpectedShape(
                "scenario submission exposed internal work yield",
            ));
        }
    };
    if expected.kind != actual as i32 {
        return Err(ScenarioError::mismatch(
            "transition.kind",
            core::TransitionKind::try_from(expected.kind)
                .map_or("UNKNOWN", |value| value.as_str_name()),
            actual.as_str_name(),
        ));
    }
    let expected_rejection = expected.rejection.map(decode_rejection).transpose()?;
    match (outcome, expected_rejection) {
        (MagicOutcome::Rejected(actual), Some(expected)) if *actual != expected => {
            return Err(ScenarioError::mismatch(
                "transition.rejection",
                format_args!("{expected:?}"),
                format_args!("{actual:?}"),
            ));
        }
        (MagicOutcome::Rejected(_), _) | (_, None) => {}
        (_, Some(_)) => {
            return Err(ScenarioError::InvalidInput {
                field: "transition.rejection",
                reason: "a rejection was supplied for a non-rejected outcome",
            });
        }
    }
    if let Some(expected) = expected.decision_pending {
        let actual = matches!(
            outcome,
            MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedManaAbility(_)
                | MagicOutcome::SuspendedPayment(_)
        );
        if expected != actual {
            return Err(ScenarioError::mismatch(
                "transition.decision_pending",
                expected,
                actual,
            ));
        }
    }
    if let Some(state) = &expected.state {
        assert_state(engine, state)?;
    }
    for viewer in &expected.viewers {
        assert_viewer(engine, viewer)?;
    }
    Ok(())
}

fn assert_state(
    engine: &MagicEngine,
    expected: &test::MagicStateAssertions,
) -> Result<(), ScenarioError> {
    check("revision", expected.revision, &engine.state().revision().0)?;
    check(
        "next_event",
        expected.next_event,
        &engine.state().next_event().0,
    )?;
    let viewer =
        active_game(engine)
            .player_ring
            .first()
            .copied()
            .ok_or(ScenarioError::UnexpectedShape(
                "active player ring is empty",
            ))?;
    let view = protocol_view(engine, viewer)?;
    check(
        "active_player",
        expected.active_player,
        &view.turn.active_player.map_or(0, |value| value.0),
    )?;
    check(
        "priority_player",
        expected.priority_player,
        &view.priority.holder.map_or(0, |value| value.0),
    )?;
    check(
        "stack_size",
        expected.stack_size,
        &u32::try_from(view.stack.len())
            .map_err(|_| ScenarioError::NumericOverflow("state.stack_size"))?,
    )?;
    if let Some(expected) = expected.game_ended {
        let ended = matches!(engine.state().status(), MatchStatus::Ended { .. });
        if ended != expected {
            return Err(ScenarioError::mismatch("state.game_ended", expected, ended));
        }
    }
    if let Some(expected) = expected.end_reason {
        let actual = match engine.state().status() {
            MatchStatus::Ended { reason, .. } => encode_end_reason(*reason),
            MatchStatus::InProgress => test::MagicEndReason::Unspecified,
        };
        if expected != actual as i32 {
            return Err(ScenarioError::mismatch(
                "state.end_reason",
                test::MagicEndReason::try_from(expected)
                    .map_or("UNKNOWN", |value| value.as_str_name()),
                actual.as_str_name(),
            ));
        }
    }
    if !expected.winners.is_empty() {
        let actual = winners(engine);
        if expected.winners != actual {
            return Err(ScenarioError::mismatch(
                "state.winners",
                format_args!("{:?}", expected.winners),
                format_args!("{actual:?}"),
            ));
        }
    }
    for player in &expected.players {
        assert_player(engine, player)?;
    }
    for zone in &expected.zones {
        assert_zone(engine, zone)?;
    }
    Ok(())
}

fn protocol_view(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Result<crate::MagicView, ScenarioError> {
    let envelope = protocol::ServerEnvelope {
        protocol: Some(protocol::ProtocolVersion { major: 1, minor: 0 }),
        match_id: Some(core::MatchId {
            value: engine.match_id().0.to_vec(),
        }),
        connection_id: Some(protocol::ConnectionId {
            value: [u8::try_from(viewer.0).unwrap_or(0); 16].to_vec(),
        }),
        server_message_seq: 1,
        revision: Some(core::StateRevision {
            value: engine.state().revision().0,
        }),
        first_event: None,
        last_event: None,
        command_id: None,
        payload: Some(protocol::server_envelope::Payload::MtgSnapshot(
            protocol::MagicSnapshotPayload {
                snapshot: Some(encode_view(&engine.project(viewer), 1)),
            },
        )),
    };
    let decoded = vizier_protocol::decode_server_frame(&envelope.encode_to_vec())
        .map_err(ScenarioError::from)?
        .into_inner();
    let Some(protocol::server_envelope::Payload::MtgSnapshot(payload)) = decoded.payload else {
        return Err(ScenarioError::UnexpectedShape(
            "decoded server payload changed kind",
        ));
    };
    decode_view(
        payload
            .snapshot
            .ok_or_else(|| ScenarioError::missing("decoded_snapshot.snapshot"))?,
    )
    .map_err(ScenarioError::from)
}

fn assert_player(
    engine: &MagicEngine,
    expected: &test::MagicPlayerAssertions,
) -> Result<(), ScenarioError> {
    let player = PlayerId(expected.player);
    let state = active_game(engine)
        .players
        .get(&player)
        .ok_or(ScenarioError::MissingPlayer(player))?;
    check("player.life", expected.life, &state.life.get())?;
    check(
        "player.library_size",
        expected.library_size,
        &region_size(engine, state.regions.library)?,
    )?;
    check(
        "player.hand_size",
        expected.hand_size,
        &region_size(engine, state.regions.hand)?,
    )?;
    check(
        "player.graveyard_size",
        expected.graveyard_size,
        &region_size(engine, state.regions.graveyard)?,
    )?;
    Ok(())
}

fn region_size(engine: &MagicEngine, region: crate::state::RegionId) -> Result<u32, ScenarioError> {
    let region = active_game(engine)
        .regions
        .get(region)
        .ok_or(ScenarioError::UnexpectedShape("missing region"))?;
    let nested = region
        .containers
        .iter()
        .map(|(_, value)| value.objects.len())
        .sum::<usize>();
    u32::try_from(region.loose_objects.len() + nested)
        .map_err(|_| ScenarioError::NumericOverflow("region size"))
}

fn assert_zone(
    engine: &MagicEngine,
    expected: &test::OracleZoneAssertion,
) -> Result<(), ScenarioError> {
    let definition = engine
        .card_pack()
        .id_for_oracle(&expected.oracle_id)
        .ok_or_else(|| ScenarioError::UnknownOracle(expected.oracle_id.clone()))?;
    let kind = decode_zone(expected.zone)?;
    let player = expected.player.map(PlayerId);
    let count = engine
        .state()
        .active_objects()
        .filter(|(_, object)| {
            if object_definition(object) != Some(definition) {
                return false;
            }
            let Some(region) = active_game(engine).regions.get(object.location.region) else {
                return false;
            };
            region.kind == kind
                && player.is_none_or(|player| region.scope == RegionScope::Player(player))
        })
        .count();
    let count = u32::try_from(count).map_err(|_| ScenarioError::NumericOverflow("zone count"))?;
    if count != expected.count {
        return Err(ScenarioError::mismatch(
            "zone.count",
            format_args!(
                "{} copies of {} in {kind:?}",
                expected.count, expected.oracle_id
            ),
            count,
        ));
    }
    Ok(())
}

fn decode_zone(value: i32) -> Result<ZoneKind, ScenarioError> {
    match test::MagicZone::try_from(value).map_err(|_| ScenarioError::InvalidInput {
        field: "zone.kind",
        reason: "unknown Magic zone",
    })? {
        test::MagicZone::Library => Ok(ZoneKind::Library),
        test::MagicZone::Hand => Ok(ZoneKind::Hand),
        test::MagicZone::Graveyard => Ok(ZoneKind::Graveyard),
        test::MagicZone::Battlefield => Ok(ZoneKind::Battlefield),
        test::MagicZone::Stack => Ok(ZoneKind::Stack),
        test::MagicZone::Exile => Ok(ZoneKind::Exile),
        test::MagicZone::Command => Ok(ZoneKind::Command),
        test::MagicZone::Ante => Ok(ZoneKind::Ante),
        test::MagicZone::Unspecified => Err(ScenarioError::InvalidInput {
            field: "zone.kind",
            reason: "Magic zone is unspecified",
        }),
    }
}

fn decode_rejection(value: i32) -> Result<CommandRejection, ScenarioError> {
    use test::MagicCommandRejection as Test;
    Ok(
        match Test::try_from(value).map_err(|_| ScenarioError::InvalidInput {
            field: "transition.rejection",
            reason: "unknown command rejection",
        })? {
            Test::Unspecified => {
                return Err(ScenarioError::InvalidInput {
                    field: "transition.rejection",
                    reason: "command rejection is unspecified",
                });
            }
            Test::AttackDeclarationUnavailable => CommandRejection::AttackDeclarationUnavailable,
            Test::BlockDeclarationUnavailable => CommandRejection::BlockDeclarationUnavailable,
            Test::CannotCastLand => CommandRejection::CannotCastLand,
            Test::CannotPay => CommandRejection::CannotPay,
            Test::CombatDamageAssignmentUnavailable => {
                CommandRejection::CombatDamageAssignmentUnavailable
            }
            Test::CombatDamageOverflow => CommandRejection::CombatDamageOverflow,
            Test::CombatDamageTotal => CommandRejection::CombatDamageTotal,
            Test::CommandIdPayloadMismatch => CommandRejection::CommandIdPayloadMismatch,
            Test::DecisionPending => CommandRejection::DecisionPending,
            Test::DuplicateCombatDamageRecipient => {
                CommandRejection::DuplicateCombatDamageRecipient
            }
            Test::GameEnded => CommandRejection::GameEnded,
            Test::IllegalAttacker => CommandRejection::IllegalAttacker,
            Test::IllegalBlocker => CommandRejection::IllegalBlocker,
            Test::IllegalCombatDamageAssignment => CommandRejection::IllegalCombatDamageAssignment,
            Test::IllegalCombatDamageRecipient => CommandRejection::IllegalCombatDamageRecipient,
            Test::IllegalDefender => CommandRejection::IllegalDefender,
            Test::IllegalPaymentDecision => CommandRejection::IllegalPaymentDecision,
            Test::IllegalTargetDecision => CommandRejection::IllegalTargetDecision,
            Test::IncompleteCombatDamageAssignment => {
                CommandRejection::IncompleteCombatDamageAssignment
            }
            Test::InvalidActor => CommandRejection::InvalidActor,
            Test::InvalidInFlightCast => CommandRejection::InvalidInFlightCast,
            Test::LandLimit => CommandRejection::LandLimit,
            Test::LandTiming => CommandRejection::LandTiming,
            Test::ManaSourceUnavailable => CommandRejection::ManaSourceUnavailable,
            Test::NoLegalTargets => CommandRejection::NoLegalTargets,
            Test::NoPendingCommand => CommandRejection::NoPendingCommand,
            Test::NoPendingDecision => CommandRejection::NoPendingDecision,
            Test::NoPriority => CommandRejection::NoPriority,
            Test::NotCard => CommandRejection::NotCard,
            Test::NotDefendingPlayer => CommandRejection::NotDefendingPlayer,
            Test::NotInHand => CommandRejection::NotInHand,
            Test::NotLand => CommandRejection::NotLand,
            Test::NotManaLand => CommandRejection::NotManaLand,
            Test::OpeningHandAlreadyKept => CommandRejection::OpeningHandAlreadyKept,
            Test::OpeningHandClosed => CommandRejection::OpeningHandClosed,
            Test::PriorityUnavailable => CommandRejection::PriorityUnavailable,
            Test::SorceryTiming => CommandRejection::SorceryTiming,
            Test::StaleRevision => CommandRejection::StaleRevision,
            Test::TargetContextChanged => CommandRejection::TargetContextChanged,
            Test::UnknownObject => CommandRejection::UnknownObject,
            Test::UnknownPaymentSource => CommandRejection::UnknownPaymentSource,
            Test::UnknownPlayer => CommandRejection::UnknownPlayer,
            Test::WrongMatch => CommandRejection::WrongMatch,
        },
    )
}

fn assert_viewer(
    engine: &MagicEngine,
    expected: &test::MagicViewerAssertions,
) -> Result<(), ScenarioError> {
    let viewer = PlayerId(expected.viewer);
    let view = protocol_view(engine, viewer)?;
    if let Some(expected_decision) = expected.has_decision {
        let actual = view.decision.is_some();
        if actual != expected_decision {
            return Err(ScenarioError::mismatch(
                "viewer.has_decision",
                expected_decision,
                actual,
            ));
        }
    }
    if let Some(expected_ended) = expected.game_ended {
        let actual = view.terminal.is_some();
        if expected_ended != actual {
            return Err(ScenarioError::mismatch(
                "viewer.game_ended",
                expected_ended,
                actual,
            ));
        }
    }
    if !expected.winners.is_empty() {
        let actual = view
            .terminal
            .as_ref()
            .map(|terminal| terminal.winners.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|player| player.0)
            .collect::<Vec<_>>();
        if expected.winners != actual {
            return Err(ScenarioError::mismatch(
                "viewer.winners",
                format_args!("{:?}", expected.winners),
                format_args!("{actual:?}"),
            ));
        }
    }
    let battlefield = view
        .battlefield
        .iter()
        .map(|value| match value.definition {
            vizier_magic::VisiblePermanentDefinition::Card(definition) => {
                oracle(engine, definition)
            }
            vizier_magic::VisiblePermanentDefinition::Token(definition) => engine
                .card_pack()
                .catalog()
                .token(definition)
                .and_then(|token| {
                    engine
                        .card_pack()
                        .catalog()
                        .registries
                        .card_names
                        .get(token.name)
                })
                .map(|name| format!("token:{}", name.external_id))
                .ok_or_else(|| ScenarioError::MissingDefinition(definition.index())),
            vizier_magic::VisiblePermanentDefinition::FaceDown => Ok("face-down".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if battlefield != expected.battlefield_oracle_ids {
        return Err(ScenarioError::mismatch(
            "viewer.battlefield",
            format_args!("{:?}", expected.battlefield_oracle_ids),
            format_args!("{battlefield:?}"),
        ));
    }
    for expected_player in &expected.players {
        let player = view
            .players
            .iter()
            .find(|value| value.id.0 == expected_player.player)
            .ok_or(ScenarioError::MissingPlayer(PlayerId(
                expected_player.player,
            )))?;
        check("viewer.player.life", expected_player.life, &player.life)?;
        check(
            "viewer.player.hand_size",
            expected_player.hand_size,
            &player.hand_size,
        )?;
        let hand = player
            .hand
            .iter()
            .map(|value| oracle(engine, value.definition))
            .collect::<Result<Vec<_>, _>>()?;
        if hand != expected_player.visible_hand_oracle_ids {
            return Err(ScenarioError::mismatch(
                "viewer.player.visible_hand",
                format_args!("{:?}", expected_player.visible_hand_oracle_ids),
                format_args!("{hand:?}"),
            ));
        }
    }
    Ok(())
}

fn oracle(engine: &MagicEngine, definition: crate::DefinitionId) -> Result<String, ScenarioError> {
    engine
        .card_pack()
        .get(definition)
        .map(|value| value.oracle_id.clone())
        .ok_or_else(|| ScenarioError::MissingDefinition(definition.index()))
}

fn encode_end_reason(value: EndReason) -> test::MagicEndReason {
    match value {
        EndReason::LifeTotal => test::MagicEndReason::LifeTotal,
        EndReason::EmptyLibrary => test::MagicEndReason::EmptyLibrary,
        EndReason::Concession | EndReason::Rule(_) => test::MagicEndReason::Unspecified,
    }
}

fn winners(engine: &MagicEngine) -> Vec<u32> {
    match engine.state().status() {
        MatchStatus::Ended { outcomes, .. } => outcomes
            .iter()
            .filter(|outcome| outcome.result == WinLossDraw::Win)
            .map(|outcome| outcome.player.0)
            .collect(),
        MatchStatus::InProgress => Vec::new(),
    }
}

fn check<T>(name: &'static str, expected: Option<T>, actual: &T) -> Result<(), ScenarioError>
where
    T: fmt::Display + PartialEq,
{
    if let Some(expected) = expected
        && expected != *actual
    {
        return Err(ScenarioError::mismatch(name, expected, actual));
    }
    Ok(())
}
