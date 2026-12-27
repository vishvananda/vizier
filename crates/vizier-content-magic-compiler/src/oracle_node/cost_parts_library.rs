//! Cost parts that move cards from or to the top of the payer's library:
//! milling (rule 701.17), "exile the top N cards of your library" and "put a
//! card from your hand on top of your library". Only the last lets the payer
//! choose (rule 118.3).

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
        exile(selections, destination).or_else(|| graveyard_to_bottom(selections, destination))
    } else if let ir::CostPart::PlayerAction { player, body } = part {
        hand_card_on_top(player, body)
    } else {
        None
    }
}

/// "Put a card from your hand on top of your library" as a cost: the payer
/// chooses one card of their hand and puts it there. `None` is another
/// action.
fn hand_card_on_top(player: &ir::PlayerRef, body: &ir::Program) -> Option<AdditionalCostSpec> {
    let [choice, movement] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Instruction::Effect {
        result: chosen,
        operation:
            ir::Operation::ChooseObjects {
                player: chooser,
                objects:
                    ir::ObjectSet::Zone {
                        scope:
                            ir::ZoneScope::Players {
                                zone: ir::EventZone::Hand,
                                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                            },
                        kind: ir::ObjectKind::Card,
                        filter: ir::ObjectFilter::Any,
                    },
                count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                constraints,
            },
    } = choice
    else {
        return None;
    };
    let ir::Instruction::Effect {
        result: _,
        operation:
            ir::Operation::Move {
                objects: ir::ObjectSet::Selected(moved),
                destination:
                    ir::MovementDestination::Library {
                        position: ir::LibraryPosition::Top,
                        order: ir::MovementOrder::DestinationDefault,
                        arrival,
                    },
                qualifiers,
            },
    } = movement
    else {
        return None;
    };
    (matches!(player, ir::PlayerRef::AbilityController)
        && matches!(chooser, ir::PlayerRef::AbilityController)
        && constraints.is_empty()
        && moved.0 == chosen.0
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then_some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::PutHandCardOnLibraryTop,
    ))
}

/// "Put three cards from your graveyard on the bottom of your library" and
/// "put this card from your graveyard on the bottom of your library" as a
/// cost. `None` is another movement.
fn graveyard_to_bottom(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<AdditionalCostSpec> {
    let ir::MovementDestination::Library {
        position: ir::LibraryPosition::Bottom,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [ir::CostObjectSelection { choose, objects }] = selections else {
        return None;
    };
    let (count, source) =
        if choose.is_none() && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
            (1, true)
        } else if let Some(ir::Count::Exactly(ir::Expr::Constant(count))) = choose
            && matches!(
                objects,
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Players {
                        zone: ir::EventZone::Graveyard,
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    },
                    kind: ir::ObjectKind::Card,
                    filter: ir::ObjectFilter::Any,
                }
            )
        {
            (
                u16::try_from(*count).ok().filter(|count| *count > 0)?,
                false,
            )
        } else {
            return None;
        };
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::GraveyardCardsToLibraryBottom { count, source },
    ))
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
