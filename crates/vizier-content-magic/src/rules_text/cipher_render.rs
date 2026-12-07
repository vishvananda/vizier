//! Decode the encoding suffix before rendering the ordinary spell body.
use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};
use crate::{AbilityDefinition, AbilityKind, cipher_program};
use vizier_rules::Operation;

impl RulesTextRenderer<'_> {
    pub(super) fn render_cipher(
        &self,
        ability: &AbilityDefinition,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        let id = ability.programs.resolution?;
        let program = self.catalog.program(id)?;
        let primary = cipher_program::decode_encoding_prefix(program)?;
        Some(self.render_cipher_primary(ability, id, primary))
    }

    fn render_cipher_primary(
        &self,
        ability: &AbilityDefinition,
        id: crate::ProgramId,
        primary: vizier_rules::Program,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if ability.kind != AbilityKind::Spell {
            return Err(RulesTextErrorKind::InvalidProgramShape("cipher spell"));
        }
        let mut block = if primary.operations == [Operation::Return] {
            self.charge_ability()?;
            RulesTextBlock {
                source: RulesTextBlockSource::Ability(ability.id),
                tokens: Vec::new(),
            }
        } else {
            let mut catalog = self.catalog.clone();
            let index = usize::try_from(id.index())
                .map_err(|_| RulesTextErrorKind::InvalidProgramShape("cipher program"))?;
            *catalog
                .programs
                .get_mut(index)
                .ok_or(RulesTextErrorKind::InvalidProgramShape("cipher program"))? = primary;
            let alternate = RulesTextRenderer {
                catalog: &catalog,
                reminder_policy: self.reminder_policy,
                source: self.source,
                render_budget: std::cell::Cell::new(self.render_budget.get()),
                shared_budget: self.shared_budget,
                token_depth: self.token_depth,
                cantrip_catalog: std::cell::RefCell::new(None),
            };
            let result = alternate.render_ability(ability);
            self.render_budget.set(alternate.render_budget.get());
            let mut rendered = result?;
            rendered.tokens.push(RulesTextToken::Text("\n".to_owned()));
            rendered
        };
        block.tokens.push(RulesTextToken::Text("Cipher".to_owned()));
        if self.reminder_policy == super::ReminderPolicy::Standard {
            block.tokens.push(RulesTextToken::Text(
                " (Then you may exile this spell card encoded on a creature you control. Whenever that creature deals combat damage to a player, its controller may cast a copy of the encoded card without paying its mana cost.)".to_owned(),
            ));
        }
        Ok(block)
    }
}
