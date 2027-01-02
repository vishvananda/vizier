//! A choice among the cards that one player of an earlier loop moved.
use super::bindings::Scope;
use super::each_player_choice::own_share;
use super::whole_visits_tests::{all, applies, compile, loops};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, Register, ValueType};

/// The controller chooses among the exiled cards that each opponent owns. One
/// permission names all chosen cards.
#[test]
fn a_choice_reads_the_own_cards_that_each_player_exiled() {
    let program = compile(
        "Creature — Human",
        "When this creature enters, each opponent exiles the top X cards of their library, where \
         X is the number of differently named lands you control. For each opponent, choose a land \
         card that player owns exiled this way. You may play the chosen cards for as long as they \
         remain exiled.",
    )
    .unwrap();
    let choices: Vec<_> = loops(&program)
        .into_iter()
        .filter(|(_, visit)| applies(visit, ActionKind::ObjectSelection) != 0)
        .collect();
    let [(_, visit)] = choices.as_slice() else {
        panic!("one loop of choices: {program:?}");
    };
    let permits = |operations: &[Operation]| {
        all(operations)
            .into_iter()
            .filter(|operation| matches!(operation, Operation::EmitPlayPermission { .. }))
            .count()
    };
    assert_eq!(permits(visit), 0);
    assert_eq!(permits(&program.operations), 1);
}

/// Only the cards of a noted loop, named for their owner, are the share of the
/// visited player.
#[test]
fn a_share_needs_the_noted_loop_and_its_owner() {
    let printed = |owner: u32, mover: u32| -> ir::ObjectSet {
        serde_json::from_value(serde_json::json!({"kind":"Matching","args":{
            "objects":{"kind":"InZone","args":{"zone":"Exile","objects":{
                "kind":"MovedBy","args":{
                    "result":1,"phase":"After","player":{"kind":"Bound","args":mover}}}}},
            "filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Land"},
                {"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"Bound","args":owner}}}]}
        }}))
        .unwrap()
    };
    let mut scope = Scope {
        loop_player: Some((0, Register::new(0, ValueType::Player))),
        ..Scope::default()
    };
    assert!(own_share(&scope, &printed(0, 0)).is_none(), "no such loop");
    scope.own_card_moves.insert(1);
    assert!(own_share(&scope, &printed(0, 0)).is_some());
    assert!(own_share(&scope, &printed(1, 0)).is_none(), "another owner");
    assert!(own_share(&scope, &printed(0, 1)).is_none(), "another mover");
}
