//! A resolution that waits at one instruction and goes on with the next ones
//! (rule 608.2c).
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::{
    ActionKind, DISCARDED_CARDS_CAPTURE, Operation, Program, SelectorKind,
    VOTE_FIRST_COUNT_CAPTURE, VOTE_SECOND_COUNT_CAPTURE, ValueType, choice_prefix,
};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f103",
        "name": "Decision Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

/// The program of the card's one ability, from a catalog that validates.
fn program(type_line: &str, text: &str) -> Program {
    let rules = default_ruleset().unwrap();
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

/// The actions that the program waits at, in order. A payment or a yes or no
/// question has no action.
fn waits(program: &Program) -> Vec<Option<ActionKind>> {
    choice_prefix::waiting_positions(program)
        .unwrap()
        .iter()
        .map(|position| {
            let block = *position.blocks(program).unwrap().last().unwrap();
            let Operation::ApplyAction { kind, .. } = &block[position.at] else {
                return None;
            };
            Some(*kind)
        })
        .collect()
}

/// Rules 118.12, 608.2c and 701.23. The payer accepts and pays first. The
/// search then waits, and it reads the library after the payment.
#[test]
fn a_paid_offer_waits_before_its_search() {
    let search = Some(ActionKind::BindLibrarySelection);
    let selection = Some(ActionKind::ObjectSelection);
    for (text, expected) in [
        (
            "When this creature enters, you may sacrifice a land. If you do, search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.",
            vec![None, selection, search],
        ),
        (
            "When this creature enters, you may pay {G}. If you do, search your library for a basic land card, reveal it, put it into your hand, then shuffle.",
            vec![None, search],
        ),
        (
            "When this creature enters, you may discard a card. If you do, search your library for a creature card, reveal it, put it into your hand, then shuffle.",
            vec![None, selection, search],
        ),
    ] {
        let program = program("Creature — Elf", text);
        assert!(
            choice_prefix::staged_sequence(&program),
            "{text}: {program:?}"
        );
        assert_eq!(waits(&program), expected, "{text}: {program:?}");
    }
    // A payment of the trigger itself is made before its program, so the
    // program waits at the search alone.
    let text = "At the beginning of your upkeep, you may pay 2 life. If you do, search your library for a card, then shuffle and put that card on top.";
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source("Creature — Elf", text), &default_ruleset().unwrap())
        .unwrap();
    let ability = &card.abilities[0];
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("payment of the trigger");
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::Life { amount: 2 }
    );
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert_eq!(waits(&ability.program), vec![search]);
}

/// Rules 608.2c and 608.2h. The search waits after the discard is complete.
/// The rebuild computes the filter again from the register of the discarded
/// card, so the record of the pause holds that register. No later instruction
/// loads the capture of the discard, so the record does not need it.
#[test]
fn a_search_that_reads_the_paid_objects_keeps_their_register() {
    let program = program(
        "Creature — Elf",
        "When this creature enters, you may discard a card. If you do, search your library for a creature card with mana value equal to the discarded card's mana value, reveal it, put it into your hand, then shuffle.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    assert_eq!(
        waits(&program),
        vec![
            None,
            Some(ActionKind::ObjectSelection),
            Some(ActionKind::BindLibrarySelection)
        ],
        "{program:?}"
    );
    let positions = choice_prefix::waiting_positions(&program).unwrap();
    let waiting = positions.last().unwrap();
    let search = choice_prefix::staged_choice(&program, waiting).unwrap();
    let [paid] = search.kept.as_slice() else {
        panic!("the search reads one earlier value: {search:?}");
    };
    assert_eq!(paid.value_type, ValueType::ObjectSet);
    let loads_paid = |operation: &Operation| {
        matches!(operation, Operation::LoadCapture { out, capture_tag }
            if out == paid && *capture_tag == DISCARDED_CARDS_CAPTURE)
    };
    let blocks = waiting.blocks(&program).unwrap();
    assert!(
        blocks.iter().any(|block| block.iter().any(loads_paid)),
        "{program:?}"
    );
}

/// Rules 701.9c and 701.23c. The search looks at no card if the record of the
/// discarded card is empty. A search by a printed number has no such test.
#[test]
fn a_search_by_an_undefined_value_looks_at_no_card() {
    for (quality, tested) in [
        ("equal to the discarded card's mana value", true),
        ("2 or less", false),
    ] {
        let program = program(
            "Creature — Elf",
            &format!(
                "When this creature enters, you may discard a card. If you do, search your library for a creature card with mana value {quality}, reveal it, put it into your hand, then shuffle."
            ),
        );
        let positions = choice_prefix::waiting_positions(&program).unwrap();
        let blocks = positions.last().unwrap().blocks(&program).unwrap();
        let count = blocks.iter().flat_map(|block| block.iter()).find_map(|op| {
            if let Operation::Select {
                selector: SelectorKind::TopObjectsInRegion,
                inputs,
                ..
            } = op
            {
                inputs.last().copied()
            } else {
                None
            }
        });
        let multiplied = blocks
            .iter()
            .flat_map(|block| block.iter())
            .any(|op| matches!(op, Operation::CheckedMultiply { out, .. } if Some(*out) == count));
        assert_eq!(multiplied, tested, "{quality}: {program:?}");
    }
}

/// Rules 608.2c and 701.38a. The second result of a vote compares the totals
/// after the first result has waited, so the record of that pause holds them.
#[test]
fn a_wait_between_two_results_of_a_vote_keeps_both_totals() {
    let program = program(
        "Sorcery",
        "Will of the council — Starting with you, each player votes for death or torture. If death gets more votes, each opponent sacrifices a creature of their choice. If torture gets more votes or the vote is tied, each opponent loses 4 life.",
    );
    let positions = choice_prefix::waiting_positions(&program).unwrap();
    let sacrifice = choice_prefix::staged_choice(&program, positions.last().unwrap()).unwrap();
    assert!(!sacrifice.captures, "{sacrifice:?}");
    for total in [VOTE_FIRST_COUNT_CAPTURE, VOTE_SECOND_COUNT_CAPTURE] {
        assert!(sacrifice.kept_captures.contains(&total), "{sacrifice:?}");
    }
}

/// Rules 608.2c and 608.2g. The earlier effects are done when the offer of a
/// cast waits.
#[test]
fn a_cast_from_hand_is_offered_after_an_effect() {
    let cast = Some(ActionKind::OfferPlays);
    for (text, expected) in [
        (
            "Draw cards equal to the greatest power among creatures you control.\nYou may cast a spell with mana value 5 or less from your hand without paying its mana cost.",
            vec![None, cast],
        ),
        (
            "Create three 1/1 colorless Servo artifact creature tokens.\nYou may cast a spell with mana value 3 or less from your hand without paying its mana cost.",
            vec![cast],
        ),
        (
            "All creatures get -3/-3 until end of turn.\nYou may cast a spell with mana value 3 or less from your hand without paying its mana cost.",
            vec![cast],
        ),
        (
            "Return up to three target artifacts and/or creatures to their owners' hands.\nYou may cast a spell with mana value 4 or less from your hand without paying its mana cost.",
            vec![cast],
        ),
        // A later effect waits for the offer.
        (
            "You may cast a spell from your hand without paying its mana cost. Draw a card.",
            vec![cast, None],
        ),
    ] {
        let program = program("Sorcery", text);
        assert!(
            choice_prefix::staged_sequence(&program),
            "{text}: {program:?}"
        );
        assert_eq!(waits(&program), expected, "{text}: {program:?}");
    }
}

/// The greatest mana value is that of the countered spell. It is read before
/// the spell leaves the stack, so the record of the pause keeps it (rule
/// 608.2h).
#[test]
fn a_cast_bounded_by_a_departed_spell_keeps_its_mana_value() {
    let text = "Counter target spell. You may cast a spell with equal or lesser mana value from your hand without paying its mana cost.";
    let program = program("Instant", text);
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
}

/// Rule 608.2d. The controller of the countered spell answers, and that answer
/// lets a draw follow.
#[test]
fn the_controller_of_a_countered_spell_is_asked_to_draw() {
    let program = program(
        "Instant",
        "Counter target spell. That spell's controller may draw a card.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    assert_eq!(waits(&program), vec![None, None], "{program:?}");
}

/// Rule 701.44. Each explore is one instruction that can wait.
#[test]
fn a_creature_can_explore_twice() {
    let program = program(
        "Creature — Merfolk Scout",
        "When this creature enters, it explores, then it explores again.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    let explore = Some(ActionKind::Explore);
    assert_eq!(waits(&program), vec![explore, explore], "{program:?}");
}
