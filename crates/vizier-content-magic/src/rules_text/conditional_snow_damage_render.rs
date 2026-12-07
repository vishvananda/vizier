use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ProposalKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass damage has no targets",
        ));
    }
    let (normal, upgraded) = conditional_damage_amounts(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(object_subject(catalog, face, true));
    append_mass_damage(&mut output, normal);
    output.text(". If you control a snow Swamp, ");
    output.extend(object_subject(catalog, face, false));
    append_mass_damage(&mut output, upgraded);
    output.text(" instead.");
    output.extend(activation_suffix(
        catalog,
        face,
        ability
            .activation
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "conditional snow mass-damage activation",
            ))?,
    ));
    Ok(output.finish())
}

fn append_mass_damage(output: &mut TokenBuilder, amount: i64) {
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to each creature and each player");
}

fn conditional_damage_amounts(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(i64, i64), RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage resolution",
        ))?;
    let [player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage controller",
        ));
    };
    let [
        Operation::Query {
            out: condition,
            kind: QueryKind::PlayerControlsSnowSwamp,
            inputs,
        },
        Operation::If {
            condition: tested,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage branch",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || condition.value_type != ValueType::Bool
        || condition.index == player.index
        || inputs.as_slice() != [*player]
        || condition != tested
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage query",
        ));
    }
    Ok((
        branch_damage_amount(else_operations, [*player, *condition])?,
        branch_damage_amount(then_operations, [*player, *condition])?,
    ))
}

fn branch_damage_amount(
    operations: &[Operation],
    outer: [Register; 2],
) -> Result<i64, RulesTextErrorKind> {
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: mask,
            value: types,
        },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: creature_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: player_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Simultaneous {
            operations,
            maximum,
        },
    ] = operations
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage recipients",
        ));
    };
    let [creature_loop, player_loop] = operations.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage loops",
        ));
    };
    let creature = damage_recipient(creature_loop, *creatures, *amount, ValueType::Object)?;
    let player = damage_recipient(player_loop, *players, *amount, ValueType::Player)?;
    let registers = [
        outer[0],
        outer[1],
        *amount,
        *battlefield,
        *mask,
        *creatures,
        *players,
        creature,
        player,
    ];
    if *value < 0
        || amount.value_type != ValueType::Int
        || battlefield.value_type != ValueType::Region
        || mask.value_type != ValueType::Int
        || creatures.value_type != ValueType::ObjectSet
        || players.value_type != ValueType::PlayerSet
        || *types != i64::from(crate::PermanentType::Creature.runtime_bit())
        || creature_inputs.as_slice() != [*battlefield, *mask]
        || !player_inputs.is_empty()
        || *maximum != 2 * MAXIMUM_BOUNDED_ITEMS
        || registers
            .iter()
            .map(|register| register.index)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != registers.len()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional snow mass-damage proposals",
        ));
    }
    Ok(*value)
}

fn damage_recipient(
    operation: &Operation,
    expected_collection: Register,
    amount: Register,
    item_type: ValueType,
) -> Result<Register, RulesTextErrorKind> {
    if let Operation::ForEach {
        collection,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    } = operation
        && *collection == expected_collection
        && item.value_type == item_type
        && let [
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            },
        ] = operations.as_slice()
        && inputs.as_slice() == [*item, amount]
    {
        return Ok(*item);
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "conditional snow mass-damage recipient",
    ))
}
