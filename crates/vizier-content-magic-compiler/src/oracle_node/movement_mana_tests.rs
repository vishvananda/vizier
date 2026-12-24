//! Readings of the movement and mana lane: one accepted form of each and the
//! near misses that must still refuse.

use super::CompilePath;
use super::tests::probe_source;
use crate::gather::Gather as _;

/// The card lowers by node and its catalog is valid.
fn lowers(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {result:?} {:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// The card does not lower, and a refusal names `detail`.
fn refuses(type_line: &str, text: &str, detail: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_err(), "{text}");
    let audit = format!("{:?}", compiler.audit_nodes(&source));
    assert!(audit.contains(detail), "{text}: {audit}");
}

#[test]
fn an_object_enters_under_the_control_of_the_named_player() {
    lowers(
        "Instant",
        "Exile target creature. Its controller may search their library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
    );
}

#[test]
fn an_entry_that_no_move_holds_names_its_engine_gap() {
    refuses(
        "Sorcery",
        "Return target creature card from your graveyard to the battlefield tapped and transformed under your control.",
        "entry face by a resolving move",
    );
}

/// The perpetual change is its own instruction. It runs after the move and
/// writes the record of the card that moved.
#[test]
fn a_returned_card_takes_its_perpetual_keyword_after_the_move() {
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let text = "Return target creature card from your graveyard to the battlefield. It perpetually gains flying.";
    lowers("Sorcery", text);
    let source = probe_source("Sorcery", text);
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &crate::default_ruleset().unwrap())
        .unwrap();
    let operations = &card.abilities[0].program.operations;
    let moved = operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                } | Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                } | Operation::ProposeZoneMoveThen { .. }
            )
        })
        .expect("a move");
    let [(changed, tag)] = operations
        .iter()
        .enumerate()
        .filter_map(|(order, operation)| {
            if let Operation::ApplyAction {
                kind: ActionKind::PerpetualKeyword,
                inputs,
                ..
            } = operation
            {
                Some((order, inputs[1]))
            } else {
                None
            }
        })
        .gather::<Vec<_>>()[..]
    else {
        panic!("{operations:?}");
    };
    assert!(moved < changed, "{operations:?}");
    assert!(operations.iter().any(|operation| matches!(operation,
        Operation::ConstInt { out, value }
            if *out == tag && *value == crate::GrantedKeyword::Flying.runtime_tag())));
    refuses(
        "Sorcery",
        "Return target creature card from your graveyard to the battlefield. It perpetually loses flying.",
        "perpetual loss of one ability",
    );
}

#[test]
fn a_computed_library_depth_states_the_card_beneath() {
    lowers(
        "Sorcery",
        "Put target nonland permanent into its owner's library just beneath the top X cards of that library, where X is the number of Plains you control.",
    );
}

#[test]
fn several_cards_reach_a_library_in_the_order_of_their_owners() {
    lowers(
        "Sorcery",
        "Put two target lands on top of their owners' libraries.",
    );
}

#[test]
fn an_exiled_card_takes_its_counter_with_the_move() {
    lowers(
        "Creature — Human",
        "Whenever a creature an opponent controls dies, exile it with a hit counter on it.",
    );
}

/// Rules 406.3 and 406.3a: one move exiles the whole set face down, and no
/// player may look at those cards. A counter on a face-down card has no move.
#[test]
fn a_face_down_exile_of_a_set_is_one_move_that_shows_no_player() {
    use vizier_rules::{Operation, ProposalKind};
    let text = "Exile all cards from your graveyard face down.";
    lowers("Sorcery", text);
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &probe_source("Sorcery", text),
            &crate::default_ruleset().unwrap(),
        )
        .unwrap();
    let operations = &card.abilities[0].program.operations;
    let moves = operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                inputs,
                ..
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [inputs] = moves.as_slice() else {
        panic!("{operations:?}")
    };
    let viewer = *inputs.last().unwrap();
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstBool { out, value: false } if *out == viewer
    )));
    refuses(
        "Sorcery",
        "Look at the top two cards of your library. Exile one of them face down with a hatching counter on it, then put the rest on the bottom of your library in any order.",
        "face down exile by a resolving move",
    );
}

#[test]
fn the_top_card_moves_outside_a_payment() {
    lowers(
        "Artifact",
        "{T}: Look at the top card of your library. If it's a land card, you may reveal it and put it into your hand.",
    );
}

#[test]
fn a_mana_ability_names_one_color_for_a_computed_amount() {
    lowers(
        "Creature — Elf Druid",
        "{T}: Add X mana of any one color, where X is the number of Elves on the battlefield.",
    );
    lowers(
        "Creature — Elf Warrior",
        "{T}: Add X mana of any one color, where X is this creature's power.",
    );
}

#[test]
fn a_computed_amount_that_a_payment_cannot_read_still_refuses() {
    // The payment reads the program before it sacrifices the source.
    lowers(
        "Artifact",
        "{T}, Sacrifice this artifact: Add X mana of any one color, where X is the number of charge counters on this artifact.",
    );
    // A combination of an amount that the state gives is one activation for
    // each division.
    lowers(
        "Creature — Druid",
        "{T}: Add X mana in any combination of colors, where X is the number of creatures you control with defender.",
    );
}

#[test]
fn the_recorded_color_adds_the_printed_amount() {
    lowers(
        "Artifact",
        "As this artifact enters, choose a color.\n{T}: Add two mana of the chosen color.",
    );
}

#[test]
fn alternatives_that_no_kind_identifies_are_modes() {
    lowers(
        "Land",
        "{T}: Add {C}.\n{W/B}, {T}: Add {W}{W}, {W}{B}, or {B}{B}.",
    );
}

#[test]
fn a_resolution_payment_takes_hybrid_symbols() {
    lowers(
        "Creature — Human Rogue",
        "Whenever this creature attacks, you may pay {W/B}{W/B}. If you do, draw a card.",
    );
}
