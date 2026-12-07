use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::{RulesTextBlock, RulesTextRenderer};
use crate::split_trailing_surveil;
use crate::{AbilityDefinition, AbilityKind, NumberExpr};
use vizier_rules::Operation;
#[cfg(test)]
use vizier_rules::{ActionKind, Capability, Program, ProgramKind, RegionKind, ValueType};

impl RulesTextRenderer<'_> {
    pub(super) fn render_spell_with_trailing_surveil(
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
        let Some((mut primary_program, count)) = split_trailing_surveil(program) else {
            return Ok(None);
        };
        let controller = match &program.operations[program.operations.len() - 6] {
            Operation::ResolveRegion {
                owner: Some(controller),
                ..
            } => *controller,
            _ => return Ok(None),
        };
        if super::spell_cantrip_render::operations_do_not_use(
            &primary_program.operations,
            controller,
        ) {
            primary_program
                .parameters
                .retain(|parameter| *parameter != controller);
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
        let Ok(mut block) = primary else {
            return Ok(None);
        };

        let mut clause = TokenBuilder::default();
        clause.text("Surveil ");
        clause.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Digits,
        }));
        clause.text(".");
        block.tokens.push(RulesTextToken::Text("\n".to_owned()));
        block.tokens.extend(clause.finish());
        Ok(Some(block))
    }
}

#[cfg(test)]
pub(in crate::rules_text::render) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::Register;

    pub(in crate::rules_text::render) fn splits_a_typed_trailing_surveil_sequence() {
        let controller = Register::new(0, ValueType::Player);
        let library = Register::new(1, ValueType::Region);
        let graveyard = Register::new(2, ValueType::Region);
        let amount = Register::new(3, ValueType::Int);
        let marker = Register::new(4, ValueType::Bool);
        let program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::CoreAction(ActionKind::InspectLibraryTop),
                Capability::CoreAction(ActionKind::ReorderRegionTop),
            ]),
            operations: vec![
                Operation::ConstBool {
                    out: marker,
                    value: true,
                },
                Operation::ResolveRegion {
                    out: library,
                    kind: RegionKind::Library,
                    owner: Some(controller),
                },
                Operation::ResolveRegion {
                    out: graveyard,
                    kind: RegionKind::Graveyard,
                    owner: Some(controller),
                },
                Operation::ConstInt {
                    out: amount,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    inputs: vec![controller, controller, amount],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    inputs: vec![controller, library, amount, graveyard],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };

        let (primary, count) = split_trailing_surveil(&program).expect("surveil tail");
        assert_eq!(count, 1);
        assert!(matches!(
            primary.operations.as_slice(),
            [Operation::ConstBool { .. }, Operation::Return]
        ));
        assert!(
            split_trailing_surveil(&Program {
                operations: program.operations[1..].to_vec(),
                ..program.clone()
            })
            .is_none()
        );
    }
}
