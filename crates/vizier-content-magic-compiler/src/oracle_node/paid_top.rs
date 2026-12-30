//! The bounded top-card reveal whose paid branch reads that card's value.
use super::{Payment, ir};

pub(super) fn guarded(pair: &Payment<'_>) -> bool {
    if !pair.optional
        || pair.negated
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || !pair.otherwise.instructions.is_empty()
    {
        return false;
    }
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = pair.cost.parts.as_slice()
    else {
        return false;
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::Reveal { objects },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let ir::ObjectSet::Take {
        objects: pile,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return false;
    };
    if !matches!(
        pile.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Library,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    ) {
        return false;
    }
    matches!(pair.then.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::LoseLife {
                amount: ir::Expr::ObjectProperty {
                    object, property: ir::Property::ManaValue,
                    information: ir::Information::CurrentOrLastKnown,
                }, ..
            }, ..
        }] if crate::oracle_node::library_top::controller_top_query(object))
}
