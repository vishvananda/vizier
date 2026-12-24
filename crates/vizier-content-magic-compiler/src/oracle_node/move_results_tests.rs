//! Reads of moved, cost and revealed cards, and the near misses that refuse.
use vizier_rules::{
    MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation, Program, ProposalKind, SelectorKind,
};

fn compile(type_line: &str, mana_cost: &str, oracle_text: &str) -> Option<Program> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f002",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": type_line,
        "oracle_text": oracle_text,
        "keywords": [],
    }))
    .expect("card source");
    let rules = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (_, result) = compiler.compile_with_path(&source, &rules);
    result.ok().map(|card| card.abilities[0].program.clone())
}

fn accepted(type_line: &str, mana_cost: &str, text: &str) -> Program {
    let Some(program) = compile(type_line, mana_cost, text) else {
        panic!("refused: {text}")
    };
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

fn result_moves(program: &Program) -> usize {
    program
        .operations
        .iter()
        .filter(|op| {
            matches!(
                op,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .count()
}

fn matches_in(program: &Program) -> usize {
    program
        .operations
        .iter()
        .filter(|op| matches!(op, Operation::SelectMatching { .. }))
        .count()
}

#[test]
fn a_mill_read_binds_one_receipt_and_both_public_zones() {
    let program = accepted(
        "Sorcery",
        "{1}",
        "Mill a card. If a land card was milled this way, you gain 1 life.",
    );
    assert_eq!(result_moves(&program), 1, "{program:?}");
    assert_eq!(matches_in(&program), 1, "{program:?}");
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::UnionOfOrderedObjectSubsets,
            inputs,
            ..
        } if inputs.len() == 3
    )));
}

#[test]
fn an_unread_mill_keeps_its_ordinary_move() {
    let program = accepted("Sorcery", "{1}", "Mill four cards. You gain 1 life.");
    assert_eq!(result_moves(&program), 0, "{program:?}");
}

#[test]
fn a_graveyard_exile_read_counts_only_cards_in_exile() {
    let program = accepted(
        "Creature — Human Soldier",
        "{1}",
        "When this creature enters, exile target player's graveyard. Put a number of +1/+1 counters on this creature equal to the number of creature cards exiled this way.",
    );
    assert_eq!(result_moves(&program), 1, "{program:?}");
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching {
            predicate: ObjectPredicate::CardTypes(_),
            ..
        }
    )));
    assert!(!program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::UnionOfOrderedObjectSubsets,
            ..
        }
    )));
}

/// The filter names exile next to the card type.
#[test]
fn an_exile_read_with_a_card_type_selects_the_arrivals() {
    for text in [
        "Exile target player's graveyard. You gain 1 life for each creature card exiled this way.",
        "Exile target player's graveyard. For each creature card exiled this way, create a 2/2 black Zombie creature token.",
    ] {
        let program = accepted("Sorcery", "{X}{G}{U}", text);
        assert_eq!(result_moves(&program), 1, "{text}: {program:?}");
        assert_eq!(matches_in(&program), 1, "{text}: {program:?}");
    }
}

#[test]
fn a_computed_top_exile_commits_before_the_later_read() {
    let program = accepted(
        "Sorcery",
        "{X}{G}{U}",
        "Exile the top X cards of your library. You gain 1 life for each card exiled this way.",
    );
    let position = |wanted: fn(&Operation) -> bool| program.operations.iter().position(wanted);
    let top = position(|op| {
        matches!(
            op,
            Operation::Select {
                selector: SelectorKind::TopObjectsInRegion,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                ..
            }
        )
    });
    let moved = position(|op| matches!(op, Operation::ProposeEventWithResult { .. }));
    assert!(top.is_some() && top < moved, "{program:?}");
    assert_eq!(result_moves(&program), 1, "{program:?}");
}

#[test]
fn a_cost_object_colour_reads_the_paid_object() {
    let program = accepted(
        "Artifact",
        "{1}",
        "{2}, Sacrifice a creature: Draw a card if the sacrificed creature was black.",
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching {
            predicate: ObjectPredicate::Colors(_),
            maximum: 1,
            ..
        }
    )));
}

#[test]
fn a_revealed_hand_count_stays_bound_for_the_draw() {
    let program = accepted(
        "Sorcery",
        "{1}",
        "Target opponent reveals their hand. You draw a card for each Forest and green card in it.",
    );
    assert_eq!(matches_in(&program), 1, "{program:?}");
    assert_eq!(result_moves(&program), 0, "{program:?}");
}

#[test]
fn near_misses_stay_refused() {
    for text in [
        // Two libraries have two destinations.
        "Each player mills two cards. You gain 1 life for each creature card milled this way.",
        // A count of exiled permanents would include tokens.
        "Exile all creatures. You gain 1 life for each creature card exiled this way.",
        // A later move can take a milled card away.
        "Mill four cards. Return all creature cards from your graveyard to your hand. You gain 1 life for each creature card milled this way.",
        // Dredge can replace the draw.
        "Mill two cards. Draw a card. You gain 1 life for each creature card milled this way.",
    ] {
        assert!(compile("Sorcery", "{1}", text).is_none(), "{text}");
    }
    assert!(
        compile(
            "Sorcery",
            "{1}",
            "As an additional cost to cast this spell, sacrifice a permanent.\nYou gain 4 life if the sacrificed permanent was an artifact.",
        )
        .is_none()
    );
}
