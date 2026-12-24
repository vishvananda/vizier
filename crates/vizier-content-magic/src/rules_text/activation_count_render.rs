//! Render the shared activation-count metadata independently of its effect.

use super::{
    fragments::{TokenBuilder, number},
    token::{NumberStyle, RulesTextToken},
};
use crate::{ActivationCondition, ActivationConditionValue, ActivationObjectCount};

pub(super) fn presentation(mechanic: &str) -> Option<(&'static str, &str)> {
    if let Some(body) = mechanic.strip_prefix("threshold.activation.") {
        Some(("Threshold — ", body))
    } else {
        mechanic
            .strip_prefix("metalcraft.activation.")
            .map(|body| ("Metalcraft — ", body))
    }
}

pub(super) fn append(
    output: &mut TokenBuilder,
    catalog: &crate::DefinitionCatalog,
    condition: ActivationCondition,
    once_each_turn: bool,
) -> bool {
    let ActivationConditionValue::ActivatorObjectCount(selector) = condition.value else {
        return false;
    };
    if let ActivationObjectCount::ControlledLandTypes(mask) = selector {
        output.text(" Activate only if you control ");
        for (index, kind) in crate::BasicLandType::ALL
            .into_iter()
            .filter(|kind| mask & kind.runtime_bit() != 0)
            .enumerate()
        {
            if index != 0 {
                output.text(" or ");
            }
            let name = kind.oracle_name();
            output.text(super::fragments::indefinite_article_for_text(name));
            if let Some(id) = catalog.registries.subtypes.id_for(name) {
                output.token(RulesTextToken::Subtype(
                    id,
                    super::token::TermCase::Canonical,
                ));
            } else {
                output.text(name);
            }
        }
    } else if condition.operand == 0 {
        output.text(" Activate only if you control no creatures");
    } else {
        let (verb, noun, suffix) = phrase(selector, condition.operand);
        output.text(" Activate only if ");
        output.text(verb);
        if condition.operand == 1 {
            output.text(super::fragments::indefinite_article_for_text(&noun));
        } else {
            output.token(number(condition.operand, NumberStyle::Word));
            output.text(" or more ");
        }
        output.token(RulesTextToken::Text(noun));
        output.text(suffix);
    }
    output.text(if once_each_turn {
        " and only once each turn."
    } else {
        "."
    });
    true
}

fn phrase(selector: ActivationObjectCount, count: i64) -> (&'static str, String, &'static str) {
    let plural = if count == 1 { "" } else { "s" };
    let noun = match selector {
        ActivationObjectCount::GraveyardCards => {
            let verb = if count == 1 {
                "there is "
            } else {
                "there are "
            };
            return (verb, format!("card{plural}"), " in your graveyard");
        }
        ActivationObjectCount::ControlledCardType(kind) => kind.oracle_name().to_ascii_lowercase(),
        ActivationObjectCount::ControlledSnowPermanents => "snow permanent".to_owned(),
        ActivationObjectCount::ControlledLandTypes(_) => {
            unreachable!("land types have their own articles")
        }
        ActivationObjectCount::ControlledColor(color) => {
            format!("{} permanent", super::color_name(color))
        }
    };
    ("you control ", noun + plural, "")
}
