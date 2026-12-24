//! Cost parts that move cards from the top of the payer's library: milling
//! (rule 701.17) and "exile the top N cards of your library". The payer
//! chooses nothing (rule 118.3).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::LibraryTopDestination;

use crate::{AdditionalCostExtension, AdditionalCostSpec};

/// "Mill N cards" and "exile the top N cards of your library" as a cost.
/// `None` is another part.
pub(super) fn part(part: &ir::CostPart) -> Option<AdditionalCostSpec> {
    if let ir::CostPart::Mill { count } = part {
        mill(count)
    } else if let ir::CostPart::Move {
        selections,
        destination,
    } = part
    {
        exile(selections, destination)
    } else {
        None
    }
}

/// "Mill N cards" as a cost.
fn mill(count: &ir::Expr) -> Option<AdditionalCostSpec> {
    move_top(count, LibraryTopDestination::Graveyard)
}

/// "Exile the top N cards of your library" as a cost. `None` is another
/// movement.
fn exile(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<AdditionalCostSpec> {
    let [
        ir::CostObjectSelection {
            choose,
            objects:
                ir::ObjectSet::Take {
                    objects,
                    count,
                    from: ir::SequenceEnd::Top,
                },
        },
    ] = selections
    else {
        return None;
    };
    // The reading states how many of the taken cards move: all of them.
    if let Some(choose) = choose
        && !matches!(
            (choose, count),
            (
                ir::Count::Exactly(ir::Expr::Constant(chosen)),
                ir::Expr::Constant(taken)
            ) if chosen == taken
        )
    {
        return None;
    }
    if !matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Library,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    ) || !takes_every_card(choose.as_ref(), count)
        || !matches!(destination, ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } if arrival.counters.is_empty() && arrival.states.is_empty())
    {
        return None;
    }
    move_top(count, LibraryTopDestination::Exile)
}

/// The top cards are fixed by their order, so a stated number only repeats
/// how many the cost takes. Another number would make the payer choose.
fn takes_every_card(choose: Option<&ir::Count>, taken: &ir::Expr) -> bool {
    let Some(choose) = choose else {
        return true;
    };
    matches!(
        (choose, taken),
        (ir::Count::Exactly(ir::Expr::Constant(chosen)), ir::Expr::Constant(taken))
            if chosen == taken
    )
}

fn move_top(count: &ir::Expr, destination: LibraryTopDestination) -> Option<AdditionalCostSpec> {
    let ir::Expr::Constant(count) = count else {
        return None;
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|count| *count > 0 && *count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)?;
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::MoveLibraryTop { count, destination },
    ))
}
