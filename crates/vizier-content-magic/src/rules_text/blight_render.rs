//! Render only the decoded canonical blight program and its actual payment.
use super::fragments::{TokenBuilder, ability_activation_prefix, mana_cost_tokens};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::trigger_render::append_simple_trigger_prefix;
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerPlayer,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("typed blight action");
    let definition = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(crate::decode_blight)
        .ok_or(invalid.clone())?;
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell => {}
        AbilityKind::Activated => output.extend(ability_activation_prefix(catalog, face, ability)?),
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or(invalid.clone())?;
            append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
            output.text(", ");
        }
        AbilityKind::Static => return Err(invalid),
    }
    if let Some(payment) = &ability.resolution_payment {
        let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
            return Err(invalid);
        };
        if payment.payer != TriggerPlayer::AbilityController
            || payment.effect_on != ResolutionPaymentOutcome::Declined
            || payment.preparation_program.is_some()
            || payment.alternate_program.is_some()
            || definition.draw.is_some()
        {
            return Err(invalid);
        }
        output.text("you may pay ");
        output.extend(mana_cost_tokens(catalog, cost)?);
        output.text(". If you don't, ");
    }
    if let Some(count) = definition.draw {
        output.text(if ability.kind == AbilityKind::Triggered {
            "draw "
        } else {
            "Draw "
        });
        if count == 1 {
            output.text("a card");
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(count),
                style: NumberStyle::Word,
            }));
            output.text(" cards");
        }
        output.text(" and ");
    }
    output.text(
        if ability.kind == AbilityKind::Triggered || definition.draw.is_some() {
            "blight "
        } else {
            "Blight "
        },
    );
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(definition.amount)),
        style: NumberStyle::Digits,
    }));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn append_reminder(
    tokens: &mut Vec<RulesTextToken>,
    additional_costs: &[crate::AdditionalCostDefinition],
    include_reminder: bool,
) {
    if !include_reminder {
        return;
    }
    let Some(crate::AdditionalCostDefinition::Blight(amount)) = additional_costs
        .iter()
        .find(|cost| matches!(cost, crate::AdditionalCostDefinition::Blight(_)))
    else {
        return;
    };
    tokens.extend(reminder_tokens(*amount));
}

fn reminder_tokens(amount: u16) -> Vec<RulesTextToken> {
    let number = || {
        RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(amount)),
            style: NumberStyle::Digits,
        })
    };
    let mut tokens = vec![RulesTextToken::Text(" (To blight ".to_owned()), number()];
    if amount == 1 {
        tokens.push(RulesTextToken::Text(
            ", put a -1/-1 counter on a creature you control.)".to_owned(),
        ));
    } else {
        tokens.push(RulesTextToken::Text(", put ".to_owned()));
        tokens.push(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(amount)),
            style: NumberStyle::Word,
        }));
        tokens.push(RulesTextToken::Text(
            " -1/-1 counters on a creature you control.)".to_owned(),
        ));
    }
    tokens
}

#[cfg(test)]
pub(crate) fn assert_additional_cost_reminder_handles_single_plural_and_reminder_policy() {
    for amount in [1, 2] {
        let costs = [crate::AdditionalCostDefinition::Blight(amount)];
        let mut tokens = Vec::new();
        append_reminder(&mut tokens, &costs, true);
        let mut expected = vec![
            RulesTextToken::Text(" (To blight ".to_owned()),
            RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(amount)),
                style: NumberStyle::Digits,
            }),
        ];
        if amount == 1 {
            expected.push(RulesTextToken::Text(
                ", put a -1/-1 counter on a creature you control.)".to_owned(),
            ));
        } else {
            expected.extend([
                RulesTextToken::Text(", put ".to_owned()),
                RulesTextToken::Number(NumberToken {
                    expression: crate::NumberExpr::Constant(2),
                    style: NumberStyle::Word,
                }),
                RulesTextToken::Text(" -1/-1 counters on a creature you control.)".to_owned()),
            ]);
        }
        assert_eq!(tokens, expected);
        tokens.clear();
        append_reminder(&mut tokens, &costs, false);
        assert!(tokens.is_empty());
    }
    let mut tokens = Vec::new();
    append_reminder(
        &mut tokens,
        &[crate::AdditionalCostDefinition::DiscardChosenCard],
        true,
    );
    assert!(tokens.is_empty());
}
