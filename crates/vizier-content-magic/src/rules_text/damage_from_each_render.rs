//! Render verified target and battlefield selections for source-attributed damage.

use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, SelectorKind,
    ValueType,
};

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    const INVALID: RulesTextErrorKind =
        RulesTextErrorKind::InvalidProgramShape("each legal source damages the legal recipient");
    let [source_group, recipient_group] = ability.targets.as_slice() else {
        return Err(INVALID);
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(INVALID)?;
    if source_group.maximum != 2
        || !source_group.distinct
        || recipient_group.minimum != 1
        || recipient_group.maximum != 1
        || !matches!(&source_group.predicate, TargetPredicate::SourceControllerPermanentTypes(types) if types.as_slice() == [creature])
    {
        return Err(INVALID);
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [caller] = program.parameters.as_slice() else {
        return Err(INVALID);
    };
    let [
        Operation::ConstInt {
            out: first,
            value: 1,
        },
        Operation::Select {
            out: sources,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: source_inputs,
            maximum: 2,
        },
        Operation::ConstInt {
            out: second,
            value: 2,
        },
        Operation::Select {
            out: recipients,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: recipient_inputs,
            maximum: 1,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(INVALID);
    };
    if caller.value_type != ValueType::Ability
        || source_inputs.as_slice() != [*caller, *first]
        || recipient_inputs.as_slice() != [*caller, *second]
        || collection != recipients
        || !matches!(operations.as_slice(), [
            Operation::ApplyAction { kind: ActionKind::ApplySourcePowerDamageToTarget, inputs, continuation_slot: None, item_bound: 2 },
        ] if inputs.as_slice() == [*sources, *item])
    {
        return Err(INVALID);
    }
    let prefix = match source_group.minimum {
        0 => "Up to two",
        1 => "One or two",
        _ => return Err(INVALID),
    };
    let mut output = TokenBuilder::default();
    output.text(prefix);
    output.text(" target creatures you control each deal damage equal to their power to ");
    output.text(match &recipient_group.predicate {
        TargetPredicate::OpponentPermanentTypes(types) if types.as_slice() == [creature] => {
            "target creature an opponent controls."
        }
        TargetPredicate::PermanentTypesOtherThanTarget {
            target_group: 1,
            card_types,
        } if card_types.as_slice() == [creature] => "another target creature.",
        _ => return Err(INVALID),
    });
    Ok(output.finish())
}

pub(super) fn render_self_damage(
    catalog: &DefinitionCatalog,
    _source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    const INVALID: RulesTextErrorKind =
        RulesTextErrorKind::InvalidProgramShape("each selected creature damages itself");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt { out: types, value },
        Operation::Select {
            out: sources,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: select_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ApplyAction {
            kind: ActionKind::ApplyObjectPowerDamageToSelf,
            inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(INVALID);
    };
    if !ability.targets.is_empty()
        || !program.parameters.is_empty()
        || *value != i64::from(crate::PermanentType::Creature.runtime_bit())
        || select_inputs.as_slice() != [*battlefield, *types]
        || inputs.as_slice() != [*sources]
    {
        return Err(INVALID);
    }
    let mut output = TokenBuilder::default();
    output.text("Each creature deals damage to itself equal to its power.");
    Ok(output.finish())
}
