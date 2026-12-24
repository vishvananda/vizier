use vizier_content_magic::TargetObjectDomain;
use vizier_rules::ObjectPredicate;

use crate::oracle_node::{
    CompilePath, NodeAbility,
    tests::{audit, probe_source},
};
use crate::{
    AdditionalCostExtension as Extension, AdditionalCostSpec as Cost, TargetSpecPredicate,
    TargetSpecPredicateInput as Input,
};

fn tap(text: &str) -> (u16, TargetSpecPredicate) {
    let rows = audit("Creature — Human", text);
    let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
        panic!("{text}: {:?}", rows[0].refusals)
    };
    match ability.activation.additional_costs.as_slice() {
        [Cost::Exhaust(predicate)] => (1, predicate.clone()),
        [Cost::Extension(Extension::TapPermanentCount { count, predicate })] => {
            (*count, predicate.clone())
        }
        costs => panic!("{text}: {costs:?}"),
    }
}

fn matching(text: &str) -> (u16, ObjectPredicate, Vec<Input>) {
    let (count, predicate) = tap(text);
    let TargetSpecPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate,
        inputs,
    } = predicate
    else {
        panic!("{text}: {predicate:?}")
    };
    (count, predicate, inputs)
}

fn members(predicate: &ObjectPredicate) -> &[ObjectPredicate] {
    let ObjectPredicate::All(members) = predicate else {
        panic!("conjunction: {predicate:?}")
    };
    members
}

#[test]
fn another_excludes_the_source_by_identity() {
    for (text, expected) in [
        (
            "Tap another untapped creature you control: You gain 1 life.",
            1,
        ),
        (
            "Tap two other untapped creatures you control: You gain 1 life.",
            2,
        ),
    ] {
        let (count, predicate, inputs) = matching(text);
        assert_eq!(count, expected, "{text}");
        assert_eq!(inputs, [Input::Source], "{text}");
        let members = members(&predicate);
        assert!(members.contains(&ObjectPredicate::Not(Box::new(
            ObjectPredicate::SameObject(0)
        ))));
        assert!(
            members
                .iter()
                .any(|member| matches!(member, ObjectPredicate::CardTypes(_)))
        );
    }
}

#[test]
fn pools_without_a_fixed_field_use_the_shared_predicate() {
    let (count, predicate, inputs) =
        matching("Tap three untapped tokens you control: You gain 1 life.");
    assert_eq!((count, predicate), (3, ObjectPredicate::Token));
    assert!(inputs.is_empty());

    let (count, predicate, _) =
        matching("Tap two untapped artifacts and/or creatures you control: You gain 1 life.");
    assert_eq!(count, 2);
    assert!(
        matches!(predicate, ObjectPredicate::CardTypes(mask) if mask.count_ones() == 2),
        "{predicate:?}"
    );

    let (count, predicate, _) =
        matching("Tap an untapped legendary creature you control: You gain 1 life.");
    assert_eq!(count, 1);
    assert!(
        members(&predicate)
            .iter()
            .any(|member| matches!(member, ObjectPredicate::Supertype(_)))
    );

    let (count, _, inputs) = matching("Tap another untapped Rogue you control: You gain 1 life.");
    assert_eq!(count, 1);
    assert_eq!(inputs.len(), 2);
    assert!(inputs.contains(&Input::Source));
    assert!(inputs.contains(&Input::Subtype("Rogue".into())));
}

#[test]
fn forms_with_a_fixed_field_keep_it() {
    for (text, expected) in [
        ("Tap an untapped creature you control: You gain 1 life.", 1),
        (
            "Tap two untapped artifacts you control: You gain 1 life.",
            2,
        ),
    ] {
        let (count, predicate) = tap(text);
        assert_eq!(count, expected, "{text}");
        assert!(
            matches!(
                predicate,
                TargetSpecPredicate::PermanentCharacteristics { .. }
            ),
            "{text}: {predicate:?}"
        );
    }
}

#[test]
fn a_tap_count_that_the_payer_fixes_is_counted() {
    let chosen = vizier_content_magic::CostAmount::Chosen {
        least: 0,
        most: None,
    };
    let announced = vizier_content_magic::CostAmount::ChosenX;
    for (text, expected) in [
        (
            "Tap any number of untapped creatures you control: You gain 1 life.",
            chosen,
        ),
        // One X is announced for the mana cost and for the count (rules
        // 107.3a and 601.2b).
        (
            "{X}, {T}, Tap X untapped artifacts you control: You gain 1 life.",
            announced,
        ),
        (
            "{T}, Tap X untapped artifacts you control: You gain 1 life.",
            announced,
        ),
    ] {
        let rows = audit("Creature — Human", text);
        let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
            panic!("{text}: {:?}", rows[0].refusals)
        };
        let [
            Cost::Extension(Extension::Counted {
                each,
                amount,
                reduces: 0,
            }),
        ] = ability.activation.additional_costs.as_slice()
        else {
            panic!("{text}: {:?}", ability.activation.additional_costs)
        };
        assert_eq!(*amount, expected, "{text}");
        assert!(
            matches!(
                each.as_ref(),
                Cost::Extension(Extension::TapPermanentCount { count: 1, .. })
            ),
            "{text}: {each:?}"
        );
    }
}

#[test]
fn inexact_tap_costs_are_refused() {
    for text in [
        // The engine asks for no number as a mana ability is activated.
        "Tap X untapped creatures you control: Add {C}.",
        "Tap an untapped creature an opponent controls: You gain 1 life.",
        "{T}, Untap a tapped creature you control: You gain 1 life.",
    ] {
        let rows = audit("Creature — Human", text);
        assert!(rows[0].lowered.is_none(), "{text}");
        assert!(!rows[0].refusals.is_empty(), "{text}");
    }
}

#[test]
fn a_shared_tap_predicate_passes_the_catalog_and_renders() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = probe_source(
        "Artifact",
        "Tap two other untapped Halflings you control: You gain 1 life.",
    );
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(&source, &ruleset);
    let card = card.expect("compiles");
    assert_eq!(path, CompilePath::Node);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
}
