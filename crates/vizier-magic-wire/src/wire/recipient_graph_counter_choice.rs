//! The progress of a choice of counters in the recipient graph.

use vizier_magic::state::CounterNumberPick;
use vizier_magic::{AnalysisHandle, SemanticCounterChoiceProgress, SemanticPendingValueChoice};

use super::super::{WireError, WireErrorKind, Wired, proto};
use crate::wire::{decode_counter_kind_id, encode_counter_kind_id};

pub(super) fn encode(progress: &SemanticCounterChoiceProgress) -> proto::CounterChoiceProgress {
    proto::CounterChoiceProgress {
        holder: progress.holder.0,
        current_kind: Some(encode_counter_kind_id(progress.current_kind)),
        picks: progress
            .picks
            .iter()
            .map(|pick| proto::CounterChoicePick {
                holder: u32::from(pick.holder),
                kind: Some(encode_counter_kind_id(pick.kind)),
                number: u32::from(pick.number),
                more: pick.more,
            })
            .collect(),
    }
}

pub(super) fn decode(value: proto::CounterChoiceProgress) -> Wired<SemanticCounterChoiceProgress> {
    if value.picks.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid());
    }
    Ok(SemanticCounterChoiceProgress {
        holder: AnalysisHandle(value.holder),
        current_kind: decode_counter_kind_id(value.current_kind, "graph.counter_choice.kind")?,
        picks: value
            .picks
            .into_iter()
            .map(|pick| {
                Ok(CounterNumberPick {
                    holder: u16::try_from(pick.holder).map_err(|_| invalid())?,
                    kind: decode_counter_kind_id(pick.kind, "graph.counter_choice.picks.kind")?,
                    number: u8::try_from(pick.number).map_err(|_| invalid())?,
                    more: pick.more,
                })
            })
            .collect::<Wired<_>>()?,
    })
}

/// A choice of counters stands alone beside the scalar answers.
pub(super) fn validate(value: &SemanticPendingValueChoice) -> Wired<()> {
    if value.counter_choice.is_some()
        && (!value.prior.is_empty()
            || value.committed_prefix
            || !value.historical_queries.is_empty()
            || value.player_iteration.is_some()
            || value.time_travel.is_some()
            || value.counter_adjustments.is_some()
            || value.called_coin_wins.is_some())
    {
        return Err(invalid());
    }
    Ok(())
}

fn invalid() -> WireError {
    WireError::new(WireErrorKind::InvalidDomain, "graph.counter_choice")
}
