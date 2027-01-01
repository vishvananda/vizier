//! Authoritative request and public transcript use exactly the same vocabulary.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::WireError;
use crate::state::{BidAction, BidTurn, BiddingInstruction};
use vizier_core::PlayerId;
use vizier_protocol::vizier::mtg::v2::{
    BiddingProgress,
    bidding_progress::{Turn, turn::Action},
};

pub(super) fn encode(value: &BiddingInstruction) -> BiddingProgress {
    BiddingProgress {
        controller: value.controller.0,
        fixed_zero: value.fixed_zero,
        turns: value
            .turns
            .iter()
            .map(|turn| Turn {
                player: turn.player.0,
                action: Some(match turn.action {
                    BidAction::Offer(amount) => Action::Offer(amount),
                    BidAction::Pass => Action::Pass(true),
                    BidAction::Leave => Action::Leave(true),
                }),
            })
            .collect(),
    }
}

pub(super) fn decode(value: BiddingProgress) -> Result<Box<BiddingInstruction>, WireError> {
    let mut turns = Vec::with_capacity(value.turns.len());
    for turn in value.turns {
        let action = match turn.action {
            Some(Action::Offer(amount)) if amount >= 0 => BidAction::Offer(amount),
            Some(Action::Pass(true)) => BidAction::Pass,
            Some(Action::Leave(true)) => BidAction::Leave,
            Some(Action::Offer(_) | Action::Pass(false) | Action::Leave(false)) | None => {
                return Err(super::evaluation::invalid());
            }
        };
        turns.push(BidTurn {
            player: PlayerId(turn.player),
            action,
        });
    }
    Ok(Box::new(BiddingInstruction {
        controller: PlayerId(value.controller),
        fixed_zero: value.fixed_zero,
        turns,
    }))
}
