use super::{RulesTextBlock, RulesTextRenderer};
use crate::{AbilityDefinition, AbilityKind};
use vizier_rules::{Capability, Operation, Program, ProgramKind, ProposalKind, ValueType};

use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextToken};
use crate::{NumberExpr, RulesTextErrorKind};

pub(crate) fn split_trailing_controller_draw(program: &Program) -> Option<(Program, i64)> {
    let prefix_len = program.operations.len().checked_sub(3)?;
    let [
        Operation::ConstInt {
            out: draw_count,
            value,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
        Operation::Return,
    ] = &program.operations[prefix_len..]
    else {
        return None;
    };
    let [player, count] = inputs.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::Resolution
        || *value <= 0
        || *count != *draw_count
        || player.value_type != ValueType::Player
        || draw_count.value_type != ValueType::Int
        || !program.parameters.contains(player)
        || !has_primary_effect(&program.operations[..prefix_len])
        || program.operations[..prefix_len].iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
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
    if operations_do_not_use(&primary.operations, *player) {
        primary.parameters.retain(|parameter| parameter != player);
    }
    primary
        .required_capabilities
        .remove(&Capability::DrawProposal);
    Some((primary, *value))
}

fn has_primary_effect(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ApplyAction { .. } => true,
        Operation::ProposeEvent { kind, .. } => *kind != ProposalKind::Draw,
        Operation::Simultaneous { operations, .. } | Operation::ForEach { operations, .. } => {
            has_primary_effect(operations)
        }
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => has_primary_effect(then_operations) || has_primary_effect(else_operations),
        _ => false,
    })
}

pub(super) fn operations_do_not_use(
    operations: &[Operation],
    player: vizier_rules::Register,
) -> bool {
    operations.iter().all(|operation| match operation {
        Operation::ApplyAction { inputs, .. }
        | Operation::ProposeEvent { inputs, .. }
        | Operation::Query { inputs, .. }
        | Operation::Select { inputs, .. } => !inputs.contains(&player),
        Operation::ResolveRegion { owner, .. } => owner.as_ref() != Some(&player),
        Operation::Capture { value, .. } => *value != player,
        Operation::ValidateTarget { target, .. } => *target != player,
        Operation::AsTarget { out, input } => *out != player && *input != player,
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        } => *collection != player && *item != player && operations_do_not_use(operations, player),
        Operation::Simultaneous { operations, .. } => operations_do_not_use(operations, player),
        Operation::ConstBool { .. }
        | Operation::ConstInt { .. }
        | Operation::ConstDuration { .. }
        | Operation::Return => true,
        _ => false,
    })
}

pub(super) fn render_draw_clause(count: i64) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Draw");
    if count == 1 {
        output.text(" a card");
    } else {
        output.text(" ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(count),
            style: NumberStyle::Word,
        }));
        output.text(" cards");
    }
    output.text(".");
    output.finish()
}

impl RulesTextRenderer<'_> {
    pub(super) fn render_ability_effects(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if let Some(block) = super::super::trigger_source_death_damage_render::embedded_token(
            self.catalog,
            self,
            ability,
        ) {
            return Ok(block);
        }
        if let Some(block) = super::spell_optional_equipment_render::render(self, ability)? {
            return Ok(block);
        }
        if let Some(block) = self.render_spell_with_trailing_surveil(ability)? {
            return Ok(block);
        }
        if let Some(block) = super::temporary_pump_token_render::render(self, ability)? {
            return Ok(block);
        }
        if let Some(block) = self.render_target_set_or_strive(ability)? {
            return Ok(block);
        }
        if let Some(block) = self.render_spell_with_trailing_draw(ability)? {
            return Ok(block);
        }
        self.render_primary_ability_effects(ability)
    }

    fn render_spell_with_trailing_draw(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
        if ability.kind != AbilityKind::Spell {
            return Ok(None);
        }
        let Some(program_id) = ability.programs.resolution else {
            return Ok(None);
        };
        let Some(program) = self.catalog.program(program_id) else {
            return Ok(None);
        };
        let coven = super::super::coven_render::unguard_draw(program);
        let ordinary = coven.as_ref().unwrap_or(program);
        let Some((primary_program, draw_count)) = split_trailing_controller_draw(ordinary) else {
            return Ok(None);
        };
        let Operation::ProposeEvent { inputs, .. } =
            &ordinary.operations[ordinary.operations.len() - 2]
        else {
            unreachable!("recognized draw tail");
        };
        let draw_player = inputs[0];
        let mut remaining = ability
            .targets
            .iter()
            .map(|target| usize::from(target.maximum))
            .sum::<usize>();
        for parameter in &program.parameters {
            if *parameter == draw_player {
                if remaining != 0 {
                    return Ok(None);
                }
                break;
            }
            if matches!(parameter.value_type, ValueType::Target | ValueType::Player) {
                remaining = remaining.saturating_sub(1);
            }
        }

        let Some(program_index) = self
            .catalog
            .programs
            .iter()
            .position(|candidate| std::ptr::eq(candidate, program))
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "catalog resolution program index",
            ));
        };

        // Reuse an isolated catalog while formatting this renderer's cantrips.
        // Only the primary program is substituted, and it is restored before
        // returning so another ability always sees the complete catalog.
        let mut scratch = self.cantrip_catalog.borrow_mut();
        let catalog = scratch.get_or_insert_with(|| self.catalog.clone());
        let primary_ability = catalog
            .ability(ability.id)
            .ok_or(RulesTextErrorKind::MissingAbility)?
            .clone();
        let original = std::mem::replace(&mut catalog.programs[program_index], primary_program);
        let budget = self.shared_budget.unwrap_or(&self.render_budget);
        let mut renderer = RulesTextRenderer::new(catalog, self.reminder_policy);
        renderer.render_budget.set(budget.get());
        renderer.token_depth = self.token_depth;
        let primary = renderer.render_ability_effects(&primary_ability);
        budget.set(renderer.render_budget.get());
        catalog.programs[program_index] = original;
        // A draw can belong to the primary operation's own contract (ante,
        // counter payments). Let its canonical renderer inspect the full program.
        let Ok(mut block) = primary else {
            return Ok(None);
        };

        block.tokens.push(RulesTextToken::Text("\n".to_owned()));
        let mut draw = render_draw_clause(draw_count);
        if coven.is_some() {
            if let Some(RulesTextToken::Text(text)) = draw.first_mut() {
                text.make_ascii_lowercase();
            }
            block.tokens.push(RulesTextToken::Text(
                "Coven — Then if you control three or more creatures with different powers, "
                    .to_owned(),
            ));
        }
        block.tokens.extend(draw);
        Ok(Some(block))
    }
}

#[cfg(test)]
pub(in crate::rules_text) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::Register;

    pub(in crate::rules_text) fn splits_a_typed_controller_draw_tail() {
        super::super::spell_surveil_render::tests::splits_a_typed_trailing_surveil_sequence();
        super::super::temporary_pump_token_render::tests::splits_a_typed_treasure_creation_tail();
        let player = Register::new(0, ValueType::Player);
        let target = Register::new(1, ValueType::Target);
        let count = Register::new(2, ValueType::Int);
        let program = Program {
            version: 1,
            continuation_version: 1,
            kind: ProgramKind::Resolution,
            parameters: vec![target, player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::DrawProposal]),
            operations: vec![
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, player],
                },
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                },
                Operation::Return,
            ],
        };

        let (primary, count) =
            split_trailing_controller_draw(&program).expect("draw tail is recognized");
        assert_eq!(count, 1);
        assert!(matches!(
            primary.operations.as_slice(),
            [
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
                Operation::Return
            ]
        ));
        assert!(
            !primary
                .required_capabilities
                .contains(&Capability::DrawProposal)
        );
    }

    pub(in crate::rules_text) fn leaves_a_standalone_draw_program_intact() {
        let player = Register::new(0, ValueType::Player);
        let count = Register::new(1, ValueType::Int);
        let program = Program {
            version: 1,
            continuation_version: 1,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::DrawProposal]),
            operations: vec![
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                },
                Operation::Return,
            ],
        };

        assert!(split_trailing_controller_draw(&program).is_none());
    }

    pub(in crate::rules_text) fn rejects_a_draw_that_is_not_the_final_resolution_clause() {
        let player = Register::new(0, ValueType::Player);
        let count = Register::new(1, ValueType::Int);
        let program = Program {
            version: 1,
            continuation_version: 1,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::DrawProposal]),
            operations: vec![
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                },
                Operation::Return,
                Operation::Return,
            ],
        };

        assert!(split_trailing_controller_draw(&program).is_none());
    }
}
