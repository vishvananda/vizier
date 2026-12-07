//! Render the creating edge using the same verified ability as the marker.

use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};

use super::super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::super::token::{
    NumberStyle, NumberToken, PlayerReference, RulesTextBlock, RulesTextBlockSource,
    RulesTextErrorKind, RulesTextToken, TermCase,
};
use super::RulesTextRenderer;
use crate::{
    AbilityDefinition, CardDefId, NumberExpr, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_emblem_creation(
        &self,
        ability: &AbilityDefinition,
        definition: CardDefId,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        use RulesTextErrorKind::InvalidProgramShape as Invalid;
        let template = crate::emblem_ability_face(self.catalog, definition)
            .ok_or(Invalid("verified emblem template"))?;
        let [nested] = template.abilities.as_slice() else {
            return Err(Invalid("one embedded emblem ability"));
        };
        let nested = self
            .catalog
            .ability(*nested)
            .ok_or(Invalid("embedded emblem ability"))?;
        let [target] = ability.targets.as_slice() else {
            return Err(Invalid("one emblem recipient"));
        };
        let source = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let activation = ability
            .activation
            .as_ref()
            .ok_or(Invalid("emblem activation"))?;
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(Invalid("create emblem resolution"))?;
        let [player, controller, caller] = program.parameters.as_slice() else {
            return Err(Invalid("create emblem parameters"));
        };
        if player.value_type != ValueType::Player
            || controller.value_type != ValueType::Player
            || caller.value_type != ValueType::Ability
            || target.predicate != TargetPredicate::OpponentPlayer
            || target.minimum != 1
            || target.maximum != 1
            || !matches!(program.operations.as_slice(), [
                Operation::ValidateTarget { target, target_spec: 1 },
                Operation::ApplyAction {
                    kind: ActionKind::EmblemCreation, inputs, continuation_slot: None, item_bound: 1,
                },
                Operation::Return,
            ] if target == player && inputs.as_slice() == [*player, *caller])
        {
            return Err(Invalid("validated target opponent creates emblem"));
        }
        let mut output = TokenBuilder::default();
        output.extend(ability_activation_prefix(self.catalog, source, ability)?);
        output.token(RulesTextToken::PlayerReference(
            PlayerReference::TargetOpponent,
            TermCase::Capitalized,
        ));
        output.text(" gets an emblem with \"");
        output.extend(self.render_ability(nested)?.tokens);
        output.text("\"");
        output.extend(activation_suffix(self.catalog, source, activation));
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(ability.id),
            tokens: output.finish(),
        })
    }

    pub(super) fn render_any_draw_life_loss(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        use RulesTextErrorKind::InvalidProgramShape as Invalid;
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(Invalid("draw life-loss trigger"))?;
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(Invalid("draw life-loss resolution"))?;
        let [controller] = program.parameters.as_slice() else {
            return Err(Invalid("emblem controller"));
        };
        let [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(Invalid("fixed controller life loss"));
        };
        if trigger.event != TriggerEventKind::DrawCard
            || trigger.controller_scope != TriggerControllerScope::Any
            || trigger.subject != TriggerSubject::Any
            || trigger.step.is_some()
            || !trigger.additional_events.is_empty()
            || !trigger.captures.is_empty()
            || trigger.object_filter.is_some()
            || trigger.condition_program.is_some()
            || trigger.observation_condition.is_some()
            || trigger.intervening_condition.is_some()
            || controller.value_type != ValueType::Player
            || inputs.as_slice() != [*controller, *out]
        {
            return Err(Invalid(
                "any player draws and the emblem controller loses life",
            ));
        }
        let amount = value
            .checked_neg()
            .filter(|amount| *amount > 0)
            .ok_or(Invalid("positive life loss"))?;
        let mut output = TokenBuilder::default();
        output.text("Whenever a player draws a card, you lose ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(amount),
            style: NumberStyle::Digits,
        }));
        output.text(" life.");
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(ability.id),
            tokens: output.finish(),
        })
    }
}
