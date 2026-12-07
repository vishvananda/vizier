//! A permanent spell can have a selected-object casting cost without a spell body.
use oracle_ir_grammar::model::ir;
use vizier_content_text::cardinal::{DecimalSyntax, ENGLISH_CARDINALS};

use crate::{AdditionalCostExtension, AdditionalCostSpec, NumberExpr, TargetSpecPredicate};

pub(super) fn cost(ability: &ir::Ability) -> Option<AdditionalCostSpec> {
    let ir::Ability::Casting(ir::CastingRule::AdditionalCost {
        cost,
        optional: false,
        repetition: ir::CostRepetition::Once,
    }) = ability
    else {
        return None;
    };
    let [
        ir::CostPart::Move {
            selections,
            destination,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    super::super::splice_cost::fixed_move(selections, destination)
}

pub(super) fn mechanic(cost: &AdditionalCostSpec, printed: &str) -> Option<&'static str> {
    let cost_text = super::additional_cost_body(printed.trim_end())?;
    match cost {
        AdditionalCostSpec::Extension(AdditionalCostExtension::ReturnPermanentsToHand {
            predicate: TargetSpecPredicate::Permanent,
            count: NumberExpr::Constant(1),
        }) if cost_text == "return a permanent you control to its owner's hand." => {
            Some("casting.return_permanent")
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::ExileCardsFromYourGraveyard {
            count,
        }) if matches_exile_count(cost_text, *count) => Some("casting.exile_graveyard_cards"),
        _ => None,
    }
}

fn matches_exile_count(printed: &str, count: u16) -> bool {
    if count == 1 {
        return printed == "exile a card from your graveyard.";
    }
    printed
        .strip_prefix("exile ")
        .and_then(|body| body.strip_suffix(" cards from your graveyard."))
        .and_then(|amount| ENGLISH_CARDINALS.parse(amount, DecimalSyntax::Canonical))
        == Some(u32::from(count))
}
