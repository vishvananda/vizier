//! A sacrifice offered as a trigger resolves selects with the shared object
//! predicate (rules 118.12, 608.2d, 701.21a).

use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::ObjectPredicate;

fn source(oracle_text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f102",
        "name": "Sacrifice Probe",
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

/// The selection and count of the one optional payment, after the catalog
/// admits it.
fn selection(text: &str) -> (crate::ability_spec::ResolutionPermanentSelectionSpec, u16) {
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
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        destination: crate::AbilityZone::Graveyard,
        selection,
        mandatory: false,
        minimum,
        maximum,
        ..
    } = payment.cost
    else {
        panic!("{text}: one optional sacrifice")
    };
    assert_eq!(minimum, maximum);
    assert_eq!(
        selection.controller,
        Some(crate::TriggerPlayer::AbilityController)
    );
    (selection, minimum)
}

fn excludes_source(predicate: &ObjectPredicate) -> bool {
    let mut found = false;
    predicate.visit(&mut |node| {
        if let ObjectPredicate::Not(inner) = node {
            found |= matches!(inner.as_ref(), ObjectPredicate::SameObject(_));
        }
    });
    found
}

#[test]
fn another_is_the_source_identity_of_the_object_predicate() {
    for text in [
        "Whenever this creature attacks, you may sacrifice another creature. If you do, draw a card.",
        "Whenever this creature attacks, you may sacrifice another creature or artifact. If you do, draw a card.",
        "Whenever this creature attacks, you may sacrifice another permanent. If you do, draw a card.",
        "Whenever this creature attacks, you may sacrifice another land. If you do, draw a card.",
    ] {
        let (selection, count) = selection(text);
        assert_eq!(count, 1, "{text}");
        assert!(selection.permanent_types.is_empty(), "{text}");
        let object = selection.object.expect("object predicate");
        assert!(excludes_source(&object.predicate), "{text}");
        assert!(
            object
                .inputs
                .contains(&crate::TargetSpecPredicateInput::Source),
            "{text}"
        );
    }
}

#[test]
fn a_token_subtype_uses_the_object_predicate() {
    let (selection, _) = selection(
        "Whenever this creature attacks, you may sacrifice a Blood token. If you do, draw a card.",
    );
    let object = selection.object.expect("object predicate");
    assert!(
        object
            .inputs
            .contains(&crate::TargetSpecPredicateInput::Subtype(
                "Blood".to_owned()
            ))
    );
    assert!(!excludes_source(&object.predicate));
}

#[test]
fn one_type_keeps_the_typed_field() {
    let (selection, count) = selection(
        "Whenever this creature attacks, you may sacrifice a creature. If you do, draw a card.",
    );
    assert_eq!(count, 1);
    assert_eq!(selection.permanent_types, [crate::PermanentType::Creature]);
    assert!(selection.object.is_none());
}

#[test]
fn unrepresented_sacrifices_stay_refused() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Whenever this creature attacks, you may sacrifice any number of other creatures. If you do, draw a card.",
        "Whenever this creature attacks, you may sacrifice X creatures. If you do, draw a card.",
    ] {
        let (_, result) = grammar.compile_with_path(&source(text), &rules);
        assert!(result.is_err(), "{text}");
    }
    let text = "Whenever this creature attacks, defending player may sacrifice another creature. If they do, draw a card.";
    let (_, result) = grammar.compile_with_path(&source(text), &rules);
    assert!(result.is_ok(), "{result:?}");
}
