//! Later instructions of one resolution that name what an earlier instruction
//! did, and the near misses that refuse.
use vizier_rules::{ActionKind, Operation, Program, ProposalKind};

fn compile(type_line: &str, oracle_text: &str) -> Option<Program> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f003",
        "name": "Result Probe",
        "layout": "normal",
        "mana_cost": "{2}{G}",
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

fn accepted(type_line: &str, text: &str) -> Program {
    let Some(program) = compile(type_line, text) else {
        panic!("refused: {text}")
    };
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

fn refused(type_line: &str, texts: &[&str]) {
    for text in texts {
        assert!(compile(type_line, text).is_none(), "{text}");
    }
}

fn declares(program: &Program, tag: u16) -> bool {
    program.captures.iter().any(|capture| capture.tag == tag)
}

#[test]
fn a_discarded_hand_count_reads_the_discard_receipt() {
    let program = accepted(
        "Creature — Insect",
        "Whenever this creature deals damage to a player, that player discards all the cards in their hand, then draws that many cards.",
    );
    assert!(
        declares(&program, vizier_rules::DISCARDED_COUNT_CAPTURE),
        "{program:?}"
    );
}

#[test]
fn a_filtered_discard_count_selects_among_the_discarded_cards() {
    let program = accepted(
        "Sorcery",
        "Discard two cards. You gain 3 life for each land card discarded this way.",
    );
    assert!(
        declares(&program, vizier_rules::DISCARDED_CARDS_CAPTURE),
        "{program:?}"
    );
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::SelectMatching { .. }))
    );
}

#[test]
fn a_later_destroy_count_reads_the_destroyed_objects() {
    let program = accepted(
        "Creature — Hydra",
        "When this creature enters, destroy all artifacts and enchantments. Put a +1/+1 counter on this creature for each permanent destroyed this way.",
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEventWithResult {
            kind: ProposalKind::DestroyObjects,
            ..
        }
    )));
    assert!(!program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            ..
        }
    )));
}

#[test]
fn a_sacrifice_count_reads_the_performed_sacrifices() {
    let program = accepted(
        "Sorcery",
        "Sacrifice all creatures you control, then create that many 4/4 red Hellion creature tokens.",
    );
    assert!(
        declares(&program, vizier_rules::PERFORMED_SACRIFICES_CAPTURE),
        "{program:?}"
    );
}

/// A filtered count reads the sacrificed permanents as they last existed
/// (rule 608.2h).
#[test]
fn a_filtered_sacrifice_count_reads_the_sacrificed_permanents() {
    for text in [
        "Each opponent sacrifices a creature of their choice. You create a 2/2 black Zombie \
         creature token for each Goblin sacrificed this way.",
        "Each other player sacrifices a creature of their choice. You create a 2/2 black Zombie \
         creature token for each creature sacrificed this way.",
    ] {
        let program = accepted("Sorcery", text);
        assert!(
            declares(&program, vizier_rules::SACRIFICED_OBJECTS_CAPTURE),
            "{program:?}"
        );
    }
}

/// The engine counts all discards of the resolution, so a second discard has
/// no count of its own. A library search makes no receipt for its moves.
#[test]
fn counts_with_no_exact_receipt_stay_refused() {
    refused(
        "Sorcery",
        &[
            "Discard a card, then discard two cards. Draw a card for each card discarded this way.",
            "Each player discards their hand. You draw a card for each land card discarded this way.",
            "Return all creature cards from your graveyard to your hand. You gain 1 life for each card returned this way.",
        ],
    );
}

/// Whether the program reports the new object of its move and then keeps only
/// the one that is in the zone of the move.
fn reads_a_move_result(program: &Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )
    }) && program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetInRegion,
                maximum: 1,
                ..
            }
        )
    })
}

#[test]
fn a_returned_card_is_named_by_the_move_result() {
    for text in [
        "Return target creature card from your graveyard to the battlefield. It gains haste until your next turn.",
        "Put target creature card from a graveyard onto the battlefield under your control. It gains haste.",
    ] {
        let program = accepted("Sorcery", text);
        assert!(reads_a_move_result(&program), "{program:?}");
    }
}

/// Whether the operation or one of its blocks is the wanted one.
fn holds(operation: &Operation, wanted: &dyn Fn(&Operation) -> bool) -> bool {
    wanted(operation)
        || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| holds(inner, wanted)))
}

/// The manifested card is the permanent that the instruction put onto the
/// battlefield: the committed entries after it, without those before it.
#[test]
fn counters_follow_the_one_permanent_that_a_manifest_put_onto_the_battlefield() {
    let program = accepted(
        "Sorcery",
        "Manifest the top card of your library, then put two +1/+1 counters on it.",
    );
    assert!(
        declares(&program, vizier_rules::PERFORMED_ENTRIES_CAPTURE),
        "{program:?}"
    );
    let order = |wanted: &dyn Fn(&Operation) -> bool| {
        program
            .operations
            .iter()
            .position(|operation| holds(operation, wanted))
            .unwrap_or_else(|| panic!("{program:?}"))
    };
    let manifested = order(&|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ManifestCards,
                ..
            }
        )
    });
    let entered = order(&|operation| {
        matches!(operation, Operation::SelectMatching { predicate, .. }
            if matches!(predicate, vizier_rules::ObjectPredicate::Not(inner)
                if matches!(**inner, vizier_rules::ObjectPredicate::InSet { input: 0 })))
    });
    let counted = order(&|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                ..
            }
        )
    });
    assert!(manifested < entered && entered < counted, "{program:?}");
}

/// A cloak runs as a whole program of its own, which reports no permanent.
#[test]
fn a_moved_object_with_no_exact_binding_stays_refused() {
    refused(
        "Sorcery",
        &["Cloak the top card of your library, then put two +1/+1 counters on it."],
    );
}
