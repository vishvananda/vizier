//! "Each player exiles cards of their own library face down": each player's
//! cards are read in that player's visit, and then one action exiles all of
//! them at once (rule 608.2f).

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering};
use super::each_player_choice;

/// The name of the gathered cards. No instruction of a card has this result.
const GATHERED: ir::ResultId = ir::ResultId(u32::MAX - 2);

/// A named result denotes the arrivals of the whole batch. A later look
/// permission must bind to the very same move as the permission to play.
/// Unnamed fixed counts keep their existing joint lowering.
///
/// Work: one visit of each player over that player's library, and one move of
/// the gathered cards.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: taken @ ir::ObjectSet::Take { objects, count, .. },
                    destination:
                        destination @ ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceDown,
                            ..
                        },
                    qualifiers,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if (matches!(count, ir::Expr::Constant(_)) && result.0 == u32::MAX)
        || !qualifiers.is_empty()
        || !is_library_of(objects, binding)
    {
        return None;
    }
    let gathered =
        each_player_choice::gather_by_player(lowering, scope, domain, |lowering, scope, item| {
            each_player_choice::visit_set(lowering, scope, (binding, item), taken)
        });
    Some(gathered.and_then(|cards| {
        scope
            .selections
            .insert(GATHERED.0, (cards, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
        let exile = ir::Program {
            instructions: vec![ir::Instruction::Effect {
                operation: ir::Operation::Move {
                    objects: ir::ObjectSet::Selected(GATHERED),
                    destination: destination.clone(),
                    qualifiers: Vec::new(),
                },
                result: result.clone(),
            }],
        };
        lowering.field("body", |lowering| lower_program(lowering, scope, &exile))
    }))
}

fn is_library_of(set: &ir::ObjectSet, binding: u32) -> bool {
    matches!(
        set,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(owner)),
            },
            ..
        } if owner.0 == binding
    )
}

#[test]
fn gathered_library_exile_binds_look_and_play_to_one_arrival_set() {
    use super::bindings::Resolution;
    use serde_json::json;
    use vizier_rules::{GrantMana, Operation, PlayActions, ProgramKind, ProposalKind};

    let arrivals = json!({"kind":"Transition","args":{"result":7,"phase":"After"}});
    let viewer = json!({"kind":"One","args":{"kind":"AbilityController"}});
    let taken = json!({"kind":"Take","args":{
        "objects":{"kind":"Zone","args":{
            "kind":"Card","filter":{"kind":"Any"},
            "scope":{"Players":{"zone":"Library","players":{
                "kind":"One","args":{"kind":"Bound","args":0}
            }}}
        }},
        "count":{"kind":"Constant","args":1},"from":"Bottom"
    }});
    let mut body = json!({"instructions":[
        {"kind":"ForEachPlayer","args":{
            "binding":0,"players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
            "starting_with":null,"in_chosen_direction":false,
            "body":{"instructions":[{"kind":"Effect","args":{
                "result":7,"operation":{"kind":"Move","args":{
                    "objects":taken,"qualifiers":[],
                    "destination":{"Exile":{"visibility":"FaceDown",
                        "arrival":{"counters":[],"states":[]}}}
                }}
            }}]}
        }},
        {"kind":"Effect","args":{"result":u32::MAX,"operation":{
            "kind":"CreateContinuousEffect","args":{
                "affected":{"Players":viewer},"source":{"kind":"Source"},
                "evaluation":"LiveObjects","duration":{"WhileAnyExiled":arrivals},
                "changes":[
                    {"kind":"PlayerRule","args":{"Visibility":{
                        "objects":arrivals,"audience":"AffectedPlayer"
                    }}},
                    {"kind":"PlayerRule","args":{"PlayPermission":{
                        "action":"CastSpell","cards":arrivals,"origins":["Exile"],
                        "filter":{"kind":"CardType","args":"Creature"},
                        "cast_effects":null,"counter_payment":null,
                        "terms":{"cast_filter":null,"condition":null,"cost":"Normal",
                            "during":null,"effects":[],"face_down":null,"flash":false,
                            "into_exile":false,"limit":null,"may_look":false,
                            "spend_as":"AnyColor","then":null}
                    }}}
                ]
            }
        }}}
    ]});
    let compile = |value| {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        let program: ir::Program = serde_json::from_value(value).unwrap();
        lower_program(&mut Lowering::default(), &mut scope, &program)
            .map(|()| scope.emitter.finish(ProgramKind::Resolution))
    };
    let lowered = compile(body.clone()).unwrap();
    let mut moves = lowered.operations.iter().filter_map(|op| {
        if let Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::ZoneMove,
            inputs,
        } = op
        {
            return Some((*out, inputs));
        }
        None
    });
    let (receipt, operands) = moves.next().unwrap();
    assert!(moves.next().is_none());
    let tag = vizier_rules::zone_move_arrivals_capture(receipt)
        .unwrap()
        .tag;
    let cards = lowered.operations.iter().find_map(|op| {
        if let Operation::LoadCapture { out, capture_tag } = op
            && *capture_tag == tag
        {
            return Some(*out);
        }
        None
    });
    assert!(lowered.operations.iter().any(|op| matches!(op,
        Operation::EmitPlayPermission { permission, inputs, .. }
            if permission.actions == PlayActions::Spells
                && permission.terms.mana == GrantMana::AnyColor
                && inputs.first().copied() == cards
                && inputs.get(1) == operands.get(5)
                && operands.get(2) == operands.get(5))));
    body["instructions"][1]["args"]["operation"]["args"]["changes"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    assert!(
        compile(body).is_err(),
        "an unseen card must not become playable"
    );
}
