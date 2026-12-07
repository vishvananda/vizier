use crate::{AbilityDefinition, AbilityKind, RulesTextErrorKind};
#[cfg(test)]
use vizier_rules::Register;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, ValueType,
};

use super::super::token::RulesTextToken;
use super::{RulesTextBlock, RulesTextRenderer};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell {
        return Ok(None);
    }
    let Some(program_id) = ability.programs.resolution else {
        return Ok(None);
    };
    let Some(program) = renderer.catalog.program(program_id) else {
        return Ok(None);
    };
    let Some((primary_program, token_program)) = split_treasure_creation(program) else {
        return Ok(None);
    };
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Treasure token definition",
        ));
    };
    let Some(token) = renderer.catalog.token(*token_id) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered Treasure token definition",
        ));
    };
    let Some(treasure_subtype) = renderer.catalog.registries.subtypes.id_for("Treasure") else {
        return Ok(None);
    };
    if !token.type_line.subtypes.contains(&treasure_subtype) {
        return Ok(None);
    }
    let face = renderer
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let program_index = renderer
        .catalog
        .programs
        .iter()
        .position(|candidate| std::ptr::eq(candidate, program))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "catalog resolution program index",
        ))?;

    let mut scratch = renderer.cantrip_catalog.borrow_mut();
    let catalog = scratch.get_or_insert_with(|| renderer.catalog.clone());
    let scratch_ability = catalog
        .ability(ability.id)
        .ok_or(RulesTextErrorKind::MissingAbility)?
        .clone();
    let original = std::mem::replace(&mut catalog.programs[program_index], primary_program);
    let budget = renderer.shared_budget.unwrap_or(&renderer.render_budget);
    let mut primary_renderer = RulesTextRenderer::new(catalog, renderer.reminder_policy);
    primary_renderer.render_budget.set(budget.get());
    primary_renderer.token_depth = renderer.token_depth;
    let primary = primary_renderer.render_primary_ability_effects(&scratch_ability);
    budget.set(primary_renderer.render_budget.get());
    catalog.programs[program_index] = token_program;
    let token_text =
        super::super::misc_draw_token_render::render_token_creation_with_treasure_reminder(
            catalog,
            face,
            &scratch_ability,
        );
    catalog.programs[program_index] = original;
    let mut block = primary?;
    let token_text = token_text?;
    block.tokens.push(RulesTextToken::Text("\n".to_owned()));
    block.tokens.extend(token_text);
    Ok(Some(block))
}

fn split_treasure_creation(program: &Program) -> Option<(Program, Program)> {
    let prefix_len = program.operations.len().checked_sub(3)?;
    let [
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        Operation::Return,
    ] = &program.operations[prefix_len..]
    else {
        return None;
    };
    let [definition, controller, proposed_count] = inputs.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::Resolution
        || *count < 1
        || *proposed_count != *count_register
        || count_register.value_type != ValueType::Int
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
        || !program.parameters.contains(definition)
        || !program.parameters.contains(controller)
        || !program
            .required_capabilities
            .contains(&Capability::CreateTokenProposal)
        || !program.operations[..prefix_len].iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
        || program.operations[..prefix_len].iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            )
        })
    {
        return None;
    }

    let mut primary = program.clone();
    primary.operations.truncate(prefix_len);
    primary.operations.push(Operation::Return);
    primary
        .parameters
        .retain(|parameter| parameter != definition && parameter != controller);
    primary
        .required_capabilities
        .remove(&Capability::CreateTokenProposal);

    let mut token = program.clone();
    token.parameters = vec![*definition, *controller];
    token.captures.clear();
    token.required_capabilities =
        std::collections::BTreeSet::from([Capability::CreateTokenProposal]);
    token.operations = program.operations[prefix_len..].to_vec();
    Some((primary, token))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;

    pub(in crate::rules_text) fn splits_a_typed_treasure_creation_tail() {
        let target = Register::new(0, ValueType::Target);
        let ability = Register::new(1, ValueType::Ability);
        let definition = Register::new(2, ValueType::Definition);
        let controller = Register::new(3, ValueType::Player);
        let count = Register::new(4, ValueType::Int);
        let program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target, ability, definition, controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CoreAction(ActionKind::CreateContinuousEffect),
                Capability::CreateTokenProposal,
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![ability],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs: vec![definition, controller, count],
                },
                Operation::Return,
            ],
        };

        let (primary, token) = split_treasure_creation(&program).expect("typed token tail");
        assert_eq!(primary.parameters, [target, ability]);
        assert_eq!(
            primary.operations,
            [
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![ability],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
        );
        assert!(
            !primary
                .required_capabilities
                .contains(&Capability::CreateTokenProposal)
        );
        assert_eq!(token.parameters, [definition, controller]);
        assert!(matches!(
            token.operations.as_slice(),
            [
                Operation::ConstInt { value: 1, .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                },
                Operation::Return
            ]
        ));
    }
}
