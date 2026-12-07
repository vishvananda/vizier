use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::super::token::{
    NumberStyle, NumberToken, PlayerReference, RulesTextBlock, RulesTextBlockSource,
    RulesTextErrorKind, RulesTextToken, TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_life_gain_then_draw(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "life gain followed by draw resolution",
            ))?;
        if !matches!(
            program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "life gain followed by draw resolution",
            ));
        }
        let decoder = ProgramDecoder::new(program)?;
        let [
            Operation::ConstInt {
                out: life_amount_register,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: life_inputs,
            },
            Operation::ConstInt {
                out: draw_count_register,
                value: draw_count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: draw_inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordered life-change then draw proposals",
            ));
        };
        let [player, life_value] = life_inputs.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "life-change player and amount",
            ));
        };
        let [draw_player, draw_value] = draw_inputs.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "draw player and count",
            ));
        };
        let [player_parameter, _ability_parameter] = program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller life-gain parameters",
            ));
        };
        if player.value_type != ValueType::Player
            || player != draw_player
            || player != player_parameter
            || life_value != life_amount_register
            || draw_value != draw_count_register
            || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(draw_count)
            || (program.kind == ProgramKind::Resolution && *draw_count != 1)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordered life-change then draw proposals",
            ));
        }
        let mut output = TokenBuilder::default();
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(self.catalog, face, ability)?);
        }
        let term_case = if let Some(trigger) = &ability.trigger {
            use super::super::trigger_render::{
                SimpleTriggerContext, append_simple_trigger_prefix,
            };

            if append_simple_trigger_prefix(&mut output, self.catalog, face, ability, trigger)?
                != SimpleTriggerContext::SourceEnters
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source entry trigger",
                ));
            }
            output.text(", ");
            TermCase::Lowercase
        } else {
            TermCase::Capitalized
        };
        output.token(RulesTextToken::PlayerReference(
            PlayerReference::You,
            term_case,
        ));
        output.text(" gain ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: decoder.number(*life_amount_register)?,
            style: NumberStyle::Digits,
        }));
        if let Some(activation) = ability.activation.as_ref() {
            output.text(" life and draw a card.");
            output.extend(activation_suffix(self.catalog, face, activation));
        } else if ability.trigger.is_some() {
            output.text(" life and draw ");
            if *draw_count == 1 {
                output.text("a card.");
            } else {
                output.token(RulesTextToken::Number(NumberToken {
                    expression: decoder.number(*draw_count_register)?,
                    style: NumberStyle::Word,
                }));
                output.text(" cards.");
            }
        } else {
            output.text(" life.\nDraw a card.");
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: output.finish(),
        })
    }
}
