//! The text of an offered alternative cost. The filter of the spells has no
//! words of its own here: the text names the price and its limits.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::RulesTextToken;

pub(super) fn render(offer: crate::SpellCostOffer<'_>) -> Vec<RulesTextToken> {
    let [generic, white, blue, black, red, green, colorless] = offer.mana;
    let mut price = match offer.by_value {
        crate::OfferedByValue::Nothing if generic > 0 || offer.mana == [0; 7] => {
            format!("{{{generic}}}")
        }
        crate::OfferedByValue::Nothing => String::new(),
        crate::OfferedByValue::GenericMana => "{X}, where X is its mana value,".to_owned(),
        crate::OfferedByValue::Life => "life equal to its mana value".to_owned(),
    };
    for (symbol, count) in [
        ("{W}", white),
        ("{U}", blue),
        ("{B}", black),
        ("{R}", red),
        ("{G}", green),
        ("{C}", colorless),
    ] {
        for _ in 0..count {
            price.push_str(symbol);
        }
    }
    let limit = match (offer.once_each_turn, offer.own_turn) {
        (false, false) => "",
        (true, false) => "Once each turn, ",
        (false, true) => "During your turn, ",
        (true, true) => "Once during each of your turns, ",
    };
    let spells = if offer.predicate.is_some() {
        "a spell of this kind"
    } else {
        "a spell"
    };
    let from = match offer.from {
        crate::OfferedFrom::Any => "",
        crate::OfferedFrom::Hand => " from your hand",
        crate::OfferedFrom::Exile => " from exile",
    };
    vec![RulesTextToken::Text(format!(
        "{limit}you may pay {price} rather than pay the mana cost for {spells} you cast{from}."
    ))]
}

pub(super) fn keyword(
    class: crate::ActivationClass,
    activations: crate::OfferedActivations,
) -> Vec<RulesTextToken> {
    let class = match class {
        crate::ActivationClass::Equip => "equip",
        crate::ActivationClass::Cycling => "cycling",
        crate::ActivationClass::PowerUp => "power-up",
        crate::ActivationClass::Any
        | crate::ActivationClass::Nonmana
        | crate::ActivationClass::Boast
        | crate::ActivationClass::Exhaust
        | crate::ActivationClass::Loyalty
        | crate::ActivationClass::Ninjutsu
        | crate::ActivationClass::Unlock
        | crate::ActivationClass::Plot => "activation",
    };
    let which = match activations {
        crate::OfferedActivations::Each => "costs",
        crate::OfferedActivations::First => "cost of the first one that you activate each turn",
    };
    vec![RulesTextToken::Text(format!(
        "You may pay {{0}} rather than pay {class} {which}."
    ))]
}
