//! Decode the target-set envelope before asking the existing effect owner to render.
use super::super::target_group_decode::scalar_program;
use super::{RulesTextBlock, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};

impl RulesTextRenderer<'_> {
    pub(super) fn render_target_set_or_strive(
        &self,
        ability: &crate::AbilityDefinition,
    ) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
        let Some(program_id) = ability.programs.resolution else {
            return Ok(None);
        };
        let program =
            self.catalog
                .program(program_id)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "target-set resolution",
                ))?;
        // This canonical group owner renders the simultaneous return batch.
        if crate::attachment_return_program::source_parameter(program).is_some() {
            return Ok(None);
        }
        let set = ability.targets.as_slice().first().filter(|t| {
            ability.targets.len() == 1
                && t.minimum == 0
                && t.maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
        });
        let scalar = set.and_then(|t| scalar_program(program, t.maximum));
        // Fireball's target-count cost is part of its existing division contract.
        if scalar.is_none()
            && (ability.target_count_cost_increase.is_none()
                || self.mechanic_name(ability) == Some("damage.even_division"))
        {
            return Ok(None);
        }
        let mut catalog = self.catalog.clone();
        let mut subject = ability.clone();
        subject.target_count_cost_increase = None;
        if let Some(scalar) = scalar {
            catalog.programs[usize::try_from(program_id.index()).expect("program index")] = scalar;
            subject.targets[0].minimum = 1;
            subject.targets[0].maximum = 1;
        } else if set.is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "independent target-set effect",
            ));
        }
        catalog.abilities[usize::try_from(subject.id.index()).expect("ability index")] =
            subject.clone();
        let mut renderer = RulesTextRenderer::new(&catalog, self.reminder_policy);
        let budget = self.shared_budget.unwrap_or(&self.render_budget);
        renderer.shared_budget = Some(budget);
        renderer.token_depth = self.token_depth;
        let mut block = renderer.render_ability_effects(&subject)?;
        if set.is_some() {
            pluralize(&mut block.tokens)?;
        }
        if let Some(increase) = &ability.target_count_cost_increase {
            if increase.free_targets != 1 {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one free strive target",
                ));
            }
            let mut prefix = super::super::fragments::TokenBuilder::default();
            prefix.text("Strive — This spell costs ");
            prefix.extend(super::super::fragments::mana_cost_tokens(
                self.catalog,
                increase.cost,
            )?);
            prefix.text(" more to cast for each target beyond the first.\n");
            let mut tokens = prefix.finish();
            tokens.extend(block.tokens);
            block.tokens = tokens;
        }
        Ok(Some(block))
    }
}

fn pluralize(tokens: &mut Vec<RulesTextToken>) -> Result<(), RulesTextErrorKind> {
    let mut found = false;
    let mut plural_noun = false;
    let mut result = Vec::new();
    for token in std::mem::take(tokens) {
        match token {
            RulesTextToken::Text(mut text) => {
                if !found && (text.contains("Target ") || text.contains("target ")) {
                    text = if text.contains("Target ") {
                        text.replacen("Target ", "Any number of target ", 1)
                    } else {
                        text.replacen("target ", "any number of target ", 1)
                    };
                    found = true;
                    plural_noun = true;
                }
                text = text.replace(" gets ", " get ").replace(" gains ", " gain ");
                result.push(RulesTextToken::Text(text));
            }
            RulesTextToken::CardType(id, case) if plural_noun => {
                result.push(RulesTextToken::CardType(id, case));
                result.push(RulesTextToken::Text("s".to_owned()));
                plural_noun = false;
            }
            other => result.push(other),
        }
    }
    if !found || plural_noun {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "plural target noun",
        ));
    }
    *tokens = result;
    Ok(())
}
