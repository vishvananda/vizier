//! Canonical decoding of controller-mill programs.
use super::token::RulesTextErrorKind;
use vizier_rules::{
    IterationAuthority, Operation, Program, ProgramKind, ProposalKind, RegionKind, SelectorKind,
    ValueType,
};

/// Decode the canonical entry-mill program, including its optional land recovery.
///
/// # Errors
/// Returns an invalid-shape error for any mismatched operand, count or operation.
pub fn decode_entry_mill(program: &Program) -> Result<(u16, bool), RulesTextErrorKind> {
    if program.operations.len() == 6 {
        return controller_mill_count(program).map(|count| (count, false));
    }
    let [player] = program.parameters.as_slice() else {
        return Err(invalid("entry mill player"));
    };
    let [
        Operation::ResolveRegion {
            out: source,
            kind: RegionKind::Graveyard,
            owner: Some(source_owner),
        },
        Operation::ResolveRegion {
            out: destination,
            kind: RegionKind::Library,
            owner: Some(destination_owner),
        },
        Operation::ConstInt {
            out: types,
            value: 8,
        },
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::RegionCardSelection,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program
        .operations
        .get(5..)
        .ok_or(invalid("entry mill recovery tail"))?
    else {
        return Err(invalid("entry mill recovery"));
    };
    if source_owner != player
        || destination_owner != player
        || inputs.as_slice() != [*player, *source, *destination, *types]
    {
        return Err(invalid("entry mill recovery operands"));
    }
    if *player != vizier_rules::Register::new(0, ValueType::Player)
        || *source != vizier_rules::Register::new(7, ValueType::Region)
        || *destination != vizier_rules::Register::new(8, ValueType::Region)
        || *types != vizier_rules::Register::new(9, ValueType::Int)
    {
        return Err(invalid("entry mill live suffix registers"));
    }
    let [
        Operation::ResolveRegion { out: library, .. },
        Operation::ResolveRegion { out: graveyard, .. },
        Operation::ConstInt { out: count, .. },
        Operation::Select { out: cards, .. },
        Operation::Simultaneous { operations, .. },
    ] = &program.operations[..5]
    else {
        return Err(invalid("entry mill prefix registers"));
    };
    let [
        Operation::ForEach {
            item,
            operations: nested,
            ..
        },
    ] = operations.as_slice()
    else {
        return Err(invalid("entry mill iteration"));
    };
    let [
        Operation::AsTarget { out: target, .. },
        Operation::ProposeEvent { .. },
    ] = nested.as_slice()
    else {
        return Err(invalid("entry mill movement"));
    };
    for (register, index, kind) in [
        (*library, 1, ValueType::Region),
        (*graveyard, 2, ValueType::Region),
        (*count, 3, ValueType::Int),
        (*cards, 4, ValueType::ObjectSet),
        (*item, 5, ValueType::Object),
        (*target, 6, ValueType::Target),
    ] {
        if register != vizier_rules::Register::new(index, kind) {
            return Err(invalid("entry mill dead temporary"));
        }
    }
    let mut prefix = program.clone();
    prefix.operations.truncate(5);
    prefix.operations.push(Operation::Return);
    controller_mill_count(&prefix).map(|count| (count, true))
}

/// The exact optional mill cost that prevents the source's sacrifice.
#[must_use]
pub fn source_sacrifice_mill_cost(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> Option<u16> {
    use crate::{ResolutionSacrificeChooser, ResolutionSacrificeOutcome, TriggerPlayer};
    let sacrifice = ability.resolution_sacrifice.as_ref()?;
    if !sacrifice.source_only
        || sacrifice.minimum != 0
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.effect_on != ResolutionSacrificeOutcome::DeclinedOrUnavailable
    {
        return None;
    }
    controller_mill_count(catalog.program(ability.programs.resolution?)?)
        .ok()
        .filter(|count| *count != 0)
}

pub(super) fn controller_mill_count(program: &Program) -> Result<u16, RulesTextErrorKind> {
    let [player] = program.parameters.as_slice() else {
        return Err(invalid("controller mill parameter"));
    };
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(graveyard_owner),
        },
        Operation::ConstInt { out: count, value },
        Operation::Select {
            out: cards,
            selector: SelectorKind::TopObjectsInRegion,
            inputs: selected,
            maximum,
        },
        Operation::Simultaneous {
            maximum: simultaneous_maximum,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("controller mill program"));
    };
    let count_value = u16::try_from(*value).map_err(|_| invalid("positive mill count"))?;
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || *library_owner != *player
        || *graveyard_owner != *player
        || selected.as_slice() != [*library, *count, *player]
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || *simultaneous_maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || count_value == 0
        || !matches!(
            operations.as_slice(),
            [Operation::ForEach {
                collection,
                item,
                maximum: foreach_maximum,
                authority: IterationAuthority::FiniteCollection,
                operations: nested,
            }] if *collection == *cards
                && *foreach_maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
                && matches!(
                    nested.as_slice(),
                    [
                        Operation::AsTarget { out: card_target, input },
                        Operation::ProposeEvent { kind: ProposalKind::ZoneMove, inputs },
                    ] if *input == *item
                        && inputs.as_slice() == [*card_target, *graveyard, *player]
                )
        )
    {
        return Err(invalid("controller mill operands"));
    }
    Ok(count_value)
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
