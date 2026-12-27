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

/// `None` is another body. A count that reads the player, such as "all but
/// the bottom six", has no joint form, and one card of each library has one.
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
    if matches!(count, ir::Expr::Constant(_))
        || result.0 != u32::MAX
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
                result: ir::ResultId(u32::MAX),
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
