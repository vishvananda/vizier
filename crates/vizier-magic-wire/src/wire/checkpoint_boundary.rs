use vizier_core::{CheckedI64, EventSeq, MatchId};
use vizier_protocol::vizier::{core::v1 as core, mtg::private::v2 as private};

use super::in_flight::{decode_command_meta, encode_command_meta};
use super::{
    WireError, WireErrorKind, bounded, decode_ability_definition_id, decode_boundary,
    decode_command_origin, decode_event, decode_player, decode_reference, decode_state,
    decode_typed, encode_ability_definition_id, encode_boundary, encode_command_origin,
    encode_event, encode_player, encode_reference, encode_state, encode_typed, required,
};
use crate::{
    BoundaryGameFrame, BoundaryObservedTrigger, BoundaryTurnStart, BoundaryWork, CardPack,
};

pub(super) fn encode_boundary_work(value: &BoundaryWork) -> private::BoundaryWork {
    // Exhaustive on purpose: extending boundary work requires a wire decision.
    let BoundaryWork {
        meta,
        working_state,
        events,
        observed_triggers,
        observed_through,
        frame:
            BoundaryGameFrame {
                address,
                turn_start,
                priority_holder,
            },
        parent,
        stage,
        completed_iterations,
        completed_slices,
        work_budget,
        evaluation,
    } = value;
    private::BoundaryWork {
        address: Some(crate::wire::topology::encode_flow_address(address)),
        meta: Some(encode_command_meta(*meta)),
        working_state: Some(encode_state(working_state)),
        events: events.iter().map(encode_event).collect(),
        observed_triggers: observed_triggers
            .iter()
            .map(encode_boundary_trigger)
            .collect(),
        observed_through: observed_through.map(|sequence| core::EventSeq { value: sequence.0 }),
        turn_start: turn_start.map(encode_boundary_turn_start),
        priority_holder: priority_holder.map(encode_player),
        parent: parent.map(|parent| core::EventSeq { value: parent.0 }),
        stage: encode_boundary(*stage),
        completed_iterations: *completed_iterations,
        completed_slices: *completed_slices,
        work_budget: *work_budget,
        origin: Some(encode_command_origin(meta.origin)),
        evaluation: evaluation
            .as_ref()
            .map(crate::wire::evaluation::encode_work),
    }
}

pub(super) fn decode_boundary_work(
    value: private::BoundaryWork,
    match_id: MatchId,
    pack: &CardPack,
) -> Result<BoundaryWork, WireError> {
    bounded(value.events.len(), "boundary_work.events")?;
    bounded(
        value.observed_triggers.len(),
        "boundary_work.observed_triggers",
    )?;
    let working_state = decode_state(required(
        value.working_state,
        "boundary_work.working_state",
    )?)?;
    crate::state::validate_pinned_content(&working_state, pack).map_err(|_| {
        WireError::new(
            WireErrorKind::InvalidContentReference,
            "boundary_work.working_state",
        )
    })?;
    let origin = decode_command_origin(required(value.origin, "boundary_work.origin")?)?;
    Ok(BoundaryWork {
        meta: decode_command_meta(
            required(value.meta, "boundary_work.meta")?,
            match_id,
            origin,
        )?,
        working_state,
        events: value
            .events
            .into_iter()
            .map(|event| decode_event(event, match_id))
            .collect::<Result<_, _>>()?,
        observed_triggers: value
            .observed_triggers
            .into_iter()
            .map(decode_boundary_trigger)
            .collect::<Result<_, _>>()?,
        observed_through: value
            .observed_through
            .map(|sequence| EventSeq(sequence.value)),
        frame: crate::BoundaryGameFrame {
            address: crate::wire::topology::decode_flow_address(required(
                value.address,
                "boundary_work.address",
            )?)?,
            turn_start: value
                .turn_start
                .map(decode_boundary_turn_start)
                .transpose()?,
            priority_holder: value.priority_holder.map(decode_player),
        },
        parent: value.parent.map(|parent| EventSeq(parent.value)),
        stage: decode_boundary(value.stage)?,
        completed_iterations: value.completed_iterations,
        completed_slices: value.completed_slices,
        work_budget: value.work_budget,
        evaluation: value
            .evaluation
            .map(crate::wire::evaluation::decode_work)
            .transpose()?,
    })
}

fn encode_boundary_trigger(value: &BoundaryObservedTrigger) -> private::BoundaryObservedTrigger {
    let BoundaryObservedTrigger {
        address,
        ability,
        program,
        source,
        controller,
        caused_by,
        captured,
    } = value;
    private::BoundaryObservedTrigger {
        address: Some(crate::wire::topology::encode_flow_address(address)),
        ability: Some(encode_ability_definition_id(*ability)),
        program: Some(super::encode_program_id(*program)),
        source: Some(encode_reference(source)),
        controller: Some(encode_player(*controller)),
        caused_by: Some(core::EventSeq { value: caused_by.0 }),
        captured: captured.iter().map(encode_typed).collect(),
    }
}

fn decode_boundary_trigger(
    value: private::BoundaryObservedTrigger,
) -> Result<BoundaryObservedTrigger, WireError> {
    bounded(value.captured.len(), "boundary_work.trigger.captured")?;
    Ok(BoundaryObservedTrigger {
        address: crate::wire::topology::decode_flow_address(required(
            value.address,
            "boundary_work.trigger.address",
        )?)?,
        ability: decode_ability_definition_id(value.ability, "boundary_work.trigger.ability")?,
        program: super::decode_program_id(value.program, "boundary_work.trigger.program")?,
        source: decode_reference(required(value.source, "boundary_work.trigger.source")?)?,
        controller: decode_player(required(
            value.controller,
            "boundary_work.trigger.controller",
        )?),
        caused_by: EventSeq(required(value.caused_by, "boundary_work.trigger.caused_by")?.value),
        captured: value
            .captured
            .into_iter()
            .map(decode_typed)
            .collect::<Result<_, _>>()?,
    })
}

fn encode_boundary_turn_start(value: BoundaryTurnStart) -> private::BoundaryTurnStart {
    let BoundaryTurnStart {
        player,
        untapped_lands,
    } = value;
    private::BoundaryTurnStart {
        player: Some(encode_player(player)),
        untapped_lands: untapped_lands.get(),
    }
}

fn decode_boundary_turn_start(
    value: private::BoundaryTurnStart,
) -> Result<BoundaryTurnStart, WireError> {
    Ok(BoundaryTurnStart {
        player: decode_player(required(value.player, "boundary_work.turn_start.player")?),
        untapped_lands: CheckedI64::new(value.untapped_lands),
    })
}

#[cfg(test)]
mod trigger_tests {
    use super::*;
    use crate::state::ObjectReference;
    use vizier_content_magic::{AbilityDefId, ProgramId};
    use vizier_core::{ObjectId, PlayerId};

    #[test]
    fn boundary_trigger_codec_requires_and_preserves_selected_program() {
        let trigger = BoundaryObservedTrigger {
            address: crate::state::FlowAddress {
                game: crate::state::GameInstanceId::from_index(2),
                flow: crate::state::FlowId::from_parts(3, 1),
            },
            ability: AbilityDefId::from_index(3),
            program: ProgramId::from_index(17),
            source: ObjectReference::Live(ObjectId::from_parts(2, 1)),
            controller: PlayerId(1),
            caused_by: EventSeq(4),
            captured: Vec::new(),
        };
        let encoded = encode_boundary_trigger(&trigger);
        assert_eq!(
            decode_boundary_trigger(encoded.clone()).expect("round trip"),
            trigger
        );
        let mut missing = encoded.clone();
        missing.program = None;
        assert!(decode_boundary_trigger(missing).is_err());
        let mut missing = encoded;
        missing.address = None;
        assert!(decode_boundary_trigger(missing).is_err());
    }
}
