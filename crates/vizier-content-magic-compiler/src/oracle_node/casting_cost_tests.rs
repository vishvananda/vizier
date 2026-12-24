//! The non-mana components of alternative and additional casting costs
//! (rules 118.8 and 118.9).

use super::CompilePath;
use crate::gather::Gather as _;
use crate::{
    AdditionalCostExtension as Extension, AdditionalCostSpec as Cost, ManaColor, ManaKind,
    ManaSymbol, PermanentType, TargetSpecPredicate,
};

const MECHANIC: &str = "casting.conditional_alternative_cost";

fn source(type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000c0c5", "name":"Priced Probe",
        "layout":"normal", "mana_cost":"{3}{U}", "type_line":type_line,
        "keywords": text.ends_with("Flying").then_some("Flying").into_iter().gather::<Vec<_>>(),
        "oracle_text":text,
        "power": type_line.contains("Creature").then_some("2"),
        "toughness": type_line.contains("Creature").then_some("2"),
    }))
    .unwrap()
}

/// The components of the alternative cost, or else of the first ability, and
/// the alternative mana symbols. The card must also build and validate.
fn components(type_line: &str, text: &str) -> (Vec<Cost>, Option<Vec<ManaSymbol>>) {
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let alternative = card
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == MECHANIC);
    let ability = alternative.unwrap_or(&card.abilities[0]);
    let found = (
        ability.spec.additional_costs.clone(),
        ability
            .spec
            .activation
            .as_ref()
            .and_then(|activation| activation.mana_cost.as_ref())
            .map(|cost| cost.symbols.clone()),
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    found
}

fn refuses(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source(type_line, text), &rules);
    assert!(
        path != CompilePath::Node || result.is_err(),
        "{text}: {result:?}"
    );
}

fn alternative(cost: &str) -> String {
    format!("You may {cost} rather than pay this spell's mana cost.\nDraw a card.")
}

fn additional(cost: &str) -> String {
    format!("As an additional cost to cast this spell, {cost}.\nDraw two cards.")
}

fn hand(color: ManaColor) -> Extension {
    Extension::ExileCardFromHand {
        color: Some(color),
        mana_value_x: false,
    }
}

#[test]
fn hand_cards_and_life_share_one_alternative_cost() {
    let (costs, mana) = components(
        "Instant",
        &alternative("pay 1 life and exile a blue card from your hand"),
    );
    assert_eq!(mana, Some(vec![ManaSymbol::Generic(0)]));
    assert_eq!(
        costs,
        [
            Cost::PayLife(crate::NumberExpr::Constant(1)),
            Cost::Extension(hand(ManaColor::Blue)),
        ]
    );
    let (costs, _) = components(
        "Instant",
        &alternative("exile two black cards from your hand"),
    );
    assert_eq!(costs, vec![Cost::Extension(hand(ManaColor::Black)); 2]);
    // A filtered discard, and two cards that leave the hand in different
    // ways, are one payment over different cards (rule 601.2h).
    let (costs, _) = components("Instant", &alternative("discard an Island card"));
    assert!(
        matches!(
            costs.as_slice(),
            [Cost::Extension(Extension::DiscardMatching { count: 1, .. })]
        ),
        "{costs:?}"
    );
    let (costs, _) = components(
        "Instant",
        &alternative("exile a blue card from your hand and discard a card"),
    );
    assert_eq!(
        costs,
        [
            Cost::Extension(hand(ManaColor::Blue)),
            Cost::Extension(Extension::DiscardChosenCard),
        ]
    );
    // A card of any color, and a card whose mana value is X, are components
    // too (rules 107.3 and 601.2h).
    for cost in [
        "exile a card from your hand",
        "exile a blue card with mana value X from your hand",
    ] {
        let (costs, _) = components("Instant", &alternative(cost));
        assert_eq!(costs.len(), 1, "{cost}: {costs:?}");
    }
    for cost in [
        "exile three red cards from your hand",
        "exile a blue card from your hand and discard a card at random",
    ] {
        refuses("Instant", &alternative(cost));
    }
    // A random discard is a whole alternative cost (rules 118.9 and 701.9b).
    let (costs, mana) = components("Instant", &alternative("discard a card at random"));
    assert_eq!(mana, Some(vec![ManaSymbol::Generic(0)]));
    assert_eq!(costs, [Cost::Extension(Extension::DiscardRandomCards(1))]);
}

#[test]
fn permanents_pay_an_alternative_cost() {
    let (costs, _) = components("Instant", &alternative("sacrifice two Mountains"));
    assert_eq!(
        costs,
        [Cost::Extension(Extension::SacrificePermanents {
            predicate: TargetSpecPredicate::PermanentSubtypes(vec!["Mountain".into()]),
            count: 2,
        })]
    );
    let (costs, _) = components(
        "Instant",
        &alternative("return two Islands you control to their owner's hand"),
    );
    assert!(
        matches!(
            costs.as_slice(),
            [Cost::Extension(Extension::ReturnPermanentsToHand { .. })]
        ),
        "{costs:?}"
    );
    let (costs, mana) = components(
        "Creature — Djinn",
        "You may pay {3}{U} and tap an untapped artifact you control rather than pay this spell's mana cost.\nFlying",
    );
    assert!(matches!(costs.as_slice(), [Cost::Exhaust(_)]), "{costs:?}");
    assert_eq!(
        mana,
        Some(vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Kind(ManaKind::Blue)
        ])
    );
    // Two sacrifices take two different permanents (rule 701.21a).
    let (costs, _) = components(
        "Instant",
        &alternative("sacrifice a creature and sacrifice a land"),
    );
    assert_eq!(
        costs,
        [
            Cost::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature
            ])),
            Cost::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land
            ])),
        ]
    );
    // No payment keeps one permanent in place and moves another.
    for cost in [
        "sacrifice one or more Mountains",
        "sacrifice a creature and tap an untapped creature you control",
        "pay {X}",
        "pay {1} and {X}",
    ] {
        refuses("Instant", &alternative(cost));
    }
}

#[test]
fn a_condition_stays_with_an_object_cost() {
    let (costs, _) = components(
        "Instant",
        "If you control a Swamp, you may exile a blue card from your hand rather than pay this spell's mana cost.\nDraw a card.",
    );
    assert_eq!(costs, [Cost::Extension(hand(ManaColor::Blue))]);
}

#[test]
fn additional_costs_use_the_same_components() {
    let (costs, mana) = components(
        "Sorcery",
        &additional("pay 2 life and sacrifice a creature"),
    );
    assert_eq!(mana, None);
    assert_eq!(
        costs,
        [
            Cost::PayLife(crate::NumberExpr::Constant(2)),
            Cost::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature
            ])),
        ]
    );
    let (costs, _) = components("Sorcery", &additional("discard a land card"));
    assert_eq!(
        costs,
        [Cost::Extension(Extension::DiscardPermanentsOfType {
            count: 1,
            permanent_type: PermanentType::Land,
        })]
    );
    let (costs, _) = components("Sorcery", &additional("sacrifice two creatures"));
    assert!(
        matches!(
            costs.as_slice(),
            [Cost::Extension(Extension::SacrificePermanents {
                count: 2,
                ..
            })]
        ),
        "{costs:?}"
    );
    for (type_line, text) in [
        (
            "Sorcery",
            additional("tap an untapped creature you control"),
        ),
        (
            "Creature — Soldier",
            "As an additional cost to cast this spell, tap an untapped creature you control."
                .to_owned(),
        ),
    ] {
        let (costs, _) = components(type_line, &text);
        assert!(matches!(costs.as_slice(), [Cost::Exhaust(_)]), "{costs:?}");
    }
    // Parts over different objects are one payment (rule 601.2h).
    let (costs, _) = components(
        "Sorcery",
        &additional("discard a card and discard a land card"),
    );
    assert_eq!(
        costs,
        [
            Cost::Extension(Extension::DiscardChosenCard),
            Cost::Extension(Extension::DiscardPermanentsOfType {
                count: 1,
                permanent_type: PermanentType::Land,
            }),
        ]
    );
    let (costs, _) = components(
        "Sorcery",
        &additional("discard a card and sacrifice a creature"),
    );
    assert!(
        matches!(
            costs.as_slice(),
            [
                Cost::Extension(Extension::DiscardChosenCard),
                Cost::Sacrifice(_),
            ]
        ),
        "{costs:?}"
    );
    let (costs, _) = components(
        "Sorcery",
        &additional("sacrifice a creature and exile a creature card from your graveyard"),
    );
    assert!(
        matches!(
            costs.as_slice(),
            [
                Cost::Sacrifice(_),
                Cost::Extension(Extension::ExileCardsFromYourGraveyard { count: 1, .. }),
            ]
        ),
        "{costs:?}"
    );
    // A tap beside a sacrifice, and life paid twice, have no one payment.
    for cost in [
        "sacrifice a creature and tap an untapped creature you control",
        "sacrifice a creature and pay 2 life and pay 1 life",
    ] {
        refuses("Sorcery", &additional(cost));
    }
}

/// Invigorate: the payer has one opponent gain the life (rule 118.9).
#[test]
fn an_opponent_gaining_life_pays_an_alternative_cost() {
    let (costs, _) = components(
        "Instant",
        "If you control a Forest, rather than pay this spell's mana cost, you may have an opponent gain 3 life.\nTarget creature gets +4/+4 until end of turn.",
    );
    assert!(
        matches!(costs.as_slice(), [Cost::GainLife { .. }]),
        "{costs:?}"
    );
    // One recipient is all that the cost names.
    refuses(
        "Instant",
        "If you control a Forest, rather than pay this spell's mana cost, you may have each other player gain 6 life.\nDestroy all enchantments.",
    );
}

#[test]
fn a_hand_card_can_state_the_x_of_an_alternative_cost() {
    let mut probe = source(
        "Instant \u{2014} Arcane",
        "You may exile a green card with mana value X from your hand rather than pay this spell's mana cost.\nYou gain X life.",
    );
    probe.mana_cost = Some("{X}{G}{G}".to_owned());
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&probe, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability.spec.additional_costs
            == [Cost::Extension(Extension::ExileCardFromHand {
                color: Some(ManaColor::Green),
                mana_value_x: true,
            })]
    }));
}
