//! Decode the source-excluding creature set and its single simultaneous damage batch.
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ProposalKind, RegionKind,
    SelectorKind, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source-entry other-creature damage");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let crate::NumberExpr::Constant(value) = decode(program)? else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, it deals ");
    output.text(value.to_string());
    output.text(" damage to each other creature.");
    Ok(output.finish())
}

pub(crate) fn decode(
    program: &vizier_rules::Program,
) -> Result<crate::NumberExpr, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("source-excluding simultaneous creature damage");
    let (source, amount, value, operations) =
        match (program.parameters.as_slice(), program.operations.as_slice()) {
            ([source], [Operation::ConstInt { out: amount, value }, remaining @ ..]) => (
                *source,
                *amount,
                crate::NumberExpr::Constant(*value),
                remaining,
            ),
            ([amount, source], operations) if amount.value_type == ValueType::Int => (
                *source,
                *amount,
                crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                operations,
            ),
            _ => return Err(invalid()),
        };
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: mask,
            value: mask_value,
        },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: typed_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: others,
            selector: SelectorKind::ObjectsInSetOtherThanObject,
            inputs: other_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: batch,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: damage,
        },
    ] = batch.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
    ] = damage.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || matches!(value, crate::NumberExpr::Constant(value) if value <= 0)
        || *mask_value != i64::from(crate::PermanentType::Creature.runtime_bit())
        || typed_inputs.as_slice() != [*region, *mask]
        || other_inputs.as_slice() != [*creatures, source]
        || collection != others
        || inputs.as_slice() != [*item, amount]
    {
        return Err(invalid());
    }
    Ok(value)
}
