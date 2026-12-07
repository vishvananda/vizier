use vizier_rules::{
    ActionKind, DurationKind, Operation, ProgramKind, ProposalKind, Register, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, TargetControllerRelation,
    TargetPredicate, TriggerEventKind, TriggerSubject,
};

use super::fragments::{TokenBuilder, ability_activation_prefix, object_subject};
use super::misc_render::append_token_characteristics;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_coin_flip_life_stakes(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one coin-flip life-stakes target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetPredicate::OpponentPlayer
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent coin-flip life-stakes target",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ResolveRandomBinaryOutcome,
                ..
            }
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "coin-flip life-stakes action",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip.");
    Ok(output.finish())
}

pub(super) fn render_random_binary(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let primary = resolution_program(catalog, ability)?;
    if !primary.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ResolveRandomBinaryOutcome,
                ..
            }
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random binary outcome action",
        ));
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "linked random outcome ability",
        ))?;
    let branch = resolution_program(catalog, linked)?;
    let [
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = branch.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random outcome branch",
        ));
    };
    if target_pump_branches(branch, then_operations, else_operations) {
        return render_target_pump(catalog, face, ability, then_operations, else_operations);
    }
    if branch
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == ValueType::Bool)
        != Some(condition)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random outcome boolean parameter",
        ));
    }
    if creates_token(then_operations) && damages_controller(else_operations) {
        return render_token_or_damage(
            catalog,
            face,
            ability,
            linked,
            then_operations,
            else_operations,
        );
    }
    if then_operations.is_empty()
        && damages_controller(else_operations)
        && let Some(trigger) = &ability.trigger
        && trigger.event == TriggerEventKind::StepOrPhase
    {
        let damage = proposal_integer(else_operations, ProposalKind::Damage, 1)?;
        if damage <= 0 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "positive coin flip damage",
            ));
        }
        let mut output = TokenBuilder::default();
        super::trigger_render::append_source_controller_step_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text("flip a coin. If you lose the flip, ");
        output.extend(object_subject(catalog, face, false));
        output.text(" deals ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(damage),
            style: NumberStyle::Digits,
        }));
        output.text(" damage to you.");
        return Ok(output.finish());
    }
    if then_operations.is_empty() {
        return render_combat_loss(catalog, face, ability, branch, else_operations);
    }
    if draws_one(then_operations)
        && counters_validated_target(else_operations)
        && let Some(name) = draw_or_counter_target_name(catalog, face, ability)
    {
        return render_draw_or_counter(catalog, face, ability, name);
    }
    if matches!(
        ability.targets.as_slice(),
        [target] if target.predicate == TargetPredicate::OpponentPlayerOrPlaneswalker
    ) {
        return render_controlled_count_damage(
            catalog,
            face,
            ability,
            branch,
            then_operations,
            else_operations,
        );
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "supported random binary branches",
    ))
}

fn target_pump_branches(
    branch: &vizier_rules::Program,
    success: &[Operation],
    failure: &[Operation],
) -> bool {
    branch.kind == ProgramKind::Resolution
        && branch.captures.len() == 3
        && branch
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == ValueType::Target)
        && target_pump_branch(success).is_some()
        && target_pump_branch(failure).is_some()
}

fn target_pump_branch(operations: &[Operation]) -> Option<(Register, i64, i64)> {
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: power,
            value: power_value,
        },
        Operation::ConstInt {
            out: toughness,
            value: toughness_value,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: captured_toughness,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations
    else {
        return None;
    };
    (target == captured_target
        && power == captured_power
        && toughness == captured_toughness
        && inputs.len() == 2
        && inputs[1] == *duration)
        .then_some((*target, *power_value, *toughness_value))
}

fn render_target_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    success: &[Operation],
    failure: &[Operation],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some((target, success_power, success_toughness)) = target_pump_branch(success) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random target pump success branch",
        ));
    };
    let Some((failure_target, failure_power, failure_toughness)) = target_pump_branch(failure)
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random target pump failure branch",
        ));
    };
    let [target_group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random target pump target group",
        ));
    };
    if target != failure_target
        || !ability.targets.iter().all(|group| group.minimum == 1)
        || target_group.maximum != 1
        || !target_group.distinct
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random target pump target shape",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Flip a coin. If you win the flip, ");
    output.extend(super::fragments::effect_recipient(
        catalog, face, ability, false,
    )?);
    output.text(" gets ");
    super::fragments::append_power_toughness_modifier(
        &mut output,
        crate::NumberExpr::Constant(success_power),
        crate::NumberExpr::Constant(success_toughness),
    );
    output.text(" until end of turn. If you lose the flip, it gets ");
    super::fragments::append_power_toughness_modifier(
        &mut output,
        crate::NumberExpr::Constant(failure_power),
        crate::NumberExpr::Constant(failure_toughness),
    );
    output.text(" until end of turn.");
    if let Some(activation) = &ability.activation {
        output.extend(super::fragments::activation_suffix(
            catalog, face, activation,
        ));
    }
    Ok(output.finish())
}

pub(super) fn render_repeated_coin_flip_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one repeated coin-flip opponent target",
        ));
    };
    if ability.kind != crate::AbilityKind::Spell
        || ability.activation.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetPredicate::OpponentPlayer
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "repeated coin-flip opponent target",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let [target_parameter, controller_parameter] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "repeated coin-flip parameters",
        ));
    };
    if program.kind != vizier_rules::ProgramKind::Resolution
        || target_parameter.value_type != ValueType::Target
        || controller_parameter.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "repeated coin-flip resolution program",
        ));
    }
    let target_parameter = *target_parameter;
    let controller_parameter = *controller_parameter;
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::RepeatCoinFlipDamage,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "repeated coin-flip resolution",
        ));
    };
    if *validated != target_parameter
        || inputs.as_slice() != [controller_parameter, target_parameter]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "repeated coin-flip resolution links",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("You and target opponent each flip a coin. ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(
        " deals 1 damage to each player whose coin comes up tails. Repeat this process until both players' coins come up heads on the same flip.",
    );
    Ok(output.finish())
}

/// The `you flip a coin ... loses the game` clause of a coin flip whose
/// branches end the game for the ability's targeted player or its controller.
///
/// The caller owns the sentence that precedes the flip; this keeps one owner
/// for reading a linked binary outcome out of the typed programs.
pub(super) fn append_target_or_controller_loss_flip(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let primary = resolution_program(catalog, ability)?;
    if !primary.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ResolveRandomBinaryOutcome,
                ..
            }
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random binary outcome action",
        ));
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "linked random outcome ability",
        ))?;
    let branch = resolution_program(catalog, linked)?;
    let [
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = branch.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random outcome branch",
        ));
    };
    if branch
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == ValueType::Bool)
        != Some(condition)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random outcome boolean parameter",
        ));
    }
    let [target] = branch
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Target)
        .copied()
        .collect::<Vec<_>>()[..]
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted-player parameter",
        ));
    };
    let [controller] = branch
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Player)
        .copied()
        .collect::<Vec<_>>()[..]
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "ability-controller parameter",
        ));
    };
    if !target_loses_game(then_operations, target) || !loses_game(else_operations, controller) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-or-controller loss branches",
        ));
    }
    output.text(
        "you flip a coin. If you win the flip, that player loses the game. If you lose the flip, you lose the game.",
    );
    Ok(())
}

fn target_loses_game(operations: &[Operation], target: vizier_rules::Register) -> bool {
    matches!(
        operations,
        [
            Operation::Query {
                out: player,
                kind: vizier_rules::QueryKind::TargetController,
                inputs: query_inputs,
            },
            Operation::ApplyAction {
                kind: ActionKind::LoseGame,
                inputs: action_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] if query_inputs.as_slice() == [target] && action_inputs.as_slice() == [*player]
    )
}

fn loses_game(operations: &[Operation], player: vizier_rules::Register) -> bool {
    matches!(
        operations,
        [Operation::ApplyAction {
            kind: ActionKind::LoseGame,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        }] if inputs.as_slice() == [player]
    )
}

fn render_draw_or_counter(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    name: crate::CardNameId,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Flip a coin. If you win the flip, draw a card. If you lose the flip, counter target artifact spell you control that isn't the target of an ability from another creature named ");
    output.token(RulesTextToken::CardName(name));
    output.text(".");
    Ok(output.finish())
}

fn render_controlled_count_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    branch: &vizier_rules::Program,
    success: &[Operation],
    failure: &[Operation],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [controller, source, outcome, target] = branch.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random creature-count parameters",
        ));
    };
    if controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || outcome.value_type != ValueType::Bool
        || target.value_type != ValueType::Target
        || !dynamic_damage_operations(success, *controller, *target, *target, false)
        || !dynamic_damage_operations(failure, *controller, *target, *controller, true)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random creature-count branches",
        ));
    }
    if ability.targets.len() != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random creature-count target",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Flip a coin. If you win the flip, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals damage to target opponent or planeswalker");
    output.text(" equal to the number of creatures you control. If you lose the flip, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals damage to you equal to the number of creatures that opponent or that planeswalker's controller controls.");
    Ok(output.finish())
}

fn dynamic_damage_operations(
    operations: &[Operation],
    controller: Register,
    target: Register,
    recipient: Register,
    target_controller_count: bool,
) -> bool {
    let Some(Operation::ValidateTarget {
        target: validated,
        target_spec: 1,
    }) = operations.first()
    else {
        return false;
    };
    if *validated != target {
        return false;
    }
    let mut index = 1;
    let count_player = if target_controller_count {
        let Some(Operation::Query {
            out,
            kind: vizier_rules::QueryKind::TargetController,
            inputs,
        }) = operations.get(index)
        else {
            return false;
        };
        if inputs.as_slice() != [target] {
            return false;
        }
        index += 1;
        *out
    } else {
        controller
    };
    let Some(Operation::ResolveRegion {
        out: battlefield,
        kind: vizier_rules::RegionKind::Battlefield,
        owner: None,
    }) = operations.get(index)
    else {
        return false;
    };
    index += 1;
    let Some(Operation::ConstInt {
        out: type_mask,
        value,
    }) = operations.get(index)
    else {
        return false;
    };
    if *value != i64::from(crate::PermanentType::Creature.runtime_bit()) {
        return false;
    }
    index += 1;
    let Some(Operation::Select {
        out: creatures,
        selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
        inputs,
        maximum,
    }) = operations.get(index)
    else {
        return false;
    };
    if inputs.as_slice() != [*battlefield, *type_mask]
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
    {
        return false;
    }
    index += 1;
    let Some(Operation::Select {
        out: controlled_objects,
        selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
        inputs,
        maximum,
    }) = operations.get(index)
    else {
        return false;
    };
    if inputs.as_slice() != [*creatures, count_player]
        || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
    {
        return false;
    }
    index += 1;
    let Some(Operation::Query {
        out: amount,
        kind: vizier_rules::QueryKind::ObjectSetSize,
        inputs,
    }) = operations.get(index)
    else {
        return false;
    };
    if inputs.as_slice() != [*controlled_objects] {
        return false;
    }
    index += 1;
    matches!(
        operations.get(index),
        Some(Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        }) if inputs.as_slice() == [recipient, *amount]
            && index + 1 == operations.len()
    )
}

fn draws_one(operations: &[Operation]) -> bool {
    proposal_integer(operations, ProposalKind::Draw, 1).ok() == Some(1)
}

fn counters_validated_target(operations: &[Operation]) -> bool {
    let validated = operations.iter().find_map(|operation| match operation {
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        } => Some(*target),
        _ => None,
    });
    validated.is_some_and(|validated| {
        operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CounterStackObject,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } if inputs.as_slice() == [validated]
            )
        })
    })
}

fn draw_or_counter_target_name(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Option<crate::CardNameId> {
    let [target] = ability.targets.as_slice() else {
        return None;
    };
    let artifact = catalog.registries.card_types.id_for("Artifact")?;
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let TargetPredicate::SpellCharacteristics {
        required_types,
        controller: TargetControllerRelation::SourceController,
        excluding_abilities_from_other_sources: Some(excluded),
    } = &target.predicate
    else {
        return None;
    };
    (required_types == &[artifact] && excluded.card_type == creature)
        .then_some(excluded.name.unwrap_or(face.name))
}

fn render_token_or_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    linked: &AbilityDefinition,
    success: &[Operation],
    failure: &[Operation],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [token_id] = linked.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one random outcome token definition",
        ));
    };
    let token = catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered random outcome token",
        ))?;
    let token_count = proposal_integer(success, ProposalKind::CreateToken, 2)?;
    let damage = proposal_integer(failure, ProposalKind::Damage, 1)?;
    if token_count != 1 || damage <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bounded random outcome values",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Flip a coin. If you win the flip, create a ");
    append_token_characteristics(&mut output, token);
    output.text("token");
    if !token.keywords.is_empty() {
        output.text(" with ");
        for (index, keyword) in token.keywords.iter().enumerate() {
            if index != 0 {
                output.text(" and ");
            }
            output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
        }
    }
    output.text(". If you lose the flip, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(damage),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to you.");
    Ok(output.finish())
}

fn render_combat_loss(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    branch: &vizier_rules::Program,
    operations: &[Operation],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .filter(|trigger| {
            matches!(
                trigger.event,
                TriggerEventKind::AttackersDeclared | TriggerEventKind::BecomesBlocking
            ) && trigger.subject == TriggerSubject::Source
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source attacks trigger",
        ))?;
    if trigger.step.is_some() || ability.activation.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source attacks random trigger shape",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(match trigger.event {
        TriggerEventKind::AttackersDeclared => " attacks, flip a coin. If you lose the flip, ",
        TriggerEventKind::BecomesBlocking => " blocks, flip a coin. If you lose the flip, ",
        _ => unreachable!("validated combat trigger"),
    });
    output.extend(super::combat_branch_render::render_combat_branch(
        catalog,
        face,
        &branch.parameters,
        operations,
    )?);
    Ok(output.finish())
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "random outcome resolution program",
        ))
}

fn creates_token(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )
    })
}

fn damages_controller(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs.first().is_some_and(|input| input.value_type == ValueType::Player)
        )
    })
}

fn proposal_integer(
    operations: &[Operation],
    kind: ProposalKind,
    input: usize,
) -> Result<i64, RulesTextErrorKind> {
    let inputs = operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: actual,
                inputs,
            } if *actual == kind => Some(inputs),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "random branch proposal",
        ))?;
    let register = inputs
        .get(input)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "random branch numeric input",
        ))?;
    operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ConstInt { out, value } if out == register => Some(*value),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "random branch integer constant",
        ))
}
