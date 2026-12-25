//! A payment that moves a fixed number of cards, chosen as a trigger
//! resolves (rules 118.12, 603.3d and 608.2d).

use crate::{AbilityZone, CardSource, OracleGrammarCompiler, TargetOwnerRelation, default_ruleset};

fn source(oracle_text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f103",
        "name": "Payment Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Creature — Orc",
        "oracle_text": oracle_text,
        "keywords": [],
        "power": "1",
        "toughness": "1",
    }))
    .expect("card source")
}

struct Accepted {
    zone: AbilityZone,
    owner: TargetOwnerRelation,
    object: Option<crate::ability_spec::SelectionPredicateSpec>,
    count: u16,
    destination: AbilityZone,
}

/// The one optional payment, after the catalog admits it.
fn accepted(text: &str) -> Accepted {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let payment = card.abilities[0]
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .clone()
        .unwrap();
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let crate::ResolutionPaymentCostSpec::MoveSelectedCards {
        zone,
        owner,
        object,
        count,
        destination,
    } = payment.cost
    else {
        panic!("{text}: one card payment")
    };
    Accepted {
        zone,
        owner,
        object,
        count,
        destination,
    }
}

#[test]
fn a_graveyard_exile_keeps_its_predicate_and_count() {
    let paid = accepted(
        "When this creature enters, you may exile a creature card from your graveyard. If you do, draw a card.",
    );
    assert_eq!(paid.zone, AbilityZone::Graveyard);
    assert_eq!(paid.owner, TargetOwnerRelation::SourceController);
    assert_eq!(paid.destination, AbilityZone::Exile);
    assert_eq!(paid.count, 1);
    assert!(paid.object.is_some());

    let paid = accepted(
        "Whenever this creature attacks, you may exile two cards from your graveyard. If you do, draw a card.",
    );
    assert_eq!(paid.count, 2);
    assert!(paid.object.is_none());
}

#[test]
fn a_hand_exile_names_the_hand_and_its_subtypes() {
    let paid = accepted(
        "When this creature enters, you may exile a Merfolk card or a land card from your hand. If you do, draw a card.",
    );
    assert_eq!(paid.zone, AbilityZone::Hand);
    assert_eq!(paid.destination, AbilityZone::Exile);
    let object = paid.object.expect("object predicate");
    assert!(
        object
            .inputs
            .contains(&crate::TargetSpecPredicateInput::Subtype(
                "Merfolk".to_owned()
            ))
    );
}

#[test]
fn an_opponent_owned_exiled_card_returns_to_its_owner() {
    for (text, count) in [
        (
            "When this creature enters, you may put a card an opponent owns from exile into that player's graveyard. If you do, draw a card.",
            1,
        ),
        (
            "When this creature enters, you may put two cards your opponents own from exile into their owners' graveyards. If you do, draw a card.",
            2,
        ),
    ] {
        let paid = accepted(text);
        assert_eq!(paid.zone, AbilityZone::Exile, "{text}");
        assert_eq!(
            paid.owner,
            TargetOwnerRelation::OpponentOfSourceController,
            "{text}"
        );
        assert_eq!(paid.destination, AbilityZone::Graveyard, "{text}");
        assert_eq!(paid.count, count, "{text}");
        assert!(paid.object.is_none(), "{text}");
    }
}

#[test]
fn the_effect_can_target_before_the_payment() {
    let paid = accepted(
        "When this creature enters, you may exile a creature card from your graveyard. If you do, exile target artifact or enchantment an opponent controls.",
    );
    assert_eq!(paid.count, 1);
}

#[test]
fn a_graveyard_exile_keeps_a_mana_value_bound() {
    let paid = accepted(
        "Whenever this creature attacks, you may exile a creature card with mana value 3 or less from your graveyard. If you do, draw a card.",
    );
    assert_eq!(paid.zone, AbilityZone::Graveyard);
    assert_eq!(paid.destination, AbilityZone::Exile);
    let object = paid.object.expect("card predicate");
    assert!(format!("{:?}", object.predicate).contains("ManaValue"));
}

#[test]
fn a_payment_can_take_any_graveyard_and_can_follow_an_instruction() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Whenever this creature attacks, you may exile a creature card from a graveyard. If you do, draw a card.",
        "Whenever this creature attacks, draw a card. You may exile a card from your graveyard. If you do, draw a card.",
        "Whenever this creature attacks, you may exile a card from your graveyard. When you do, draw a card.",
    ] {
        let (_, result) = grammar.compile_with_path(&source(text), &rules);
        assert!(result.is_ok(), "{text}: {result:?}");
    }
}

#[test]
fn unrepresented_card_payments_stay_refused() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Whenever this creature attacks, you may exile all cards from your graveyard. If you do, draw a card.",
        "Whenever this creature attacks, you may exile any number of cards from your graveyard. If you do, draw a card.",
        "Whenever this creature attacks, you may exile X cards from your graveyard. If you do, draw a card.",
        "Whenever this creature attacks, defending player may exile a card from their graveyard. If they do, draw a card.",
    ] {
        let (_, result) = grammar.compile_with_path(&source(text), &rules);
        assert!(result.is_err(), "{text}");
    }
}
