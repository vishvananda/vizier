#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    EventSeq, FlowAddress, FlowScheduler, FlowStatus, GameFlowState, InfluenceSnapshot,
    PendingTrigger, StackState, StateRevision, VecDeque, WireError, core,
    decode_ability_definition_id, decode_combat, decode_entity, decode_game_id, decode_object_id,
    decode_player, decode_priority, decode_reference, decode_region_id, decode_rule_tag,
    decode_team_id, decode_trigger_id, decode_turn, decode_typed, encode_ability_definition_id,
    encode_combat, encode_entity, encode_game_id, encode_object_id, encode_player, encode_priority,
    encode_reference, encode_region_id, encode_rule_tag, encode_team_id, encode_trigger_id,
    encode_turn, encode_typed, required, wire,
};
use crate::state::ObjectReference;

pub(crate) fn encode_pending_trigger(value: &PendingTrigger) -> wire::PendingTrigger {
    let PendingTrigger {
        id,
        origin,
        placement,
        controller,
        caused_by,
        captured,
    } = value;
    let (ability, program, source, inherent_ability) = match origin {
        crate::state::PendingTriggerOrigin::Card {
            ability,
            program,
            source,
        } => (
            Some(encode_ability_definition_id(*ability)),
            Some(crate::wire::encode_program_id(*program)),
            Some(encode_reference(source)),
            0,
        ),
        crate::state::PendingTriggerOrigin::Inherent(kind) => {
            (None, None, None, super::speed::encode_kind(*kind))
        }
    };
    wire::PendingTrigger {
        id: Some(encode_trigger_id(*id)),
        ability,
        inherent_ability,
        inherent_recipient: match origin {
            crate::state::PendingTriggerOrigin::Inherent(kind) => {
                super::speed::encode_kind_player(*kind)
            }
            crate::state::PendingTriggerOrigin::Card { .. } => None,
        },
        program,
        placement: match placement {
            crate::state::TriggerPlacement::Waiting => 1,
            crate::state::TriggerPlacement::Ready => 2,
            crate::state::TriggerPlacement::Ordered => 3,
        },
        source,
        controller: Some(encode_player(*controller)),
        caused_by: Some(core::EventSeq { value: caused_by.0 }),
        captured: captured.iter().map(encode_typed).collect(),
    }
}
pub(crate) fn decode_pending_trigger(
    value: wire::PendingTrigger,
) -> Result<PendingTrigger, WireError> {
    let captured = value
        .captured
        .into_iter()
        .map(decode_typed)
        .collect::<Result<Vec<_>, _>>()?;
    let origin = if value.inherent_ability == 0 {
        if value.inherent_recipient.is_some() {
            return Err(WireError::new(
                crate::wire::WireErrorKind::InvalidDomain,
                "trigger.inherent_recipient",
            ));
        }
        crate::state::PendingTriggerOrigin::Card {
            ability: decode_ability_definition_id(value.ability, "trigger.ability")?,
            program: crate::wire::decode_program_id(value.program, "trigger.program")?,
            source: decode_reference(required(value.source, "trigger.source")?)?,
        }
    } else {
        let kind =
            super::speed::decode_kind_player(value.inherent_ability, value.inherent_recipient)?;
        let valid_capture = match captured.as_slice() {
            [] => !kind.requires_subject(),
            [crate::state::TypedValue::Object(_)] => kind.requires_subject(),
            _ => false,
        };
        if value.ability.is_some()
            || value.program.is_some()
            || value.source.is_some()
            || !valid_capture
        {
            return Err(WireError::new(
                crate::wire::WireErrorKind::InvalidDomain,
                "trigger.origin",
            ));
        }
        crate::state::PendingTriggerOrigin::Inherent(kind)
    };
    Ok(PendingTrigger {
        origin,
        id: decode_trigger_id(value.id, "trigger.id")?,
        placement: match value.placement {
            1 => crate::state::TriggerPlacement::Waiting,
            2 => crate::state::TriggerPlacement::Ready,
            3 => crate::state::TriggerPlacement::Ordered,
            _ => {
                return Err(WireError::new(
                    crate::wire::WireErrorKind::InvalidDomain,
                    "trigger.placement",
                ));
            }
        },
        controller: decode_player(required(value.controller, "trigger.controller")?),
        caused_by: EventSeq(required(value.caused_by, "trigger.caused_by")?.value),
        captured,
    })
}

pub(crate) fn encode_flow(value: &GameFlowState) -> wire::GameFlowState {
    let GameFlowState {
        id,
        status,
        turn,
        stack,
        priority,
        combat,
        pending_triggers,
        influence,
    } = value;
    wire::GameFlowState {
        id: Some(encode_entity(*id)),
        status: Some(encode_flow_status(status)),
        turn: Some(encode_turn(turn)),
        stack: Some(wire::StackState {
            region: Some(encode_region_id(stack.region)),
            resolving_since: stack.resolving_since.map(|time| time.0),
            illegal_slots: stack.illegal_slots.clone(),
            resolving_draw_floor: stack.resolving_draw_floor,
            resolution: stack.resolving.as_ref().map(|reference| match reference {
                ObjectReference::Live(object) => {
                    wire::stack_state::Resolution::Resolving(encode_object_id(*object))
                }
                ObjectReference::LastKnown(id) => {
                    wire::stack_state::Resolution::ResolvingLastKnown(crate::wire::encode_lki_id(
                        *id,
                    ))
                }
            }),
        }),
        priority: Some(encode_priority(priority)),
        combat: combat.as_deref().map(encode_combat),
        pending_triggers: pending_triggers
            .iter()
            .map(encode_pending_trigger)
            .collect(),
        influence: Some(wire::InfluenceSnapshot {
            players: influence
                .players
                .iter()
                .copied()
                .map(encode_player)
                .collect(),
            teams: influence
                .teams
                .iter()
                .copied()
                .map(encode_team_id)
                .collect(),
            policy_rule: Some(encode_rule_tag(influence.policy)),
            captured_at: Some(core::StateRevision {
                value: influence.captured_at.0,
            }),
        }),
    }
}
pub(crate) fn decode_flow(value: wire::GameFlowState) -> Result<GameFlowState, WireError> {
    let stack = required(value.stack, "flow.stack")?;
    let influence = required(value.influence, "flow.influence")?;
    Ok(GameFlowState {
        id: decode_entity(required(value.id, "flow.id")?)?,
        status: decode_flow_status(required(value.status, "flow.status")?)?,
        turn: decode_turn(required(value.turn, "flow.turn")?)?,
        stack: StackState {
            region: decode_region_id(stack.region, "flow.stack.region")?,
            resolving_since: stack.resolving_since.map(crate::state::Timestamp),
            illegal_slots: stack.illegal_slots,
            resolving_draw_floor: stack.resolving_draw_floor,
            resolving: stack
                .resolution
                .map(|reference| match reference {
                    wire::stack_state::Resolution::Resolving(object) => {
                        decode_object_id(object).map(ObjectReference::Live)
                    }
                    wire::stack_state::Resolution::ResolvingLastKnown(id) => Ok(
                        ObjectReference::LastKnown(crate::state::LastKnownId::from_index(id.value)),
                    ),
                })
                .transpose()?,
        },
        priority: decode_priority(required(value.priority, "flow.priority")?)?,
        combat: value
            .combat
            .map(decode_combat)
            .transpose()?
            .map(vizier_core::Shared::new),
        pending_triggers: value
            .pending_triggers
            .into_iter()
            .map(decode_pending_trigger)
            .collect::<Result<VecDeque<_>, _>>()?,
        influence: InfluenceSnapshot {
            players: influence.players.into_iter().map(decode_player).collect(),
            teams: influence
                .teams
                .into_iter()
                .map(|value| decode_team_id(Some(value), "influence.teams"))
                .collect::<Result<_, _>>()?,
            policy: decode_rule_tag(influence.policy_rule, "influence.policy_rule")?,
            captured_at: StateRevision(
                required(influence.captured_at, "influence.revision")?.value,
            ),
        }
        .into(),
    })
}

pub(crate) fn encode_flow_status(value: &FlowStatus) -> wire::FlowStatus {
    use wire::flow_status::Kind;
    wire::FlowStatus {
        kind: Some(match value {
            FlowStatus::Runnable { ticket } => Kind::RunnableTicket(*ticket),
            FlowStatus::AwaitingDecision { decision } => {
                Kind::AwaitingDecision(core::DecisionId { value: decision.0 })
            }
            FlowStatus::SuspendedBySubgame { child } => {
                Kind::SuspendedBySubgame(encode_game_id(*child))
            }
            FlowStatus::Complete { event } => Kind::Complete(core::EventSeq { value: event.0 }),
        }),
    }
}
pub(crate) fn decode_flow_status(value: wire::FlowStatus) -> Result<FlowStatus, WireError> {
    use wire::flow_status::Kind;
    match required(value.kind, "flow_status.kind")? {
        Kind::RunnableTicket(ticket) => Ok(FlowStatus::Runnable { ticket }),
        Kind::AwaitingDecision(value) => Ok(FlowStatus::AwaitingDecision {
            decision: vizier_core::DecisionId(value.value),
        }),
        Kind::SuspendedBySubgame(value) => Ok(FlowStatus::SuspendedBySubgame {
            child: decode_game_id(Some(value), "flow_status.suspended_by_subgame")?,
        }),
        Kind::Complete(value) => Ok(FlowStatus::Complete {
            event: EventSeq(value.value),
        }),
    }
}

pub(crate) fn encode_scheduler(value: &FlowScheduler) -> wire::FlowScheduler {
    let FlowScheduler {
        active,
        runnable,
        current,
        next_ticket,
    } = value;
    wire::FlowScheduler {
        active: Some(encode_flow_address(active)),
        runnable: runnable.iter().map(encode_flow_address).collect(),
        current: current.map(|value| encode_flow_address(&value)),
        next_ticket: *next_ticket,
    }
}

pub(crate) fn decode_scheduler(value: wire::FlowScheduler) -> Result<FlowScheduler, WireError> {
    Ok(FlowScheduler {
        active: decode_flow_address(super::required(value.active, "scheduler.active")?)?,
        runnable: value
            .runnable
            .into_iter()
            .map(decode_flow_address)
            .collect::<Result<_, _>>()?,
        current: value.current.map(decode_flow_address).transpose()?,
        next_ticket: value.next_ticket,
    })
}

pub(crate) fn encode_flow_address(value: &FlowAddress) -> wire::FlowAddress {
    let FlowAddress { game, flow } = value;
    wire::FlowAddress {
        game: Some(encode_game_id(*game)),
        flow: Some(encode_entity(*flow)),
    }
}

pub(crate) fn decode_flow_address(value: wire::FlowAddress) -> Result<FlowAddress, WireError> {
    Ok(FlowAddress {
        game: decode_game_id(value.game, "game")?,
        flow: decode_entity(required(value.flow, "flow_address.flow")?)?,
    })
}

pub(crate) fn encode_end_reason(value: crate::state::EndReason) -> wire::EndReason {
    use wire::end_reason::Kind;
    wire::EndReason {
        kind: Some(match value {
            crate::state::EndReason::LifeTotal => Kind::LifeTotal(wire::Empty {}),
            crate::state::EndReason::EmptyLibrary => Kind::EmptyLibrary(wire::Empty {}),
            crate::state::EndReason::Concession => Kind::Concession(wire::Empty {}),
            crate::state::EndReason::Rule(value) => Kind::Rule(encode_rule_tag(value)),
        }),
    }
}

pub(crate) fn decode_end_reason(
    value: wire::EndReason,
) -> Result<crate::state::EndReason, WireError> {
    use wire::end_reason::Kind;
    match required(value.kind, "end_reason.kind")? {
        Kind::LifeTotal(_) => Ok(crate::state::EndReason::LifeTotal),
        Kind::EmptyLibrary(_) => Ok(crate::state::EndReason::EmptyLibrary),
        Kind::Concession(_) => Ok(crate::state::EndReason::Concession),
        Kind::Rule(value) => Ok(crate::state::EndReason::Rule(decode_rule_tag(
            Some(value),
            "end_reason.rule",
        )?)),
    }
}

pub(crate) fn encode_outcome(value: crate::state::PlayerOutcome) -> wire::PlayerOutcome {
    let crate::state::PlayerOutcome { player, result } = value;
    wire::PlayerOutcome {
        player: Some(encode_player(player)),
        result: match result {
            crate::state::WinLossDraw::Win => wire::PlayerResult::Win as i32,
            crate::state::WinLossDraw::Loss => wire::PlayerResult::Loss as i32,
            crate::state::WinLossDraw::Draw => wire::PlayerResult::Draw as i32,
        },
    }
}

pub(crate) fn decode_outcome(
    value: wire::PlayerOutcome,
) -> Result<crate::state::PlayerOutcome, WireError> {
    Ok(crate::state::PlayerOutcome {
        player: decode_player(required(value.player, "outcome.player")?),
        result: match wire::PlayerResult::try_from(value.result) {
            Ok(wire::PlayerResult::Win) => crate::state::WinLossDraw::Win,
            Ok(wire::PlayerResult::Loss) => crate::state::WinLossDraw::Loss,
            Ok(wire::PlayerResult::Draw) => crate::state::WinLossDraw::Draw,
            Ok(wire::PlayerResult::Unspecified) | Err(_) => {
                return Err(WireError::new(
                    super::super::WireErrorKind::UnknownEnum,
                    "outcome.result",
                ));
            }
        },
    })
}

#[cfg(test)]
mod trigger_tests {
    use super::*;
    use crate::state::{ObjectReference, TriggerId};
    use vizier_content_magic::{AbilityDefId, ProgramId};
    use vizier_core::{ObjectId, PlayerId};

    #[test]
    fn queued_trigger_codec_requires_and_preserves_selected_program() {
        super::super::regions::paradox_tests::nonhand_usage_round_trips();
        super::super::regions::upkeep_history_tests::previous_turn_spell_counts_round_trip_independently_of_current_counts();
        let inherent = PendingTrigger {
            id: TriggerId(2),
            origin: crate::state::PendingTriggerOrigin::Inherent(
                crate::state::InherentAbilityKind::IncreaseSpeed,
            ),
            placement: crate::state::TriggerPlacement::Waiting,
            controller: PlayerId(1),
            caused_by: EventSeq(5),
            captured: Vec::new(),
        };
        let encoded_inherent = encode_pending_trigger(&inherent);
        assert!(encoded_inherent.source.is_none());
        assert!(encoded_inherent.ability.is_none());
        assert!(encoded_inherent.program.is_none());
        assert_eq!(
            decode_pending_trigger(encoded_inherent.clone()).unwrap(),
            inherent
        );
        for kind in [
            crate::state::InherentAbilityKind::TakeInitiative(PlayerId(2)),
            crate::state::InherentAbilityKind::VentureIntoUndercity,
        ] {
            let mut typed = inherent.clone();
            typed.origin = crate::state::PendingTriggerOrigin::Inherent(kind);
            assert_eq!(
                decode_pending_trigger(encode_pending_trigger(&typed)).unwrap(),
                typed
            );
        }
        let mut unknown = encoded_inherent.clone();
        unknown.inherent_ability = 999;
        assert!(decode_pending_trigger(unknown).is_err());
        let mut missing_recipient = encoded_inherent.clone();
        missing_recipient.inherent_ability = 4;
        assert!(decode_pending_trigger(missing_recipient).is_err());
        let mut invented_source = encoded_inherent;
        invented_source.source = Some(encode_reference(&ObjectReference::Live(
            ObjectId::from_parts(2, 1),
        )));
        assert!(decode_pending_trigger(invented_source).is_err());

        super::super::speed::tests::speed_and_inherent_ability_round_trip_and_reject_invalid_domains();
        let trigger = PendingTrigger {
            id: TriggerId(1),
            origin: crate::state::PendingTriggerOrigin::Card {
                ability: AbilityDefId::from_index(3),
                program: ProgramId::from_index(17),
                source: ObjectReference::Live(ObjectId::from_parts(2, 1)),
            },
            placement: crate::state::TriggerPlacement::Ready,
            controller: PlayerId(1),
            caused_by: EventSeq(4),
            captured: Vec::new(),
        };
        let encoded = encode_pending_trigger(&trigger);
        assert_eq!(
            decode_pending_trigger(encoded.clone()).expect("round trip"),
            trigger
        );
        let mut missing = encoded;
        missing.program = None;
        assert!(decode_pending_trigger(missing).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    #[test]
    fn resolution_reference_round_trips_and_preserves_live_wire_bytes() {
        #[derive(Clone, PartialEq, Message)]
        struct LegacyStack {
            #[prost(message, optional, tag = "1")]
            region: Option<wire::RegionId>,
            #[prost(message, optional, tag = "2")]
            resolving: Option<core::ObjectId>,
        }
        let match_id = vizier_core::MatchId([1; 16]);
        let state = crate::state::MagicState::new_two_player(
            match_id,
            [vizier_core::PlayerId(1), vizier_core::PlayerId(2)],
            vizier_core::DeterministicRng::new(match_id, [2; 32], 0).snapshot(),
        )
        .unwrap();
        let mut flow = state.root_instance().flows.iter().next().unwrap().1.clone();
        for reference in [
            None,
            Some(ObjectReference::Live(vizier_core::ObjectId::from_parts(
                5, 2,
            ))),
            Some(ObjectReference::LastKnown(
                crate::state::LastKnownId::from_index(7),
            )),
        ] {
            flow.stack.resolving = reference.clone();
            let encoded = encode_flow(&flow);
            assert_eq!(decode_flow(encoded.clone()).unwrap(), flow);
            if !matches!(reference, Some(ObjectReference::LastKnown(_))) {
                assert_eq!(
                    encoded.stack.unwrap().encode_to_vec(),
                    LegacyStack {
                        region: Some(encode_region_id(flow.stack.region)),
                        resolving: flow.stack.live_resolving().map(encode_object_id),
                    }
                    .encode_to_vec()
                );
            }
        }
    }
}
