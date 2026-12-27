//! Recipient codec for effect-bound destruction replacement choices.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticDestructionProtectionAnswer as Answer,
    SemanticDestructionProtectionOption as Protection, SemanticEffectHandle,
    SemanticPendingDestructionProtection as Pending,
};

use super::{Wired, invalid, proto};

const FIELD: &str = "graph.pending_destruction_protection";

pub(super) fn encode(value: &Pending) -> Wired<proto::PendingDestructionProtection> {
    validate(value)?;
    Ok(proto::PendingDestructionProtection {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        target: value.target.0,
        stack_object: value.stack_object.map(|object| object.0),
        options: value.options.iter().copied().map(encode_option).collect(),
        prior_objects: value.prior_objects.iter().map(|object| object.0).collect(),
        prior: encode_answers(&value.prior)?,
        coin_flip_count: value.coin_flip_count.map(u32::from),
    })
}

pub(super) fn decode(value: proto::PendingDestructionProtection) -> Wired<Pending> {
    check_bound(value.options.len())?;
    check_bound(value.prior_objects.len())?;
    let result = Pending {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        target: AnalysisHandle(value.target),
        stack_object: value.stack_object.map(AnalysisHandle),
        options: value
            .options
            .into_iter()
            .map(decode_option)
            .collect::<Wired<_>>()?,
        prior_objects: value
            .prior_objects
            .into_iter()
            .map(AnalysisHandle)
            .collect(),
        prior: decode_answers(value.prior)?,
        coin_flip_count: value
            .coin_flip_count
            .map(|count| u16::try_from(count).map_err(|_| invalid(FIELD)))
            .transpose()?,
    };
    validate(&result)?;
    Ok(result)
}

pub(super) fn encode_answers(answers: &[Answer]) -> Wired<Vec<proto::DestructionProtectionAnswer>> {
    check_bound(answers.len())?;
    answers
        .iter()
        .map(|answer| {
            if answer.target.0 == 0 || option_identity(answer.selected) == 0 {
                return Err(invalid(FIELD));
            }
            Ok(proto::DestructionProtectionAnswer {
                target: answer.target.0,
                selected: Some(encode_option(answer.selected)),
            })
        })
        .collect()
}

pub(super) fn decode_answers(
    answers: Vec<proto::DestructionProtectionAnswer>,
) -> Wired<Vec<Answer>> {
    check_bound(answers.len())?;
    answers
        .into_iter()
        .map(|answer| {
            if answer.target == 0 {
                return Err(invalid(FIELD));
            }
            Ok(Answer {
                target: AnalysisHandle(answer.target),
                selected: decode_option(answer.selected.ok_or_else(|| invalid(FIELD))?)?,
            })
        })
        .collect()
}

fn encode_option(value: Protection) -> proto::DestructionProtectionOption {
    use proto::destruction_protection_option::Kind;
    proto::DestructionProtectionOption {
        kind: Some(match value {
            Protection::Regeneration(effect) => Kind::RegenerationEffect(effect.0),
            Protection::UmbraArmor(aura) => Kind::UmbraAura(aura.0),
            Protection::AuraIndestructible(aura) => Kind::IndestructibilityAura(aura.0),
            Protection::DamageRemoval(effect) => Kind::DamageRemovalEffect(effect.0),
            Protection::ShieldCounter(permanent) => Kind::ShieldCounterPermanent(permanent.0),
            Protection::StaticRegeneration(permanent) => {
                Kind::StaticRegenerationPermanent(permanent.0)
            }
            Protection::CounterRemoval(permanent) => Kind::CounterRemovalPermanent(permanent.0),
        }),
    }
}

fn decode_option(value: proto::DestructionProtectionOption) -> Wired<Protection> {
    use proto::destruction_protection_option::Kind;
    let result = match value.kind.ok_or_else(|| invalid(FIELD))? {
        Kind::RegenerationEffect(effect) => Protection::Regeneration(SemanticEffectHandle(effect)),
        Kind::UmbraAura(aura) => Protection::UmbraArmor(AnalysisHandle(aura)),
        Kind::IndestructibilityAura(aura) => Protection::AuraIndestructible(AnalysisHandle(aura)),
        Kind::DamageRemovalEffect(effect) => {
            Protection::DamageRemoval(SemanticEffectHandle(effect))
        }
        Kind::ShieldCounterPermanent(permanent) => {
            Protection::ShieldCounter(AnalysisHandle(permanent))
        }
        Kind::StaticRegenerationPermanent(permanent) => {
            Protection::StaticRegeneration(AnalysisHandle(permanent))
        }
        Kind::CounterRemovalPermanent(permanent) => {
            Protection::CounterRemoval(AnalysisHandle(permanent))
        }
    };
    if option_identity(result) == 0 {
        return Err(invalid(FIELD));
    }
    Ok(result)
}

fn option_identity(value: Protection) -> u64 {
    match value {
        Protection::Regeneration(effect) | Protection::DamageRemoval(effect) => effect.0,
        Protection::UmbraArmor(permanent)
        | Protection::AuraIndestructible(permanent)
        | Protection::ShieldCounter(permanent)
        | Protection::StaticRegeneration(permanent)
        | Protection::CounterRemoval(permanent) => permanent.0,
    }
}

fn check_bound(length: usize) -> Wired<()> {
    if length > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(invalid(FIELD));
    }
    Ok(())
}

fn validate(value: &Pending) -> Wired<()> {
    check_bound(value.options.len())?;
    check_bound(value.prior_objects.len())?;
    if value.command_player.0 == 0
        || value.decision_player.0 == 0
        || value.target.0 == 0
        || value.coin_flip_count.is_some_and(|count| {
            count == 0
                || count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
                || value.stack_object.is_none()
        })
        || value.options.len() < 2
        || value
            .stack_object
            .is_some_and(|object| object.0 == 0 || !value.prior_objects.is_empty())
        || value.prior_objects.iter().any(|object| object.0 == 0)
        || value
            .options
            .iter()
            .copied()
            .any(|option| option_identity(option) == 0)
        || value.options.iter().copied().collect::<BTreeSet<_>>().len() != value.options.len()
    {
        return Err(invalid(FIELD));
    }
    Ok(())
}
