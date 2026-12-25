//! Protection from the sources that satisfy an object predicate
//! (rule 702.16a).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ObjectNumber, ObjectPredicate, Operation, Program, ProgramKind, ValueType};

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
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Token => true,
        ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag).is_some(),
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::ManaValue | ObjectNumber::ColorCount => true,
            ObjectNumber::Power | ObjectNumber::Toughness | ObjectNumber::PowerPlusToughness => {
                false
            }
        },
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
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
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_) => false,
    }
}

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        words @ ..,
        Operation::EmitProtection { quality, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || words.len() != inputs.len()
        || !protection_quality_is_supported(quality)
    {
        return Err(StaticProgramError);
    }
    let subtypes = words
        .iter()
        .zip(inputs)
        .map(|(word, input)| {
            if let Operation::ConstSubtype { out, value } = word
                && out == input
                && out.value_type == ValueType::Subtype
                && !value.is_empty()
            {
                Ok(value.clone())
            } else {
                Err(StaticProgramError)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(StaticOperation::ProtectionFromObjects {
        quality: quality.clone(),
        subtypes,
    }))
}
