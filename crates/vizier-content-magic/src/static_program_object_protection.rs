//! Protection from the sources that satisfy an object predicate
//! (rule 702.16a).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    ObjectNumber, ObjectPredicate, Operation, Program, ProgramKind, QueryKind, StackFact, ValueType,
};

use super::{StaticOperation, StaticProgramError};
use crate::Supertype;

/// Whether every atom of `predicate` reads a characteristic that a source
/// has in every zone and that protection cannot itself change. An atom that
/// reads an ability, a controller or a battlefield state could depend on the
/// characteristics that protection is read with, so it has no meaning here.
/// A card name needs an identity that this contribution does not bind.
#[must_use]
pub fn protection_quality_is_supported(predicate: &ObjectPredicate) -> bool {
    match predicate {
        // An empty conjunction is "everything" (rule 702.16j).
        ObjectPredicate::All(members) => members.iter().all(protection_quality_is_supported),
        ObjectPredicate::Any(members) => {
            !members.is_empty() && members.iter().all(protection_quality_is_supported)
        }
        ObjectPredicate::Not(member) => protection_quality_is_supported(member),
        // Only a spell has the fact, which no protection changes.
        ObjectPredicate::OnStack(StackFact::Spell)
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        // The sources of the players that the bearer's controller opposes
        // (rule 702.16k).
        | ObjectPredicate::ControlledByOpponentOf(_)
        // Only a permanent has the designation (rule 701.54a).
        | ObjectPredicate::State(
            vizier_rules::ObjectStateFact::RingBearer | vizier_rules::ObjectStateFact::OnBattlefield,
        )
        | ObjectPredicate::CounterCount { kind: Some(_), .. } => true,
        ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::ManaValue | ObjectNumber::ColorCount => true,
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::PowerPlusToughness
            | ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts
            | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => false,
        },
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_) => false,
    }
}

/// Whether every atom of `predicate` reads a characteristic of the source
/// (rule 702.16a) or compares the source against cards exiled with the
/// protection's bearer (rule 607.2a).
#[must_use]
pub fn protection_quality_is_supported_with_source(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) => members
            .iter()
            .all(protection_quality_is_supported_with_source),
        ObjectPredicate::Any(members) => {
            !members.is_empty()
                && members
                    .iter()
                    .all(protection_quality_is_supported_with_source)
        }
        ObjectPredicate::Not(member) => protection_quality_is_supported_with_source(member),
        // The chosen player is one that the source of the rule knows.
        ObjectPredicate::SharesWithExiled { .. } | ObjectPredicate::ControlledBy(_) => true,
        // A choice of the bearer as it entered (rule 607.2d).
        ObjectPredicate::ChosenBySource { kind, .. } => kind.is_object_quality(),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => protection_quality_is_supported(predicate),
    }
}

pub(crate) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        reads @ ..,
        Operation::EmitProtection { quality, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let (source, you) = match program.parameters.as_slice() {
        [] => (None, None),
        [only] if only.value_type == ValueType::Object => (Some(*only), None),
        [only] if only.value_type == ValueType::Player => (None, Some(*only)),
        _ => return Err(StaticProgramError),
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
        || !protection_quality_is_supported_with_source(quality)
        || (source.is_none() && !protection_quality_is_supported(quality))
    {
        return Err(StaticProgramError);
    }
    let mut words = Vec::with_capacity(reads.len());
    let mut chosen = None;
    for operation in reads {
        if let Operation::Query {
            out,
            kind: QueryKind::ChosenPlayer,
            inputs,
        } = operation
            && source.is_some_and(|source| inputs.as_slice() == [source])
            && chosen.is_none()
        {
            chosen = Some(*out);
        } else if let Operation::ConstSubtype { out, value } = operation
            && out.value_type == ValueType::Subtype
            && !value.is_empty()
        {
            words.push((*out, value.clone()));
        } else {
            return Err(StaticProgramError);
        }
    }
    if words.len() > inputs.len() {
        return Err(StaticProgramError);
    }
    let operands = inputs
        .iter()
        .map(|input| {
            if Some(*input) == source {
                Ok(crate::RuleOperand::Source)
            } else if Some(*input) == chosen {
                Ok(crate::RuleOperand::ChosenPlayer)
            } else if Some(*input) == you {
                Ok(crate::RuleOperand::You)
            } else if let Some((_, value)) = words.iter().find(|(out, _)| out == input) {
                Ok(crate::RuleOperand::Word(value.clone()))
            } else {
                Err(StaticProgramError)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !shares_input_matches_source(quality, &operands) {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::ProtectionFromObjects {
        quality: quality.clone(),
        operands,
    }))
}

fn shares_input_matches_source(
    predicate: &ObjectPredicate,
    operands: &[crate::RuleOperand],
) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => members
            .iter()
            .all(|member| shares_input_matches_source(member, operands)),
        ObjectPredicate::Not(member) => shares_input_matches_source(member, operands),
        ObjectPredicate::SharesWithExiled { input, .. } => matches!(
            operands.get(usize::from(*input)),
            Some(crate::RuleOperand::Source)
        ),
        ObjectPredicate::Subtype(input) => matches!(
            operands.get(usize::from(*input)),
            Some(crate::RuleOperand::Word(_))
        ),
        // Only the chosen player is a controller that the quality may name.
        ObjectPredicate::ControlledBy(input) => matches!(
            operands.get(usize::from(*input)),
            Some(crate::RuleOperand::ChosenPlayer)
        ),
        ObjectPredicate::ControlledByOpponentOf(input) => matches!(
            operands.get(usize::from(*input)),
            Some(crate::RuleOperand::You)
        ),
        ObjectPredicate::ChosenBySource { source, .. } => matches!(
            operands.get(usize::from(*source)),
            Some(crate::RuleOperand::Source)
        ),
        ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => true,
    }
}
