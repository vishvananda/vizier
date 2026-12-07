//! Decode the paid-cost branch around an ordinary spell's canonical renderer.
use super::{CanonicalAbility, RulesTextRenderer};
use crate::rules_text::{RulesTextBlock, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};

pub(super) fn has_guard(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::SpellProwlPaid,
                        ..
                    }
                )
            })
        })
}

impl RulesTextRenderer<'_> {
    pub(super) fn render_prowl(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        if has_guard(self.catalog, ability) {
            return Some(self.render_prowl_rider(canonical, ability, mechanic));
        }
        ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| {
                trigger.intervening_condition
                    == Some(crate::TriggerConditionDefinition::SourceProwlPaid)
            })
            .then(|| self.render_action(canonical, ability, super::super::prowl_render::entry))
    }

    pub(super) fn render_prowl_rider(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("prowl spell guard");
        let id = ability.programs.resolution.ok_or_else(invalid)?;
        let program = self.catalog.program(id).ok_or_else(invalid)?;
        let index = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::SpellProwlPaid,
                        ..
                    }
                )
            })
            .ok_or_else(invalid)?;
        let [
            Operation::Query { out, inputs, .. },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] = &program.operations[index..]
        else {
            return Err(invalid());
        };
        if out != condition || !inputs.is_empty() || !else_operations.is_empty() {
            return Err(invalid());
        }
        let mut ordinary_catalog = self.catalog.clone();
        let mut ordinary = program.clone();
        ordinary.operations.truncate(index);
        ordinary.operations.push(Operation::Return);
        ordinary_catalog.programs[id.index() as usize] = ordinary;
        let renderer = RulesTextRenderer::new(&ordinary_catalog, self.reminder_policy);
        let mut block = renderer.render_effect_body(canonical, ability, mechanic)?;
        block.tokens.push(RulesTextToken::Text(
            " If this spell's prowl cost was paid, ".into(),
        ));
        let text = match then_operations.as_slice() {
            [
                Operation::ConstInt { out: count, value },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                },
            ] if inputs.len() == 2
                && inputs[1] == *count
                && inputs[0].value_type == vizier_rules::ValueType::Player
                && *value > 0 =>
            {
                if *value == 1 {
                    "draw a card.".to_owned()
                } else {
                    block.tokens.push(RulesTextToken::Text("draw ".into()));
                    block.tokens.push(super::super::fragments::number(
                        *value,
                        super::super::token::NumberStyle::Word,
                    ));
                    " cards.".into()
                }
            }
            [
                Operation::ApplyAction {
                    kind: ActionKind::GrantExtraTurn,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
            ] if inputs.len() == 1 && inputs[0].value_type == vizier_rules::ValueType::Player => {
                "take an extra turn after this one.".into()
            }
            _ => return Err(invalid()),
        };
        block.tokens.push(RulesTextToken::Text(text));
        Ok(block)
    }
}
