//! Encode a public life-gain or counted replacement continuation.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingLifeGainReplacement};

use super::{Wired, invalid, nonzero, proto};
use crate::wire::domain_codec::{decode_replacement_choice_kind, encode_replacement_choice_kind};

const FIELD: &str = "graph.pending_life_gain_replacement";

pub(super) fn encode(
    value: &SemanticPendingLifeGainReplacement,
) -> Wired<proto::PendingLifeGainReplacement> {
    validate(value)?;
    Ok(proto::PendingLifeGainReplacement {
        stack_object: value.stack_object.0,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        gain: value.gain,
        counted: value.counted,
        occurrence: value.occurrence,
        options: value.options.iter().map(|handle| handle.0).collect(),
        prior: value.prior.iter().map(|handle| handle.0).collect(),
        token_copies: value.token_copies.iter().map(|handle| handle.0).collect(),
        token_kinds: value
            .token_kinds
            .iter()
            .copied()
            .map(encode_replacement_choice_kind)
            .collect(),
        declines: value.declines.clone(),
        token_input: value.token_input.map(|handle| handle.0),
        populate_remaining: value.populate_remaining,
        token_remaining_work: value.token_remaining_work,
        token_groups: value
            .token_groups
            .iter()
            .map(|(group, target)| proto::TokenCreationGroup {
                group: *group,
                target: target.map(|handle| handle.0),
            })
            .collect(),
        paid: value.paid.iter().map(|handle| handle.0).collect(),
    })
}

pub(super) fn decode(
    value: proto::PendingLifeGainReplacement,
) -> Wired<SemanticPendingLifeGainReplacement> {
    let result = SemanticPendingLifeGainReplacement {
        stack_object: AnalysisHandle(value.stack_object),
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        gain: value.gain,
        counted: value.counted,
        occurrence: value.occurrence,
        options: value.options.into_iter().map(AnalysisHandle).collect(),
        prior: value.prior.into_iter().map(AnalysisHandle).collect(),
        token_copies: value.token_copies.into_iter().map(AnalysisHandle).collect(),
        token_kinds: value
            .token_kinds
            .into_iter()
            .map(|tag| decode_replacement_choice_kind(tag, FIELD))
            .collect::<Wired<_>>()?,
        declines: value.declines,
        token_input: value.token_input.map(AnalysisHandle),
        populate_remaining: value.populate_remaining,
        token_remaining_work: value.token_remaining_work,
        token_groups: value
            .token_groups
            .into_iter()
            .map(|group| (group.group, group.target.map(AnalysisHandle)))
            .collect(),
        paid: value.paid.into_iter().map(AnalysisHandle).collect(),
    };
    validate(&result)?;
    Ok(result)
}

fn validate(value: &SemanticPendingLifeGainReplacement) -> Wired<()> {
    nonzero(value.stack_object.0, FIELD)?;
    nonzero(u64::from(value.command_player.0), FIELD)?;
    nonzero(u64::from(value.decision_player.0), FIELD)?;
    // A question of the order of count rules states no gain.
    if (value.gain <= 0) != value.counted
        || value.gain < 0
        || value.options.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || !value.valid_token_order()
        || value.prior.len() > 64
        || value.paid.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || value.paid.iter().collect::<BTreeSet<_>>().len() != value.paid.len()
        || value
            .options
            .iter()
            .chain(&value.prior)
            .chain(&value.paid)
            .any(|handle| handle.0 == 0)
        || value.options.iter().collect::<BTreeSet<_>>().len() != value.options.len()
    {
        return Err(invalid(FIELD));
    }
    Ok(())
}
