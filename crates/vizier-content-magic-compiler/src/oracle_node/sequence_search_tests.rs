//! A search waits at its own instruction, among other instructions.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::{ActionKind, Operation, Program, ProposalKind, RegionKind};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f102",
        "name": "Search Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

/// The program of the card's one ability, from a catalog that validates.
fn program(type_line: &str, text: &str) -> Program {
    let rules = default_ruleset().unwrap();
    let (path, card) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn action(operations: &[Operation], wanted: ActionKind) -> Option<usize> {
    operations.iter().position(
        |operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted),
    )
}

fn proposal(operations: &[Operation], wanted: ProposalKind) -> Option<usize> {
    operations.iter().position(
        |operation| matches!(operation, Operation::ProposeEvent { kind, .. } if *kind == wanted),
    )
}

/// Rules 608.2d and 701.23. The player is asked first. The search and the
/// shuffle are both in the accepted branch, so declining does neither.
#[test]
fn a_trigger_that_keeps_no_entry_decision_asks_before_its_search() {
    for text in [
        "When this creature dies, you may search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
        "Whenever this creature attacks, you may search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
        "Whenever this creature deals combat damage to a player, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
        "When this creature dies, you may search your library for up to two basic land cards, reveal them, put them into your hand, then shuffle.",
        // The entry decision cannot take several cards of this quality.
        "When this creature enters, you may search your library for up to two land cards, put them onto the battlefield tapped, then shuffle.",
    ] {
        let program = program("Creature — Elf", text);
        assert!(
            vizier_rules::choice_prefix::staged_sequence(&program),
            "{text}: {program:?}"
        );
        assert!(
            program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::Choose { .. })),
            "{text}"
        );
        let accepted = program
            .operations
            .iter()
            .find_map(|operation| {
                if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = operation
                {
                    assert!(else_operations.is_empty(), "{text}");
                    Some(then_operations)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{text}: {program:?}"));
        let search = action(accepted, ActionKind::BindLibrarySelection).unwrap();
        let shuffle = action(accepted, ActionKind::ShuffleLibrary).unwrap();
        assert!(search < shuffle, "{text}");
        assert!(action(&program.operations, ActionKind::ShuffleLibrary).is_none());
    }
}

/// A body that the trigger's own decision can take keeps its program.
#[test]
fn a_trigger_that_keeps_its_entry_decision_does_not_ask_in_its_program() {
    for text in [
        "When this creature enters, you may search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
        "When you cycle this card, you may search your library for a basic land card, reveal that card, put it into your hand, then shuffle.",
    ] {
        let program = program("Creature — Elf", text);
        assert!(
            !program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::Choose { .. })),
            "{text}: {program:?}"
        );
    }
}

/// Rule 608.2c. Each instruction keeps its printed place around the wait.
#[test]
fn a_spell_search_among_other_instructions_waits_in_place() {
    for (text, before, after) in [
        (
            "Search your library for a basic land card, reveal it, put it into your hand, then shuffle. You gain 2 life.",
            None,
            Some(ProposalKind::LifeChange),
        ),
        (
            "Search your library for a card, put that card into your hand, then shuffle. You lose 3 life.",
            None,
            Some(ProposalKind::LifeChange),
        ),
        (
            "Draw a card. Search your library for a Forest card, put it onto the battlefield tapped, then shuffle.",
            Some(ProposalKind::Draw),
            None,
        ),
    ] {
        let program = program("Sorcery", text);
        let operations = &program.operations;
        assert!(
            vizier_rules::choice_prefix::staged_sequence(&program),
            "{text}: {program:?}"
        );
        let search = action(operations, ActionKind::BindLibrarySelection).unwrap();
        let shuffle = action(operations, ActionKind::ShuffleLibrary).unwrap();
        assert!(search < shuffle, "{text}");
        if let Some(kind) = before {
            assert!(proposal(operations, kind).unwrap() < search, "{text}");
        }
        if let Some(kind) = after {
            assert!(proposal(operations, kind).unwrap() > shuffle, "{text}");
        }
    }
}

/// A second found set, an unrevealed card of a stated quality going to the
/// hand (rule 701.23b) and a choice made for the whole resolution stay
/// refused.
#[test]
fn a_search_in_place_refuses_what_it_cannot_follow() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. Bolster 1.",
        ),
        (
            "Sorcery",
            "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. Search your library for a Forest card, put it onto the battlefield tapped, then shuffle.",
        ),
    ] {
        let audit = super::tests::audit(type_line, text);
        assert!(
            audit.iter().any(|ability| !ability.admitted()),
            "{text}: {audit:?}"
        );
    }
}

/// Rules 406.3 and 608.2c. The found cards go to exile before the shuffle,
/// and the instruction after the search keeps its place.
#[test]
fn a_search_that_exiles_keeps_the_instruction_after_it() {
    for (text, count) in [
        (
            "Search your library for a card, exile it, then shuffle. You gain 2 life.",
            1,
        ),
        (
            "Search your library for two cards, exile them, then shuffle. You gain 2 life.",
            2,
        ),
    ] {
        let program = program("Sorcery", text);
        let operations = &program.operations;
        let search = action(operations, ActionKind::BindLibrarySelection).unwrap();
        let exile = operations
            .iter()
            .position(|operation| {
                if let Operation::Simultaneous {
                    maximum,
                    operations,
                } = operation
                    && *maximum == count
                {
                    // Each found card moves to the exile zone together.
                    operations.iter().any(|inner| {
                        matches!(inner, Operation::ForEach { operations: moves, .. }
                        if proposal(moves, ProposalKind::ZoneMove).is_some()
                            && moves.iter().chain(operations).any(|step| matches!(
                                step,
                                Operation::ResolveRegion { kind: RegionKind::Exile, .. }
                            )))
                    })
                } else {
                    false
                }
            })
            .unwrap_or_else(|| panic!("{text}: {program:?}"));
        let shuffle = action(operations, ActionKind::ShuffleLibrary).unwrap();
        let gain = proposal(operations, ProposalKind::LifeChange).unwrap();
        assert!(search < exile, "{text}: {program:?}");
        assert!(exile < shuffle && shuffle < gain, "{text}: {program:?}");
    }
}

/// "A basic land card or a Cave card" is one selection of either quality
/// (rule 701.23a). The offer precedes the search, as for one quality.
#[test]
fn a_search_for_either_of_two_qualities_is_one_selection() {
    use vizier_rules::ObjectPredicate;
    fn flattened(operations: &[Operation]) -> Vec<&Operation> {
        let mut found = Vec::new();
        for operation in operations {
            found.push(operation);
            for block in vizier_rules::register_flow::blocks(operation) {
                found.extend(flattened(block));
            }
        }
        found
    }
    let text = "When this creature dies, you may search your library for a basic land card or a Cave card, put it onto the battlefield, then shuffle.";
    let program = program("Creature — Elf", text);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::Choose { .. })),
        "{program:?}"
    );
    let accepted = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::If {
                then_operations, ..
            } = operation
            {
                Some(then_operations)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("{program:?}"));
    let search = action(accepted, ActionKind::BindLibrarySelection).expect("selection");
    let shuffle = action(accepted, ActionKind::ShuffleLibrary).expect("shuffle");
    assert!(search < shuffle, "{program:?}");
    let operations = flattened(accepted);
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )),
        "{program:?}"
    );
    let members = operations
        .iter()
        .find_map(|operation| {
            if let Operation::SelectMatching {
                predicate: ObjectPredicate::Any(members),
                ..
            } = operation
            {
                Some(members)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("{program:?}"));
    let land = crate::PermanentType::Land.runtime_bit();
    assert_eq!(members.len(), 2, "{members:?}");
    assert!(
        members
            .iter()
            .any(|member| matches!(member, ObjectPredicate::Subtype(_))),
        "{members:?}"
    );
    assert!(
        members.iter().any(|member| matches!(member,
            ObjectPredicate::All(parts)
                if parts.contains(&ObjectPredicate::CardTypes(land))
                    && parts.iter().any(|part| matches!(part, ObjectPredicate::Supertype(_))))),
        "{members:?}"
    );
    assert!(
        operations.iter().any(|operation| matches!(operation,
            Operation::ConstSubtype { value, .. } if value == "Cave")),
        "{program:?}"
    );
}

/// Rule 701.19: a search can be optional, exile what it finds and come
/// before another instruction.
#[test]
fn an_optional_or_followed_search_lowers() {
    for (type_line, text) in [
        (
            "Creature — Elf",
            "When this creature dies, you may search your library for a card, exile it, then shuffle.",
        ),
        (
            "Sorcery",
            "Search your library for a creature card, put it into your hand, then shuffle. You gain 2 life.",
        ),
        (
            "Creature — Elf",
            "When this creature dies, you may search your library for a Goblin card, put it into your hand, then shuffle.",
        ),
    ] {
        let audit = super::tests::audit(type_line, text);
        assert!(
            audit.iter().all(super::AbilityAudit::admitted),
            "{text}: {audit:?}"
        );
    }
}
