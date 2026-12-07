//! Render the verified named-conjure edge and its typed trigger event.

use super::super::fragments::{TokenBuilder, source_subject};
use super::super::token::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::RulesTextRenderer;
use crate::named_conjure::{PublicTrigger, public_trigger};
use crate::{AbilityDefinition, CardDefId};

impl RulesTextRenderer<'_> {
    pub(super) fn render_named_conjure(
        &self,
        ability: &AbilityDefinition,
        definition: CardDefId,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        use RulesTextErrorKind::InvalidProgramShape as Invalid;
        if !crate::named_conjure::valid_binding(self.catalog, ability) {
            return Err(Invalid("verified named Conjure"));
        }
        let source = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let trigger = public_trigger(ability).ok_or(Invalid("public Conjure trigger"))?;
        let target = self
            .catalog
            .card(definition)
            .ok_or(Invalid("named Conjure definition"))?;
        let mut output = TokenBuilder::default();
        match trigger {
            PublicTrigger::Entry => {
                output.text("When ");
                output.extend(source_subject(self.catalog, source, ability, false));
                output.text(" enters, ");
            }
            PublicTrigger::EntryOrAttack => {
                output.text("When ");
                output.token(RulesTextToken::CardName(source.name));
                output.text(" enters the battlefield or attacks, ");
            }
            PublicTrigger::ControllerUpkeep => output.text("At the beginning of your upkeep, "),
            PublicTrigger::CombatDamageToPlayer => {
                output.text("Whenever ");
                output.extend(source_subject(self.catalog, source, ability, false));
                output.text(" deals combat damage to a player, ");
            }
        }
        output.text("conjure a card named ");
        output.token(RulesTextToken::LiteralCardName(target.name));
        output.text(" into your hand.");
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(ability.id),
            tokens: output.finish(),
        })
    }
}
