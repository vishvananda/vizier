//! The named card that an ability creates, not a token, in a zone.

use vizier_rules::{ActionKind, ConjureZone, Operation, Register};

use crate::{
    AbilityDefinition, AbilityTrait, CardDefId, DefinitionCatalog, FaceDefinition, Layout,
    StaticOperation,
};

/// Resolve the ordinary printed, single-face definition that a named conjure
/// supports.
#[must_use]
pub fn default_face(catalog: &DefinitionCatalog, definition: CardDefId) -> Option<&FaceDefinition> {
    let card = catalog.card(definition)?;
    let face = catalog.face(card.default_face)?;
    (card.local_id.is_none()
        && card.layout == Layout::Normal
        && card.faces.as_slice() == [face.id]
        && face.card == definition)
        .then_some(face)
}

/// Whether any operation of the program, nested or not, is this action.
#[must_use]
pub fn applies(operations: &[Operation], action: ActionKind) -> bool {
    crate::any_operation(
        operations,
        &|operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == action),
    )
}

/// An ability links a definition exactly when a program of it conjures: its
/// resolution, one of its modes or a branch of its payment.
pub(crate) fn valid_binding(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let modes = ability
        .mode_choice
        .iter()
        .flat_map(|choice| choice.modes.iter().map(|mode| mode.program));
    let payment = ability.resolution_payment.iter().flat_map(|payment| {
        [payment.preparation_program, payment.alternate_program]
            .into_iter()
            .flatten()
    });
    let programs = ability
        .programs
        .resolution
        .into_iter()
        .chain(modes)
        .chain(payment)
        .filter_map(|id| catalog.program(id));
    let mut conjures = false;
    let mut enters = false;
    let mut linked = true;
    for program in programs {
        conjures |= applies(&program.operations, ActionKind::ConjureCards);
        enters |= conjures_onto_battlefield(&program.operations);
        linked &= linked_within(&program.operations, ability.named_conjure_definitions.len());
    }
    let definitions = &ability.named_conjure_definitions;
    linked
        && conjures != definitions.is_empty()
        && definitions.iter().all(|id| {
            default_face(catalog, *id)
                .is_some_and(|face| !enters || enters_without_choice(catalog, face))
        })
}

/// Whether every conjure of the program names one of the `length` definitions
/// that the ability links.
fn linked_within(operations: &[Operation], length: usize) -> bool {
    let read = std::cell::RefCell::new(Vec::<Register>::new());
    crate::any_operation(operations, &|operation| {
        if let Operation::ApplyAction {
            kind: ActionKind::ConjureCards,
            inputs,
            ..
        } = operation
        {
            read.borrow_mut().extend(inputs.last());
        }
        false
    });
    let read = read.into_inner();
    !crate::any_operation(operations, &|operation| {
        matches!(
            operation,
            Operation::ConstInt { out, value }
                if read.contains(out)
                    && ConjureZone::from_operand(*value)
                        .is_none_or(|(_, which)| usize::from(which) >= length)
        )
    })
}

/// Whether a conjure of the program puts its cards onto the battlefield.
fn conjures_onto_battlefield(operations: &[Operation]) -> bool {
    let zones = std::cell::RefCell::new(Vec::<Register>::new());
    crate::any_operation(operations, &|operation| {
        if let Operation::ConstInt { out, value } = operation
            && ConjureZone::from_operand(*value).is_some_and(|(zone, _)| zone.entry().is_some())
        {
            zones.borrow_mut().push(*out);
        }
        false
    });
    let zones = zones.into_inner();
    crate::any_operation(operations, &|operation| {
        matches!(
            operation,
            Operation::ApplyAction { kind: ActionKind::ConjureCards, inputs, .. }
                if inputs.last().is_some_and(|zone| zones.contains(zone))
        )
    })
}

/// A conjured card enters with the counters and the tapped state that its
/// abilities give. A card that must choose something as it enters, or that
/// needs a host, has no way to do that here.
fn enters_without_choice(catalog: &DefinitionCatalog, face: &FaceDefinition) -> bool {
    face.abilities.iter().all(|id| {
        let Some(ability) = catalog.ability(*id) else {
            return false;
        };
        if ability.traits.contains(&AbilityTrait::AuraSpell) {
            return false;
        }
        let Some(program) = ability
            .programs
            .replacement
            .and_then(|id| catalog.program(id))
        else {
            return true;
        };
        !matches!(
            crate::decode_static_operation(program),
            Ok(StaticOperation::EntersAsCopy { .. }
                | StaticOperation::EntersChooseValues { .. }
                | StaticOperation::EntersByProgram(_)
                | StaticOperation::EntersChooseCharacteristics
                | StaticOperation::EntersChooseStoredInteger { .. }
                | StaticOperation::EntersChooseCounters(_)
                | StaticOperation::EntersPayLifeAndStore { .. }
                | StaticOperation::EntersPrepared
                | StaticOperation::EntersExilesCreatureCardsWithVariableCounters { .. }
                | StaticOperation::Devour { .. }
                | StaticOperation::Amplify { .. }
                | StaticOperation::Tribute { .. }
                | StaticOperation::Riot
                | StaticOperation::InitializeDayAsEnters)
        ) && !crate::is_entry_event_program(program)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::ValueType;

    #[test]
    fn a_conjure_names_a_linked_definition() {
        let zone = Register::new(0, ValueType::Int);
        let operations = |which| {
            vec![
                Operation::ConstInt {
                    out: zone,
                    value: ConjureZone::Hand.operand(which),
                },
                Operation::ApplyAction {
                    kind: ActionKind::ConjureCards,
                    inputs: vec![zone],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]
        };
        assert!(linked_within(&operations(0), 1));
        assert!(linked_within(&operations(1), 2));
        assert!(!linked_within(&operations(2), 2));
        assert!(!linked_within(&operations(0), 0));
    }
}
