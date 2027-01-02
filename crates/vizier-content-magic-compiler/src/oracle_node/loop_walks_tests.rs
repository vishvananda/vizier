//! Walks of each player's own library, and the numbers that a joint shuffle
//! keeps for each player.
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{
    ActionKind, Capability, Operation, ProposalKind, QueryKind, SelectorKind,
    TALLIED_PLAYERS_CAPTURE,
};

use super::super::bindings::{Resolution, Scope};
use super::super::body::lower_program;
use super::super::context::{Lowering, NodeCapability};
use super::super::whole_visits_tests::{all, applies, compile};

/// A walk in each opponent's library, whose cards go to the graveyards.
fn walks() -> Value {
    json!({"instructions": [{"kind":"ForEachPlayer","args":{
        "binding":0,
        "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
        "starting_with":null,"in_chosen_direction":false,
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"RevealUntil","args":{
                "library":{"kind":"Bound","args":0},
                "filter":{"kind":"CardType","args":"Land"},
                "count":{"kind":"Constant","args":1},"at_most":null
            }}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{
                "objects":{"kind":"InZone","args":{"objects":{"kind":"Observed","args":0},"zone":"Library"}},
                "destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"qualifiers":[]
            }}}}
        ]}
    }}]})
}

/// A shuffle of every hand, and then one draw for each card that `counted`
/// names.
fn restock(counted: &Value) -> Value {
    let each = |body: Value| {
        json!({"kind":"ForEachPlayer","args":{
            "binding":0,"players":{"kind":"All"},
            "starting_with":null,"in_chosen_direction":false,
            "body":{"instructions":[body]}
        }})
    };
    let visited = json!({"kind":"One","args":{"kind":"Bound","args":0}});
    json!({"instructions":[
        each(json!({"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Zone","args":{
                "scope":{"Players":{"players":visited.clone(),"zone":"Hand"}},
                "kind":"Card","filter":{"kind":"Any"}
            }},
            "destination":{"Library":{
                "position":"Shuffled","order":"DestinationDefault",
                "arrival":{"counters":[],"states":[]}
            }},
            "qualifiers":[]
        }}}})),
        each(json!({"kind":"Effect","args":{"result":1,"operation":{"kind":"Draw","args":{
            "players":visited,"amount":{"kind":"CountObjects","args":counted}
        }}}}))
    ]})
}

fn lower(value: Value, scope: &mut Scope) -> Result<(), super::super::context::Refused> {
    let body: ir::Program = serde_json::from_value(value).unwrap();
    lower_program(&mut Lowering::default(), scope, &body)
}

fn fresh_scope() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    scope.emitter.begin_body();
    scope
}

/// The place of the one operation of the block that holds such an operation.
fn place(block: &[Operation], wanted: impl Fn(&Operation) -> bool) -> usize {
    let mut found = block.iter().enumerate().filter(|(_, operation)| {
        all(std::slice::from_ref(*operation))
            .into_iter()
            .any(&wanted)
    });
    let (Some((at, _)), None) = (found.next(), found.next()) else {
        panic!("one operation of {block:#?}");
    };
    at
}

fn moves(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )
}

fn queries(wanted: QueryKind) -> impl Fn(&Operation) -> bool {
    move |operation| matches!(operation, Operation::Query { kind, .. } if *kind == wanted)
}

#[test]
fn the_cards_of_all_walks_move_at_once() {
    let text = "each opponent reveals cards from the top of their library until they reveal a land \
                card, then puts those cards into their graveyard.";
    for prefix in [
        "Each",
        "Draw a card. Each",
        // The cursor commits the shuffles before the walks.
        "Each player shuffles their hand into their library. Each",
    ] {
        let text = format!("{prefix}{}", text.trim_start_matches("each"));
        let program = compile("Sorcery", &text).unwrap();
        let block = &program.operations;
        let walk = place(block, |operation| {
            matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::TopObjectsThroughMatch,
                    ..
                }
            )
        });
        assert!(matches!(block[walk], Operation::ForEach { .. }), "{text}");
        let after = &block[walk + 1..];
        let shown = place(after, |operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        });
        // One move takes the cards of all walks.
        let moved = place(after, |operation| {
            applies(
                std::slice::from_ref(operation),
                ActionKind::ObjectSetZoneChange,
            ) == 1
        });
        assert!(shown < moved, "{text}");
        assert!(
            matches!(after[moved], Operation::ApplyAction { .. }),
            "{text}"
        );
    }
}

/// The revealed cards of all walks are one public set for later instructions
/// of the same program too: the controller takes one card of it, and each
/// owner arranges the other ones in a graveyard (rule 404.3).
#[test]
fn a_later_instruction_reads_the_cards_of_all_walks() {
    let program = compile(
        "Scheme",
        "When you set this scheme in motion, each opponent reveals cards from the top of their \
         library until they reveal a creature card. Choose one of the revealed creature cards and \
         put it onto the battlefield under your control. Put all other cards revealed this way \
         into their owners' graveyards.",
    )
    .unwrap();
    let block = &program.operations;
    let taken = place(block, moves);
    let arranged = place(block, |operation| {
        applies(
            std::slice::from_ref(operation),
            ActionKind::PlayersObjectSelection,
        ) == 1
    });
    let rest = place(block, |operation| {
        applies(
            std::slice::from_ref(operation),
            ActionKind::ObjectSetZoneChange,
        ) == 1
    });
    assert!(taken < arranged && arranged < rest);
}

#[test]
fn a_walk_names_the_visited_library_and_its_own_cards() {
    assert!(lower(walks(), &mut fresh_scope()).is_ok());

    let body = "/instructions/0/args/body/instructions";
    for (path, near_miss) in [
        ("0/args/operation/args/library/args", json!(1)),
        ("1/args/operation/args/objects/args/objects/args", json!(1)),
    ] {
        let mut value = walks();
        *value.pointer_mut(&format!("{body}/{path}")).unwrap() = near_miss;
        assert!(lower(value, &mut fresh_scope()).is_err(), "{path}");
    }

    // An action whose owner bypasses the instruction cursor must still refuse.
    let mut scope = fresh_scope();
    let player = scope.controller();
    let amount = scope.emitter.constant(1);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::MayDrawCards));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::MayDrawCards,
        inputs: vec![player, amount],
        continuation_slot: None,
        item_bound: 1,
    });
    let body: ir::Program = serde_json::from_value(walks()).unwrap();
    let mut lowering = Lowering::default();
    assert!(lower_program(&mut lowering, &mut scope, &body).is_err());
    assert!(lowering.into_refusals().iter().any(|refusal| {
        refusal.capability
            == NodeCapability::Engine("zone order after an earlier instruction of the program")
    }));
}

#[test]
fn a_joint_shuffle_keeps_a_public_number_for_each_player() {
    let program = compile(
        "Sorcery",
        "Each player shuffles the cards from their hand into their library, then draws that many \
         cards. You gain 1 life.",
    )
    .unwrap();
    let block = &program.operations;
    let moved = place(block, moves);
    assert!(matches!(block[moved], Operation::Simultaneous { .. }));
    let shuffled = place(block, |operation| {
        applies(std::slice::from_ref(operation), ActionKind::ShuffleLibrary) == 1
    });
    let kept = place(block, queries(QueryKind::PlayerCopies));
    let drawn = place(block, queries(QueryKind::PlayerCount));
    assert!(moved < shuffled && shuffled < kept && kept < drawn);
    // A later wait holds the number, and no card that the library hides.
    assert!(!all(&block[drawn..]).into_iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::ObjectsInSetOwnedByPlayer,
            ..
        }
    )));
    // Nothing reads the number of a last instruction.
    let alone = compile(
        "Sorcery",
        "Each player shuffles all permanents they own into their library.",
    )
    .unwrap();
    assert!(
        !alone
            .captures
            .iter()
            .any(|capture| capture.tag == TALLIED_PLAYERS_CAPTURE)
    );
}

#[test]
fn only_the_number_of_hidden_cards_is_known() {
    let own = json!({"kind":"MovedBy","args":{
        "result":0,"phase":"Before","player":{"kind":"Bound","args":0}
    }});
    assert!(lower(restock(&own), &mut fresh_scope()).is_ok());
    // No player knows which of the other players' cards were creature cards.
    let creatures = json!({"kind":"Matching","args":{
        "objects":own,"filter":{"kind":"CardType","args":"Creature"}
    }});
    assert!(lower(restock(&creatures), &mut fresh_scope()).is_err());
    let mut other = own;
    other["args"]["result"] = json!(7);
    assert!(lower(restock(&other), &mut fresh_scope()).is_err());
}
