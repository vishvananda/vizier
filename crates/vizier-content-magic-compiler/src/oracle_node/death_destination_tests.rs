use super::tests::probe_source;
use vizier_rules::{Operation, ProposalKind, SelectorKind};

fn compile(type_line: &str, text: &str) -> Option<crate::CompiledCard> {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    result.ok()
}

fn zone_move(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )
}

fn guards_one_move(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::If { then_operations, .. }
            if then_operations.iter().filter(|inner| zone_move(inner)).count() == 1
                || guards_one_move(then_operations))
    })
}

/// A move that another instruction follows commits at once. Its guard is the
/// selection of the card in the zone that the event put it into, so the move
/// takes nothing after the card has left, and nothing else is under a test.
fn selects_the_card_it_moves(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        let Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            inputs,
            ..
        } = operation
        else {
            return false;
        };
        operations.iter().any(|selection| {
            matches!(selection, Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetInRegion,
                ..
            } if inputs.first() == Some(out))
        })
    })
}

fn assert_successor(type_line: &str, text: &str) {
    let card = compile(type_line, text).unwrap_or_else(|| panic!("{text}"));
    let ability = card.abilities.last().unwrap();
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice()),
        "{text}"
    );
    let operations = &ability.program.operations;
    assert!(
        guards_one_move(operations) || selects_the_card_it_moves(operations),
        "{text}"
    );
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_move_beside_independent_effects_has_its_own_guard() {
    for text in [
        "When this creature dies, exile it and create ten tapped Treasure tokens.",
        "When this creature dies, target land becomes a Swamp. Exile this card.",
        "Whenever a creature an opponent controls dies, exile it and put a +1/+1 counter on each Vampire you control.",
    ] {
        assert_successor("Creature — Vampire", text);
    }
}

#[test]
fn optional_and_paid_moves_read_the_captured_card() {
    for text in [
        "When this creature dies, you may put it on top of its owner's library.",
        "When this creature dies, you may pay {1}{B}. If you do, return it to the battlefield tapped under its owner's control.",
    ] {
        assert_successor("Creature — Skeleton", text);
    }
}

#[test]
fn moves_that_change_the_card_still_refuse() {
    let text = "Whenever another nontoken creature you control dies, you may return it to the battlefield face down under its owner's control.";
    assert!(compile("Creature — Skeleton", text).is_none());
}

/// A card is under the library before the next instruction mills (rule
/// 608.2c).
#[test]
fn a_mill_follows_the_move_into_the_library() {
    let text = "Whenever another creature you control dies, put it on the bottom of its owner's library, then mill two cards.";
    assert!(compile("Creature — Skeleton", text).is_some());
}

/// A later instruction that reads a zone follows an exile of the card that
/// the engine commits first (rule 608.2c). The exile is a set move, so it
/// moves nothing when the card has left that zone.
#[test]
fn an_exile_before_a_zone_reader_is_committed() {
    for text in [
        "When this creature dies, exile it and return target creature card from your graveyard to the battlefield.",
        "When this creature dies, exile it, then draw cards equal to the number of creature cards in your graveyard.",
        "When this creature dies, exile it, then shuffle all creature cards from your graveyard into your library.",
    ] {
        let card = compile("Creature — Skeleton", text).unwrap_or_else(|| panic!("{text}"));
        let ability = card.abilities.last().unwrap();
        let committed = ability.program.operations.iter().position(|operation| {
            matches!(
                operation,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        });
        assert!(committed.is_some(), "{text}");
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// A later part of the same resolution finds the card in the public zone that
/// the exile put it into (rule 400.7j): the return takes the arrivals of that
/// exile, not the card that died.
#[test]
fn a_return_after_a_committed_exile_takes_its_arrivals() {
    let text = "When this creature dies, exile it, then draw a card for each creature card in your graveyard, then return it to the battlefield.";
    let card = compile("Creature — Skeleton", text).unwrap();
    let operations = &card.abilities.last().unwrap().program.operations;
    // The move reports a receipt, and the load after it holds the objects
    // that arrived.
    let arrivals = operations
        .windows(2)
        .find_map(|pair| {
            let [
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
                Operation::LoadCapture { out, .. },
            ] = pair
            else {
                return None;
            };
            Some(*out)
        })
        .expect("committed exile");
    assert!(operations.iter().any(|operation| matches!(operation,
        Operation::Select { inputs, .. } if inputs.first() == Some(&arrivals))));
}
