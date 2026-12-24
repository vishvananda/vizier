//! Looks at a top window whose size the program computes.

use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind};

use super::CompilePath;
use super::tests::probe_source;

fn compile(kind: &str, cost: &str, text: &str) -> Option<crate::CompiledCard> {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = probe_source(kind, text);
    source.mana_cost = Some(cost.into());
    if kind == "Creature" {
        source.power = Some("1".into());
        source.toughness = Some("1".into());
    }
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = result.ok()?;
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    Some(card)
}

fn reads_library_size(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::RegionObjectCount,
                ..
            }
        )
    })
}

#[test]
fn a_computed_window_keeps_each_instruction_of_the_fixed_form() {
    for (kind, cost, text) in [
        (
            "Sorcery",
            "{1}",
            "Look at the top X cards of your library, where X is the number of artifacts you control. Put one of those cards into your hand and the rest on the bottom of your library in any order.",
        ),
        (
            "Sorcery",
            "{1}",
            "Look at the top X cards of your library, where X is the number of lands you control. Put one of those cards into your hand and the rest on the bottom of your library in a random order.",
        ),
        (
            "Creature",
            "{1}",
            "When this creature enters, look at the top X cards of your library, where X is the number of creatures you control. Put one of those cards into your hand and the rest into your graveyard.",
        ),
        (
            "Sorcery",
            "{X}{U}",
            "Look at the top X cards of your library. Put up to two of them into your hand and the rest on the bottom of your library in a random order.",
        ),
    ] {
        let card = compile(kind, cost, text).unwrap_or_else(|| panic!("{text}"));
        let program = &card.abilities[0].program;
        assert!(reads_library_size(&program.operations), "{text}");
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                Operation::Select {
                    selector: vizier_rules::SelectorKind::TopObjectsInRegion,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    ..
                }
            )),
            "{text}"
        );
        // The one-card procedure needs a constant window.
        assert!(
            vizier_content_magic::inspected_library_hand::decode(program).is_none(),
            "{text}"
        );
    }
}

#[test]
fn an_ordered_remainder_of_a_computed_window_decodes() {
    let card = compile(
        "Sorcery",
        "{1}",
        "Look at the top X cards of your library, where X is the number of artifacts you control. Put one of those cards into your hand and the rest on the bottom of your library in any order.",
    )
    .expect("compiles");
    let order = vizier_content_magic::bound_library_remainder::decode(&card.abilities[0].program)
        .expect("resumable order");
    assert!(order.selection.computed.is_some());
    assert_eq!(order.maximum, MAXIMUM_BOUNDED_ITEMS);
    assert_eq!(order.selection.maximum, 1);
}

/// A card that stays on top is ordered by the same owner when the chosen
/// card goes to the graveyard, so one remaining card asks nothing.
#[test]
fn a_remainder_on_top_after_a_graveyard_choice_decodes() {
    use vizier_content_magic::bound_library_remainder::{OrderedDestination, decode};

    let card = compile(
        "Sorcery",
        "{1}",
        "Look at the top two cards of your library. Put one of them into your graveyard.",
    )
    .expect("compiles");
    let order = decode(&card.abilities[0].program).expect("resumable order");
    assert_eq!(order.maximum, 2);
    assert_eq!(
        order.destination,
        OrderedDestination::Library { bottom: false }
    );
}

#[test]
fn a_computed_window_can_return_to_the_top_in_a_chosen_order() {
    let card = compile(
        "Artifact",
        "{1}",
        "{T}: Look at the top X cards of your library, where X is the number of artifacts you control, then put them back in any order.",
    )
    .expect("compiles");
    assert_eq!(
        vizier_content_magic::inspected_top_reorder::decode(&card.abilities[0].program),
        Some((None, false))
    );
}

#[test]
fn a_constant_window_reads_no_library_size() {
    let card = compile(
        "Creature",
        "{1}",
        "When this creature enters, look at the top three cards of your library. Put one of them into your hand and the rest into your graveyard.",
    )
    .expect("compiles");
    assert!(!reads_library_size(&card.abilities[0].program.operations));
}

/// The amount of damage is a captured number of the trigger, so the window
/// that it sets is the same after a decision.
#[test]
fn a_damage_amount_sets_the_window_of_a_look() {
    let card = compile(
        "Creature",
        "{1}",
        "Whenever this creature deals combat damage to a player, look at that many cards from the top of your library. Put one of them into your hand and the rest into your graveyard.",
    )
    .expect("compiles");
    let program = &card.abilities[0].program;
    let amount = program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
        .unwrap();
    // The selector takes the whole library if the amount is larger.
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: vizier_rules::SelectorKind::TopObjectsInRegion,
            inputs,
            ..
        } if inputs[1] == *amount
    )));
}

#[test]
fn a_computed_window_refuses_the_forms_without_a_continuation() {
    // The pile choice takes a constant of at most five.
    let text = "Reveal the top X cards of your library and separate them into two piles. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard.";
    assert!(compile("Sorcery", "{X}{U}", text).is_none(), "{text}");
}

/// Rules 107.3a and 608.2h: the window of X cards is taken from the library of
/// the targeted opponent, and the caster orders the rest.
#[test]
fn a_computed_window_of_another_library_is_ordered_by_the_caster() {
    let text = "Look at the top X cards of target opponent's library. Exile one of those cards and put the rest back on top of that player's library in any order.";
    let card = compile("Sorcery", "{X}{B}", text).expect("compiles");
    assert_eq!(card.abilities[0].spec.targets.len(), 1);
    let program = &card.abilities[0].program;
    // The selection of the top cards takes the announced X itself and gives at
    // most the cards that are there (rule 609.3), so no size is read.
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: vizier_rules::SelectorKind::TopObjectsInRegion,
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                ..
            } if program.parameters.contains(&inputs[1])
        )),
        "{program:?}"
    );
    assert!(vizier_content_magic::inspected_library_hand::decode(program).is_none());
}
