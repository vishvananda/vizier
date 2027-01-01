//! Public ordered object selections and their opening-hand presentation metadata.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;

use super::helpers::{
    bounded, bounded_card_list, enum_value, invalid, player, unique_handles, view_handle,
};
use crate::frame::{FrameError, FrameErrorKind};
use crate::vizier::mtg::v2 as mtg;

pub(super) fn validate_object_group_request(
    value: &mtg::ObjectGroupSelectionRequest,
) -> Result<(), FrameError> {
    const PUT_PERMANENT_FROM_HAND_KIND: i32 = 7;
    if value.mulligan_again_available.is_some()
        && value.kind != mtg::ObjectGroupChoiceKind::OpeningHandBottom as i32
    {
        return invalid(
            FrameErrorKind::InvalidShape,
            "object_group.mulligan_again_available",
        );
    }
    if value.kind != PUT_PERMANENT_FROM_HAND_KIND {
        match enum_value::<mtg::ObjectGroupChoiceKind>(value.kind, "object_group.kind")? {
            mtg::ObjectGroupChoiceKind::CleanupDiscard
            | mtg::ObjectGroupChoiceKind::SacrificePermanents
            | mtg::ObjectGroupChoiceKind::LibrarySelection
            | mtg::ObjectGroupChoiceKind::CostPayment
            | mtg::ObjectGroupChoiceKind::OpeningHandBottom
            | mtg::ObjectGroupChoiceKind::CoordinatedLandSelection
            | mtg::ObjectGroupChoiceKind::RevealHandCards
            | mtg::ObjectGroupChoiceKind::CommanderReturn
            | mtg::ObjectGroupChoiceKind::FaceUpHost
            | mtg::ObjectGroupChoiceKind::PhaseOutSubset
            | mtg::ObjectGroupChoiceKind::MiracleReveal => {}
            mtg::ObjectGroupChoiceKind::PlayerOrPlaneswalker => {
                if value.minimum != 0
                    || value.maximum != 1
                    || value.ordered
                    || !value.prior_selections.is_empty()
                {
                    return invalid(FrameErrorKind::InvalidShape, "object_group.recipient");
                }
            }
            mtg::ObjectGroupChoiceKind::Unspecified => {
                return invalid(FrameErrorKind::InvalidShape, "object_group.kind");
            }
        }
    }
    if value.kind == mtg::ObjectGroupChoiceKind::LibrarySelection as i32 {
        bounded_card_list(value.candidates.len(), "object_group.candidates")?;
    } else {
        bounded(value.candidates.len(), "object_group.candidates")?;
    }
    if value.minimum > value.maximum || value.maximum as usize > value.candidates.len() {
        return invalid(FrameErrorKind::InvalidRange, "object_group.range");
    }
    unique_handles(&value.candidates, "object_group.candidates")?;
    bounded(
        value.prior_selections.len(),
        "object_group.prior_selections",
    )?;
    let mut players = BTreeSet::new();
    let mut objects = BTreeSet::new();
    for selection in &value.prior_selections {
        let player = player(
            selection.player.as_ref(),
            "object_group.prior_selection.player",
        )?;
        if !players.insert(player) {
            return invalid(
                FrameErrorKind::DuplicateKey,
                "object_group.prior_selection.player",
            );
        }
        bounded(
            selection.objects.len(),
            "object_group.prior_selection.objects",
        )?;
        if selection.objects.is_empty() {
            return invalid(
                FrameErrorKind::EmptyCollection,
                "object_group.prior_selection.objects",
            );
        }
        for object in &selection.objects {
            let handle = view_handle(Some(object), "object_group.prior_selection.object")?;
            if !objects.insert(handle) {
                return invalid(
                    FrameErrorKind::DuplicateKey,
                    "object_group.prior_selection.object",
                );
            }
        }
    }
    Ok(())
}
