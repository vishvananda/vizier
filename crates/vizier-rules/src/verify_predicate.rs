use std::collections::BTreeMap;

use super::{VerificationError, VerificationErrorKind, require_type};
use crate::{
    MAXIMUM_PREDICATE_DEPTH, MAXIMUM_PREDICATE_NODES, ObjectPredicate, Register, ValueType,
};

/// Admit a predicate and its inputs. The predicate is bounded in size and
/// depth, every literal is non-empty, a connective has members, and every
/// input is read by an atom of the type that atom requires.
pub(super) fn verify(
    predicate: &ObjectPredicate,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    verify_with(predicate, inputs.len(), |index, expected| {
        require_type(inputs[index], expected, registers)
    })
}

/// Admit a predicate whose inputs have the given value types, as a catalog
/// target predicate supplies them. The rules are those of a program's
/// predicate.
/// # Errors
/// Refuses an oversized or malformed predicate, an input read with another
/// type, a read past the inputs and an unread input.
pub fn verify_predicate_inputs(
    predicate: &ObjectPredicate,
    inputs: &[ValueType],
) -> Result<(), VerificationError> {
    verify_with(predicate, inputs.len(), |index, expected| {
        if inputs[index] == expected {
            Ok(())
        } else {
            Err(VerificationError::new(
                VerificationErrorKind::RegisterTypeMismatch,
                format!(
                    "predicate input {index} is {:?}, expected {expected:?}",
                    inputs[index]
                ),
            ))
        }
    })
}

fn verify_with(
    predicate: &ObjectPredicate,
    inputs: usize,
    mut require: impl FnMut(usize, ValueType) -> Result<(), VerificationError>,
) -> Result<(), VerificationError> {
    let invalid = |detail: String| {
        Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            detail,
        ))
    };
    if predicate.nodes() > MAXIMUM_PREDICATE_NODES {
        return invalid(format!(
            "predicate has more than {MAXIMUM_PREDICATE_NODES} nodes"
        ));
    }
    if predicate.depth() > MAXIMUM_PREDICATE_DEPTH {
        return invalid(format!(
            "predicate nests deeper than {MAXIMUM_PREDICATE_DEPTH}"
        ));
    }
    let mut read = vec![false; inputs];
    let mut result = Ok(());
    predicate.visit(&mut |node| {
        if result.is_err() {
            return;
        }
        result = node_is_valid(node, &mut require, &mut read);
    });
    result?;
    if let Some(unread) = read.iter().position(|read| !read) {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            format!("predicate input {unread} is not read"),
        ));
    }
    Ok(())
}

fn node_is_valid(
    node: &ObjectPredicate,
    require: &mut impl FnMut(usize, ValueType) -> Result<(), VerificationError>,
    read: &mut [bool],
) -> Result<(), VerificationError> {
    let invalid = |detail: &str| {
        Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            detail.to_owned(),
        ))
    };
    match node {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) if members.is_empty() => {
            return invalid("predicate connective has no members");
        }
        ObjectPredicate::CardTypes(0)
        | ObjectPredicate::Colors(0)
        | ObjectPredicate::Shares {
            quality: crate::SharedQuality::CardTypeAmong(0),
            ..
        } => {
            return invalid("predicate mask is empty");
        }
        ObjectPredicate::CompareInput { number, .. }
        | ObjectPredicate::ParityInput { number, .. }
        | ObjectPredicate::ExtremeAmongPresent { number, .. }
            if number.requires_literal_comparison() =>
        {
            return invalid("this live number requires a literal comparison");
        }
        ObjectPredicate::Compare {
            number: crate::ObjectNumber::CastPositionThisTurn,
            comparison,
            value,
        } if *comparison != crate::IntegerComparison::Equal || *value < 1 => {
            return invalid("cast position requires equality with a positive ordinal");
        }
        ObjectPredicate::ChosenBySource { kind, .. } if !kind.is_object_quality() => {
            return invalid("predicate reads a chosen value that no object has");
        }
        ObjectPredicate::All(_)
        | ObjectPredicate::Any(_)
        | ObjectPredicate::Not(_)
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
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
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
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
        | ObjectPredicate::Blocking => {}
    }
    for (index, expected) in node.inputs() {
        let Some(slot) = read.get_mut(usize::from(index)) else {
            return Err(VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                format!("predicate reads input {index} of {}", read.len()),
            ));
        };
        require(usize::from(index), expected)?;
        *slot = true;
    }
    Ok(())
}
