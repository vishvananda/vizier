//! The retained choice of counters in a checkpoint.

use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::super::{
    WireError, decode_counter_kind_id, decode_object_id, decode_player, encode_counter_kind_id,
    encode_object_id, encode_player, required,
};
use super::super::invalid;
use crate::state::{CounterChoiceInstruction, CounterNumberPick};

pub(super) fn encode(request: &CounterChoiceInstruction) -> private::EvaluationCounterChoice {
    private::EvaluationCounterChoice {
        player: Some(encode_player(request.player)),
        holders: request
            .holders
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        destination: request.destination.map(encode_object_id),
        minimum: request.minimum,
        maximum: request.maximum,
        picks: request.picks.iter().copied().map(encode_pick).collect(),
    }
}

fn encode_pick(pick: CounterNumberPick) -> private::EvaluationCounterPick {
    private::EvaluationCounterPick {
        holder: u32::from(pick.holder),
        kind: Some(encode_counter_kind_id(pick.kind)),
        number: u32::from(pick.number),
        more: pick.more,
    }
}

pub(super) fn decode(
    request: private::EvaluationCounterChoice,
) -> Result<CounterChoiceInstruction, WireError> {
    let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    if request.holders.len() > bound
        || request.picks.len() > bound
        || request.minimum > request.maximum
    {
        return Err(invalid());
    }
    Ok(CounterChoiceInstruction {
        player: decode_player(required(
            request.player,
            "evaluation.counter_choice.player",
        )?),
        holders: request
            .holders
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        destination: request.destination.map(decode_object_id).transpose()?,
        minimum: request.minimum,
        maximum: request.maximum,
        picks: request
            .picks
            .into_iter()
            .map(decode_pick)
            .collect::<Result<_, _>>()?,
    })
}

fn decode_pick(pick: private::EvaluationCounterPick) -> Result<CounterNumberPick, WireError> {
    Ok(CounterNumberPick {
        holder: u16::try_from(pick.holder).map_err(|_| invalid())?,
        kind: decode_counter_kind_id(pick.kind, "evaluation.counter_choice.kind")?,
        number: u8::try_from(pick.number).map_err(|_| invalid())?,
        more: pick.more,
    })
}
