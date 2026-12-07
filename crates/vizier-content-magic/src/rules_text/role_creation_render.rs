//! Decode composed creation from its typed envelope, cardinality and action.
use super::super::{
    decode::ProgramDecoder,
    fragments::{
        TokenBuilder, ability_activation_prefix, activation_suffix, mana_cost_tokens, target_phrase,
    },
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    TargetPredicate,
};
use vizier_rules::{
    ActionKind, IterationAuthority, Operation, ProposalKind, SelectorKind, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("composed attached token creation");
    let program = super::super::misc_render::resolution_program(catalog, ability)?;
    let [token] = ability.token_definitions.as_slice() else {
        return Err(error);
    };
    let token = catalog.token(*token).ok_or(error.clone())?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if trigger.event == crate::TriggerEventKind::SpellCast {
            super::super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
        } else {
            super::super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
        }
        output.text(", ");
    } else if ability.kind == AbilityKind::Activated {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(payment) = &ability.resolution_payment {
        let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
            return Err(error);
        };
        if payment.payer != crate::TriggerPlayer::AbilityController
            || payment.effect_on != crate::ResolutionPaymentOutcome::Paid
        {
            return Err(error);
        }
        output.text("you may pay ");
        output.extend(mana_cost_tokens(catalog, cost)?);
        output.text(". If you do, ");
    }
    let (draw, operations) = match program.operations.as_slice() {
        [
            Operation::ConstInt { out, value: 1 },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs,
            },
            rest @ ..,
        ] if inputs.len() == 2
            && inputs[1] == *out
            && inputs[0].value_type == ValueType::Player =>
        {
            (true, rest)
        }
        operations => (false, operations),
    };
    if draw {
        output.text("Draw a card. ");
    }
    output.text(if ability.kind == AbilityKind::Triggered && !draw {
        "create a "
    } else {
        "Create a "
    });
    output.token(RulesTextToken::LiteralCardName(token.name));
    output.text(" Role token attached to ");
    match ability.targets.as_slice() {
        [] if ability.kind == AbilityKind::Triggered => {
            let decoder = ProgramDecoder::new(program)?;
            decoder.unique_action(ActionKind::TokenCreationAttached)?;
            output.text("it");
        }
        [target] => {
            let [
                Operation::Select {
                    out,
                    selector: SelectorKind::LegalTargets,
                    inputs,
                    maximum: 1,
                },
                Operation::ForEach {
                    collection,
                    item,
                    maximum: 1,
                    authority: IterationAuthority::FiniteCollection,
                    operations,
                },
                Operation::Return,
            ] = operations
            else {
                return Err(error);
            };
            let [
                Operation::ApplyAction {
                    kind: ActionKind::TokenCreationAttached,
                    inputs: action,
                    continuation_slot: None,
                    item_bound: 1,
                },
            ] = operations.as_slice()
            else {
                return Err(error);
            };
            if *out != *collection
                || inputs.len() != 1
                || inputs[0].value_type != ValueType::Ability
                || action.len() != 3
                || action[0] != *item
                || action[1].value_type != ValueType::Definition
                || action[2].value_type != ValueType::Player
                || target.maximum != 1
                || target.minimum > 1
            {
                return Err(error);
            }
            if target.minimum == 0 {
                output.text("up to one ");
            }
            let mut target = target.clone();
            if let TargetPredicate::PermanentCharacteristics { exclude_source, .. } =
                &mut target.predicate
                && *exclude_source
            {
                output.text("other ");
                *exclude_source = false;
            }
            output.text("target ");
            output.extend(target_phrase(catalog, &target)?);
        }
        _ => return Err(error),
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
