use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject};
use super::misc_render::{TokenQuantity, append_token_creation};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, ResolutionNumberExpression,
    ResolutionPaymentCost, ResolutionPaymentOutcome, TriggerPlayer,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.activation_time_source_counter_payment().is_some() {
        return render_activated_source_counter_mana(catalog, face, ability);
    }
    let invalid = || {
        RulesTextErrorKind::InvalidProgramShape(
            "composed source-counter payment and follow-up effect",
        )
    };
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    if matches!(
        payment.cost,
        ResolutionPaymentCost::MoveSelectedPermanents {
            destination: crate::AbilityZone::Hand,
            ..
        }
    ) {
        return return_or_sacrifice(catalog, face, ability);
    }
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(super::trigger_render::trigger_prefix(
        catalog,
        face,
        ability,
        ability.trigger.as_ref().ok_or_else(invalid)?,
    )?);
    let variable = match &payment.cost {
        ResolutionPaymentCost::SourceCounters { counter, amount } => {
            render_counter_cost(&mut output, catalog, face, ability, *counter, amount)?;
            match amount {
                ResolutionNumberExpression::ResolutionVariable { variable } => Some(*variable),
                _ => None,
            }
        }
        ResolutionPaymentCost::MoveSelectedPermanents {
            destination,
            selection,
            quantity_variable,
            exact_source_counter,
            ..
        } => {
            if *destination != crate::AbilityZone::Exile
                || !selection.card_types.is_empty()
                || selection.color.is_some()
                || selection.tapped.is_some()
                || selection.controller.is_some()
                || selection.creator != Some(crate::ResolutionObjectDefinition::Source)
                || selection.object.is_some()
                || exact_source_counter.is_some()
            {
                return Err(invalid());
            }
            output.text(", you may exile any number of tokens created with ");
            output.extend(object_subject(catalog, face, false));
            Some(*quantity_variable)
        }
        _ => return Err(invalid()),
    };
    output.text(". If you do, ");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    if let Ok([player, value]) = decoder.proposal(vizier_rules::ProposalKind::LifeChange) {
        decoder.require_player_parameter(*player)?;
        let amount = decoder.integer(*value)?;
        if amount <= 0 {
            return Err(invalid());
        }
        output.text("you gain ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(amount),
            style: NumberStyle::Digits,
        }));
        output.text(" life.");
    } else if decoder
        .proposal(vizier_rules::ProposalKind::CounterChange)
        .is_ok()
    {
        if !ability.targets.is_empty()
            || ability
                .traits
                .contains(&crate::AbilityTrait::UsesAttachedObject)
        {
            return Err(invalid());
        }
        let (counter, quantity) = decoder.source_counter_quantity(variable)?;
        output.text("put ");
        match quantity {
            ResolutionNumberExpression::ResolutionVariable { .. } => output.text("that many "),
            ResolutionNumberExpression::Constant(1) => output.text("a "),
            ResolutionNumberExpression::Constant(amount) if amount > 0 => {
                output.token(RulesTextToken::Number(NumberToken {
                    expression: NumberExpr::Constant(amount),
                    style: NumberStyle::Word,
                }));
                output.text(" ");
            }
            _ => return Err(invalid()),
        }
        output.token(RulesTextToken::Counter(counter));
        output.text(if quantity == ResolutionNumberExpression::Constant(1) {
            " on "
        } else {
            "s on "
        });
        output.extend(object_subject(catalog, face, false));
        output.text(".");
    } else if let Some(variable) = variable {
        if decoder.create_token_quantity(variable)?
            != (ResolutionNumberExpression::ResolutionVariable { variable })
        {
            return Err(invalid());
        }
        let [token] = ability.token_definitions.as_slice() else {
            return Err(invalid());
        };
        if append_token_creation(
            &mut output,
            catalog,
            face,
            TokenQuantity::Chosen,
            catalog.token(*token).ok_or_else(invalid)?,
            true,
            false,
        )? {
            output.text(".");
        }
    } else {
        return Err(invalid());
    }
    Ok(output.finish())
}

fn render_activated_source_counter_mana(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("activated source-counter mana payment");
    let (counter, variable) = ability
        .activation_time_source_counter_payment()
        .ok_or_else(invalid)?;
    if variable != 0 {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, resource, amount] =
        decoder.unique_action(vizier_rules::ActionKind::AddResource)?
    else {
        return Err(invalid());
    };
    let [parameter_player, variable] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if program.kind != vizier_rules::ProgramKind::Resolution
        || *player != *parameter_player
        || player.value_type != vizier_rules::ValueType::Player
        || variable.value_type != vizier_rules::ValueType::Int
    {
        return Err(invalid());
    }
    let adds_base = match program.operations.as_slice() {
        [
            vizier_rules::Operation::ConstInt { out, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddResource,
                continuation_slot: None,
                item_bound: 1,
                ..
            },
            vizier_rules::Operation::Return,
        ] if *out == *resource && *amount == *variable => false,
        [
            vizier_rules::Operation::ConstInt {
                out: resource_out, ..
            },
            vizier_rules::Operation::ConstInt {
                out: base,
                value: 1,
            },
            vizier_rules::Operation::CheckedAdd { out, left, right },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddResource,
                continuation_slot: None,
                item_bound: 1,
                ..
            },
            vizier_rules::Operation::Return,
        ] if *resource_out == *resource
            && *out == *amount
            && *left == *base
            && *right == *variable =>
        {
            true
        }
        _ => return Err(invalid()),
    };
    let crate::NumberExpr::Constant(resource) = decoder.number(*resource)? else {
        return Err(invalid());
    };
    let kind = match resource {
        0 => crate::ManaKind::White,
        1 => crate::ManaKind::Blue,
        2 => crate::ManaKind::Black,
        3 => crate::ManaKind::Red,
        4 => crate::ManaKind::Green,
        5 => crate::ManaKind::Colorless,
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    output.token(RulesTextToken::TapSymbol);
    output.text(", Remove any number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s from ");
    output.extend(object_subject(catalog, face, false));
    output.text(": Add ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    if adds_base {
        output.text(", then add an additional ");
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    }
    output.text(" for each ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" removed this way.");
    Ok(output.finish())
}

fn render_counter_cost(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    counter: crate::CounterKind,
    amount: &ResolutionNumberExpression,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source-counter payment quantity");
    output.text(", you may remove ");
    match amount {
        ResolutionNumberExpression::Constant(1) => output.text("a "),
        ResolutionNumberExpression::Constant(amount) if *amount > 0 => {
            output.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(*amount),
                style: NumberStyle::Word,
            }));
            output.text(" ");
        }
        ResolutionNumberExpression::ResolutionVariable { variable } => {
            if !ability
                .resolution_number_choice
                .as_ref()
                .is_some_and(|choice| {
                    choice.variable == *variable
                        && choice.minimum == ResolutionNumberExpression::Constant(0)
                        && choice.maximum
                            == ResolutionNumberExpression::SourceCounterCount { counter }
                })
            {
                return Err(invalid());
            }
            output.text("any number of ");
        }
        _ => return Err(invalid()),
    }
    output.token(RulesTextToken::Counter(counter));
    output.text(if *amount == ResolutionNumberExpression::Constant(1) {
        " from "
    } else {
        "s from "
    });
    output.extend(object_subject(catalog, face, false));

    Ok(())
}

fn return_or_sacrifice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use super::token::TermCase;
    use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("return permanents or sacrifice source");
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    let ResolutionPaymentCost::MoveSelectedPermanents {
        mandatory: false,
        destination: crate::AbilityZone::Hand,
        selection,
        quantity_variable: 0,
        minimum,
        maximum,
        exact_source_counter: None,
    } = &payment.cost
    else {
        return Err(invalid());
    };
    if *minimum == 0
        || minimum != maximum
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || selection.tapped == Some(true)
        || selection.color.is_some()
        || selection.creator.is_some()
        || selection.object.is_some()
        || !selection.excluded_keywords.is_empty()
        || !matches!(
            selection.controller,
            None | Some(TriggerPlayer::AbilityController)
        )
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    ProgramDecoder::new(program)?.sacrificed_target()?;
    let mut out = TokenBuilder::default();
    let ctx = append_simple_trigger_prefix(
        &mut out,
        catalog,
        face,
        ability,
        ability.trigger.as_ref().ok_or_else(invalid)?,
    )?;
    match ctx {
        SimpleTriggerContext::SourceEnters => out.text(", sacrifice it unless you return "),
        SimpleTriggerContext::ControllerUpkeep => {
            out.text(", sacrifice ");
            out.extend(object_subject(catalog, face, false));
            out.text(" unless you return ");
        }
        _ => return Err(invalid()),
    }
    let noun = match (
        selection.card_types.as_slice(),
        selection.required_subtypes.as_slice(),
    ) {
        ([ty], []) => RulesTextToken::CardType(*ty, TermCase::Lowercase),
        ([], [ty]) => RulesTextToken::Subtype(*ty, TermCase::Canonical),
        _ => return Err(invalid()),
    };
    let untapped = selection.tapped == Some(false);
    if *minimum == 1 {
        out.text(if untapped {
            "an "
        } else {
            super::fragments::indefinite_article_for_text(&noun.plain_text(catalog)?)
        });
    } else {
        out.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(*minimum)),
            style: NumberStyle::Word,
        }));
        out.text(" ");
    }
    if untapped {
        out.text("untapped ");
    }
    if *minimum == 1 {
        out.token(noun);
    } else if matches!(noun, RulesTextToken::Subtype(..)) {
        super::subtype_plural::append(catalog, &mut out, noun)?;
    } else {
        out.token(noun);
        out.text("s");
    }
    if selection.controller.is_some() {
        out.text(" you control");
    }
    out.text(if *minimum == 1 {
        " to its owner's hand."
    } else {
        " to their owner's hand."
    });
    Ok(out.finish())
}
