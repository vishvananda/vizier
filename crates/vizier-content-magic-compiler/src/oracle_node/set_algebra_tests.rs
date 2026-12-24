//! Sets that are built from other sets: the ends of ordered zones, scans of a
//! library, the cards that a search found and the noted cards.

use vizier_rules::{Operation, Program, ProposalKind, SelectorKind};

use super::tests::probe_source;

fn compile(type_line: &str, text: &str) -> Option<Program> {
    let rules = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (_, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    result.ok().map(|card| card.abilities[0].program.clone())
}

fn accepted(type_line: &str, text: &str) -> Program {
    let Some(program) = compile(type_line, text) else {
        panic!("refused: {text}")
    };
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

fn selects(program: &Program, wanted: SelectorKind) -> bool {
    fn holds(operations: &[Operation], wanted: SelectorKind) -> bool {
        operations.iter().any(|operation| {
            matches!(operation, Operation::Select { selector, .. } if *selector == wanted)
                || vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .any(|block| holds(block, wanted))
        })
    }
    holds(&program.operations, wanted)
}

fn result_moves(program: &Program) -> usize {
    fn count(operations: &[Operation]) -> usize {
        operations
            .iter()
            .map(|operation| {
                usize::from(matches!(
                    operation,
                    Operation::ProposeEventWithResult {
                        kind: ProposalKind::ZoneMove,
                        ..
                    }
                )) + vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .map(count)
                    .sum::<usize>()
            })
            .sum()
    }
    count(&program.operations)
}

#[test]
fn the_bottom_card_of_a_zone_is_selected_from_that_end() {
    for text in [
        "{T}: Exile the bottom card of target player's graveyard.",
        "{2}: Put the bottom card of your library into your graveyard.",
    ] {
        let program = accepted("Artifact", text);
        assert!(
            selects(&program, SelectorKind::BottomObjectsInRegion),
            "{text}: {program:?}"
        );
    }
}

#[test]
fn all_but_the_bottom_cards_is_the_top_of_the_counted_size() {
    let program = accepted(
        "Sorcery",
        "Exile all but the bottom card of target player's library.",
    );
    assert!(
        selects(&program, SelectorKind::TopObjectsInRegion),
        "{program:?}"
    );
}

#[test]
fn a_move_of_top_cards_after_another_instruction_reports_its_arrivals() {
    let program = accepted(
        "Sorcery",
        "You gain 1 life. Put the top two cards of your library into your hand.",
    );
    assert_eq!(result_moves(&program), 1, "{program:?}");
}

#[test]
fn each_visit_of_a_player_loop_moves_the_top_of_its_own_library() {
    accepted(
        "Sorcery",
        "Draw a card. Each opponent exiles the top card of their library.",
    );
}

#[test]
fn a_bottom_card_that_a_filter_describes_refuses() {
    let text = "{2}: Exile the bottom creature card of your library.";
    assert!(compile("Artifact", text).is_none());
}

#[test]
fn a_scan_stops_at_the_counted_match() {
    let program = accepted(
        "Sorcery",
        "Exile cards from the top of your library until you exile a nonland card. You may cast that card without paying its mana cost.",
    );
    assert!(
        selects(&program, SelectorKind::TopObjectsThroughMatch),
        "{program:?}"
    );
    assert_eq!(result_moves(&program), 1, "{program:?}");
}

#[test]
fn each_visit_scans_its_own_library_to_the_total_mana_value() {
    let program = accepted(
        "Sorcery",
        "Each opponent exiles cards from the top of their library until that player has exiled cards with total mana value 20 or greater.",
    );
    assert!(
        selects(&program, SelectorKind::TopObjectsThroughManaValue),
        "{program:?}"
    );
}

#[test]
fn a_value_over_a_set_reads_what_earlier_instructions_left() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Put a +1/+1 counter on each creature you control. Then if creatures you control have total power 10 or greater, draw a card.",
        ),
        (
            "Creature — Elf",
            "When this creature enters, you get an amount of {E} equal to the greatest power among creatures you control.",
        ),
    ] {
        accepted(type_line, text);
    }
}

#[test]
fn the_noted_creatures_get_each_later_effect() {
    accepted(
        "Sorcery",
        "Put a +1/+1 counter on each creature you control. Those creatures gain vigilance until end of turn.",
    );
}

#[test]
fn that_many_counts_the_cards_that_an_optional_discard_moved() {
    for text in [
        "You may discard all the cards in your hand. If you do, draw that many cards.",
        "Discard up to two cards, then draw that many cards.",
    ] {
        accepted("Sorcery", text);
    }
}

#[test]
fn a_later_those_reads_the_permanents_that_got_the_chosen_counter() {
    accepted(
        "Instant",
        "Put a +1/+1 counter on a creature you control. It gains double strike until end of turn.",
    );
}

#[test]
fn the_permanent_cards_exiled_this_way_need_no_second_zone_name() {
    accepted(
        "Sorcery",
        "Exile the top four cards of your library. Put all permanent cards exiled this way onto the battlefield.",
    );
}

#[test]
fn the_discarded_land_is_read_in_the_graveyard_that_it_reached() {
    accepted(
        "Creature — Elf",
        "When this creature enters, draw a card, then discard a card. If you discard a land card this way, put it from your graveyard onto the battlefield tapped.",
    );
}
