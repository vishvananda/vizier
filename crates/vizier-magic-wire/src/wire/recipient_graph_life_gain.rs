//! Encode a public life-gain replacement continuation.

use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingLifeGainReplacement};

use super::{Wired, invalid, nonzero, proto};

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
        || value.options.len() < 2
        || value.options.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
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
