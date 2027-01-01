use super::*;
use crate::oracle_node::{CompilePath, tests::probe_source};

#[test]
fn choice_precedes_the_offer_and_uses_the_arrivals_of_one_move() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut loyalty = probe_source(
        "Legendary Planeswalker — Chandra",
        "−7: Exile the top ten cards of your library. Choose an instant or sorcery card exiled this way and copy it three times. You may cast the copies without paying their mana costs.",
    );
    loyalty.loyalty = Some("4".into());
    let mut entry = probe_source(
        "Creature — Dragon",
        "When this creature enters, exile three cards at random from your graveyard. Choose a noncreature, nonland card from among them and copy it. You may cast the copy without paying its mana cost.",
    );
    entry.power = Some("4".into());
    entry.toughness = Some("4".into());
    for (source, copies) in [(loyalty, 3), (entry, 1)] {
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let program = &card.abilities.last().unwrap().program;
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let constant = |register: Register| {
            program.operations.iter().find_map(|op| {
                if let Operation::ConstInt { out, value } = op
                    && *out == register
                {
                    return Some(*value);
                }
                None
            })
        };
        let actions = program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::ApplyAction { kind, inputs, .. } = op {
                    Some((*kind, inputs.as_slice()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        let [
            ..,
            (ActionKind::ObjectSelection, [chooser, domain, count]),
            (ActionKind::OfferPlays, [player, cards, encoded, ..]),
        ] = actions.as_slice()
        else {
            panic!("missing choice or cast offer {program:?}")
        };
        assert_eq!(chooser, player);
        assert_eq!(constant(*count), Some(1));
        let terms = OfferTerms::from_code(constant(*encoded).unwrap()).unwrap();
        assert_eq!(terms.copies, copies);
        assert!(terms.terms.free && !terms.mandatory && !terms.lands);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::SelectMatching {
                out,
                predicate: ObjectPredicate::InSet { input: 0 },
                maximum: 1,
                inputs,
                ..
            } if out == cards && inputs.as_slice() == [*domain]
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_missing_transition_cannot_select_from_all_of_exile() {
    let cards = serde_json::from_value(serde_json::json!({
        "kind": "Zone",
        "args": {
            "kind": "Card",
            "scope": { "Shared": "Exile" },
            "filter": {"kind": "AllOf", "args": [
                {"kind": "CardType", "args": "Instant"},
                {"kind": "InSet", "args": {
                    "kind": "Transition", "args": {"phase": "After", "result": 8}
                }}
            ]}
        }
    }))
    .unwrap();
    let result = copied_cards(
        &mut Lowering::default(),
        &mut Scope::default(),
        &ir::PlayerRef::AbilityController,
        &cards,
    );
    assert!(result.is_err());
}
