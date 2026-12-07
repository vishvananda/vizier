//! Shared wire mapping for public bounded-draw progress.
use super::WireError;
use crate::state::{BoundedDrawParticipant, BoundedDrawPayoff, BoundedDrawProgress};
use vizier_core::PlayerId;
use vizier_protocol::vizier::mtg::v2 as mtg;
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

pub(super) fn invalid() -> WireError {
    super::evaluation::invalid()
}

pub(super) fn count(value: u32) -> Result<u16, WireError> {
    u16::try_from(value).map_err(|_| invalid())
}

pub(super) fn encode(value: &BoundedDrawProgress) -> mtg::BoundedDrawProgress {
    mtg::BoundedDrawProgress {
        participants: value
            .participants
            .iter()
            .map(|row| mtg::bounded_draw_progress::Participant {
                player: row.player.0,
                chosen: row.chosen.map(u32::from),
                processed: u32::from(row.processed),
                drawn: row.drawn,
                draws_before: row.draws_before,
                payoff: row
                    .payoff
                    .map(|payoff| mtg::bounded_draw_progress::LifeDrawPayoff {
                        count: u32::from(payoff.count),
                        processed: u32::from(payoff.processed),
                        drawn: payoff.drawn,
                    }),
            })
            .collect(),
        next_choice: u32::from(value.next_choice),
        next_draw: u32::from(value.next_draw),
        payoff_index: value.payoff_index.map(u32::from),
    }
}

pub(super) fn decode(value: mtg::BoundedDrawProgress) -> Result<BoundedDrawProgress, WireError> {
    if value.participants.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid());
    }
    Ok(BoundedDrawProgress {
        participants: value
            .participants
            .into_iter()
            .map(|row| {
                Ok(BoundedDrawParticipant {
                    player: PlayerId(row.player),
                    chosen: row.chosen.map(count).transpose()?,
                    processed: count(row.processed)?,
                    drawn: row.drawn,
                    draws_before: row.draws_before,
                    payoff: row
                        .payoff
                        .map(|payoff| {
                            Ok::<_, WireError>(BoundedDrawPayoff {
                                count: count(payoff.count)?,
                                processed: count(payoff.processed)?,
                                drawn: payoff.drawn,
                            })
                        })
                        .transpose()?,
                })
            })
            .collect::<Result<_, WireError>>()?,
        next_choice: count(value.next_choice)?,
        next_draw: count(value.next_draw)?,
        payoff_index: value.payoff_index.map(count).transpose()?,
    })
}
