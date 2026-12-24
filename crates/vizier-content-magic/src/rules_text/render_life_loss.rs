use vizier_rules::{Operation, ProposalKind, Register};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::super::token::{
    NumberStyle, NumberToken, PlayerReference, RulesTextBlock, RulesTextBlockSource,
    RulesTextErrorKind, RulesTextToken, TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_life_mechanic(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        Some(match mechanic {
            "life.targeted_numeric" => self.render_life_gain(canonical, ability, true),
            "life.targeted_loss" => self.render_targeted_life_loss(canonical, ability, false),
            "life.targeted_loss_and_controller_gain" => {
                self.render_targeted_life_loss(canonical, ability, true)
            }
            "life.controller_numeric" | "life.gain_controller" => {
                self.render_life_gain(canonical, ability, false)
            }
            "life.gain_additional_cost_object_toughness" => self.render_action(
                canonical,
                ability,
                super::super::numeric_render::render_additional_cost_object_toughness_life_gain,
            ),
            _ => return None,
        })
    }

    pub(super) fn render_targeted_life_loss(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        gains_life: bool,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: render_targeted_life_loss_tokens(self.catalog, face, ability, gains_life)?,
        })
    }
}

pub(in crate::rules_text) fn render_targeted_life_loss_tokens(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    gains_life: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "targeted life-loss resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let (target, amount) = decode_life_loss(&decoder, program, gains_life)?;
    decoder.require_validated_target(target)?;
    let mut output = TokenBuilder::default();
    let term_case = if let Some(trigger) = &ability.trigger {
        if trigger.event == TriggerEventKind::ZoneChange {
            use super::super::trigger_render::{
                SimpleTriggerContext, append_simple_trigger_prefix,
            };

            if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?
                != SimpleTriggerContext::SourceEnters
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source entry trigger",
                ));
            }
            output.text(", ");
        } else if trigger.event != TriggerEventKind::DrawCard
            || trigger.controller_scope != TriggerControllerScope::SourceController
            || trigger.subject != TriggerSubject::Any
            || !trigger.additional_events.is_empty()
            || trigger.object_filter.is_some()
            || trigger.condition_program.is_some()
            || trigger.intervening_condition.is_some()
            || trigger.observation_condition.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller draw trigger",
            ));
        } else {
            output.text("Whenever you draw a card, ");
        }
        TermCase::Lowercase
    } else {
        TermCase::Capitalized
    };
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.token(RulesTextToken::PlayerReference(
        match ability.targets.as_slice() {
            [target] if target.predicate == crate::TargetPredicate::OpponentPlayer => {
                PlayerReference::TargetOpponent
            }
            [target] if target.predicate == crate::TargetPredicate::Player => {
                PlayerReference::TargetPlayer
            }
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one player life-loss target",
                ));
            }
        },
        term_case,
    ));
    output.text(" loses ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount.clone(),
        style: NumberStyle::Digits,
    }));
    output.text(" life");
    if gains_life {
        output.text(" and you gain ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: amount,
            style: NumberStyle::Digits,
        }));
        output.text(" life");
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

/// Render the ordered two-proposal form as one mode, without source text.
pub(in crate::rules_text) fn render_modal_life_loss_and_gain(
    catalog: &crate::DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "targeted life-loss resolution",
        ))?;
    // A mode renderer must not hide a third operation, choice, or branch.
    if !program.operations.iter().all(|operation| {
        matches!(
            operation,
            Operation::ValidateTarget { .. }
                | Operation::ConstInt { .. }
                | Operation::CheckedNegate { .. }
                | Operation::IntegerFunction { .. }
                | Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                }
                | Operation::Return
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "ordered modal life mode",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    let (target, amount) = decode_life_loss(&decoder, program, true)?;
    decoder.require_validated_target(target)?;
    let [target_parameter, controller_parameter, ability_parameter] = program.parameters.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "modal life player parameters",
        ));
    };
    let second_recipient = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            } => inputs.first(),
            _ => None,
        })
        .nth(1);
    if !program.captures.is_empty()
        || *target_parameter != target
        || controller_parameter == target_parameter
        || controller_parameter.value_type != vizier_rules::ValueType::Player
        || ability_parameter.value_type != vizier_rules::ValueType::Ability
        || second_recipient != Some(controller_parameter)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "modal controller life recipient",
        ));
    }
    let player = match ability.targets.as_slice() {
        [target] if target.predicate == crate::TargetPredicate::OpponentPlayer => {
            PlayerReference::TargetOpponent
        }
        [target] if target.predicate == crate::TargetPredicate::Player => {
            PlayerReference::TargetPlayer
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one player life-loss target",
            ));
        }
    };
    let mut output = TokenBuilder::default();
    output.token(RulesTextToken::PlayerReference(
        player,
        TermCase::Capitalized,
    ));
    output.text(" loses ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount.clone(),
        style: NumberStyle::Digits,
    }));
    output.text(" life and you gain ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    Ok(output.finish())
}

fn decode_life_loss(
    decoder: &ProgramDecoder<'_>,
    program: &vizier_rules::Program,
    gains_life: bool,
) -> Result<(Register, NumberExpr), RulesTextErrorKind> {
    let operations = &program.operations;
    let target = operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            } => Some(*target),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "validated player target for life loss",
        ))?;
    let (negative, positive) = operations
        .iter()
        .find_map(|operation| match operation {
            Operation::CheckedNegate { out, input } => Some((*out, *input)),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "negated life-loss amount",
        ))?;
    let proposals = operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            } => Some(inputs.as_slice()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let expected = if gains_life { 2 } else { 1 };
    if proposals.len() != expected || proposals[0] != [target, negative] {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "ordered targeted life-loss proposal",
        ));
    }
    if gains_life {
        let [controller, gain] = proposals[1] else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller life-gain proposal",
            ));
        };
        decoder.require_player_parameter(*controller)?;
        if *gain != positive {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "equal life-loss and gain amounts",
            ));
        }
    }
    Ok((target, decoder.number(positive)?))
}
