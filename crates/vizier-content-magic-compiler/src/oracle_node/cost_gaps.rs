//! Names for the cost parts that no payment stage can take.
use oracle_ir_grammar::model::ir;

use super::context::NodeCapability;

/// The gap for a keyword cost with parts that its payment has no place for:
/// `FaceDefinition::madness_cost` and its siblings are one cost expression,
/// and `SquadCost` and `ReplicateCost` have two forms each.
pub(super) fn declared(cost: &ir::Cost) -> NodeCapability {
    if let [part] = cost.parts.as_slice()
        && let engine @ NodeCapability::Engine(_) = printed(part)
    {
        return engine;
    }
    NodeCapability::Engine("a keyword cost with parts that its payment does not hold")
}

/// The gap for a part of an activation or casting cost. `Engine` names a part
/// that no `AdditionalCostDefinition` states, so the payment planner has no
/// arm for it. `Slot` names a part that the engine pays in another form or
/// context.
pub(super) fn printed(part: &ir::CostPart) -> NodeCapability {
    let engine = match part {
        ir::CostPart::Keyword {
            action: ir::CostKeyword::Forage,
            ..
        } => "a forage cost part",
        ir::CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            amount: Some(ir::Expr::AnnouncedX),
        } => "a blight count that X fixes",
        ir::CostPart::SinglePlayersCards(part)
            if matches!(
                part.as_ref(),
                ir::CostPart::Move {
                    destination: ir::MovementDestination::Library { .. },
                    ..
                }
            ) =>
        {
            "a cost part that puts cards into a library"
        }
        // The payer announces X (`pending_variable`); no cost states it from
        // the game.
        ir::CostPart::ManaWithX { .. } => "a mana X that the game defines",
        ir::CostPart::Mill { .. } => "a mill cost part of a count that X or the game fixes",
        ir::CostPart::Draw { .. } => "a draw cost part",
        ir::CostPart::PlayerAction { .. } | ir::CostPart::EachPlayerAction { .. } => {
            "a cost part that a player performs"
        }
        ir::CostPart::ObjectAction { .. } => "a cost part that acts on objects",
        ir::CostPart::ExiledToGraveyard(..) => "a cost part that moves an exiled card",
        ir::CostPart::Unattach(..) | ir::CostPart::UnattachFrom { .. } => "an unattach cost part",
        ir::CostPart::Reveal { .. }
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::RevealTop(..) => "a reveal cost part beyond forecast",
        ir::CostPart::Unspecialize(..) => "an unspecialize cost part",
        ir::CostPart::MoveCounters { .. } => "a counter movement cost part",
        ir::CostPart::ManaCostOf(..) => "a mana cost that payment reads from an object",
        ir::CostPart::ManaCostReduced { .. } | ir::CostPart::ManaReducedForEach { .. } => {
            "a mana cost that payment reduces"
        }
        ir::CostPart::ManaFromTreasure(..) => "a cost part that restricts its mana source",
        ir::CostPart::SpendPrintedResource { .. } => "a printed resource cost part",
        ir::CostPart::LifeEqualToOwnManaValue | ir::CostPart::EnergyEqualToOwnManaValue => {
            "a cost amount that reads the game state"
        }
        ir::CostPart::ShuffleFromHand => "a shuffle cost part",
        ir::CostPart::PlayFromTop(..) => "a cost part that plays from the library",
        ir::CostPart::Behold { .. }
        | ir::CostPart::BeholdAndExile(..)
        | ir::CostPart::Keyword { .. }
        | ir::CostPart::Exert(..)
        | ir::CostPart::Teamwork(..)
        | ir::CostPart::Waterbend(..)
        | ir::CostPart::WaterbendX { .. }
        | ir::CostPart::PutCounters(..)
        | ir::CostPart::RemoveCounters { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Repeated { .. }
        | ir::CostPart::ManaAnyNumberOfTimes(..)
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::EnergyOneOrMore
        | ir::CostPart::Energy(..)
        | ir::CostPart::SinglePlayersCards(..)
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Choice(..)
        | ir::CostPart::Move { .. }
        | ir::CostPart::Mana(..)
        | ir::CostPart::TapSymbol
        | ir::CostPart::Life(..)
        | ir::CostPart::Sacrifice { .. }
        | ir::CostPart::Discard { .. }
        | ir::CostPart::DiscardHand
        | ir::CostPart::ChangeTapState { .. }
        | ir::CostPart::Constrained { .. } => return NodeCapability::Slot(partial(part)),
    };
    NodeCapability::Engine(engine)
}

/// The slot of a part that the engine pays in some other form or context.
fn partial(part: &ir::CostPart) -> &'static str {
    match part {
        ir::CostPart::Behold { .. } | ir::CostPart::BeholdAndExile(..) => "behold as this cost",
        ir::CostPart::Keyword { .. } | ir::CostPart::Exert(..) => "keyword action as a cost",
        ir::CostPart::Teamwork(..) => "teamwork as this cost",
        ir::CostPart::Waterbend(..) | ir::CostPart::WaterbendX { .. } => "waterbend as this cost",
        ir::CostPart::PutCounters(..) => "put counters as this cost",
        ir::CostPart::RemoveCounters { .. } => "remove counters as this cost",
        ir::CostPart::Primitive { .. } => "untyped cost",
        ir::CostPart::Repeated { .. } | ir::CostPart::ManaAnyNumberOfTimes(..) => "repeated cost",
        ir::CostPart::ManaWithX { .. } | ir::CostPart::ManaXBounded { .. } => {
            "defined or bounded X as this cost"
        }
        ir::CostPart::EnergyOneOrMore | ir::CostPart::Energy(..) => "energy amount as this cost",
        ir::CostPart::SinglePlayersCards(..) => "cards of one player as a cost",
        ir::CostPart::Loyalty(..) => "loyalty outside a loyalty cost",
        ir::CostPart::Choice(..) => "alternatives as this cost",
        ir::CostPart::Move { .. } => "object movement as this cost",
        ir::CostPart::Mana(..) | ir::CostPart::TapSymbol | ir::CostPart::Life(..) => {
            "mana, tap or life in this context"
        }
        ir::CostPart::Sacrifice { .. }
        | ir::CostPart::Discard { .. }
        | ir::CostPart::DiscardHand
        | ir::CostPart::ChangeTapState { .. }
        | ir::CostPart::Constrained { .. } => "object cost in this context",
        ir::CostPart::Mill { .. }
        | ir::CostPart::Draw { .. }
        | ir::CostPart::PlayerAction { .. }
        | ir::CostPart::EachPlayerAction { .. }
        | ir::CostPart::ObjectAction { .. }
        | ir::CostPart::ExiledToGraveyard(..)
        | ir::CostPart::Unattach(..)
        | ir::CostPart::UnattachFrom { .. }
        | ir::CostPart::Reveal { .. }
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::RevealTop(..)
        | ir::CostPart::Unspecialize(..)
        | ir::CostPart::MoveCounters { .. }
        | ir::CostPart::ManaCostOf(..)
        | ir::CostPart::ManaCostReduced { .. }
        | ir::CostPart::ManaReducedForEach { .. }
        | ir::CostPart::ManaFromTreasure(..)
        | ir::CostPart::SpendPrintedResource { .. }
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::EnergyEqualToOwnManaValue
        | ir::CostPart::ShuffleFromHand
        | ir::CostPart::PlayFromTop(..) => "cost part",
    }
}

/// The gap for an offer that no payment stage takes together with its payer
/// and its consequence.
pub(super) fn offered(cost: &ir::Cost) -> NodeCapability {
    let [part] = cost.parts.as_slice() else {
        return NodeCapability::Engine("parts of one payment that can use up each other");
    };
    NodeCapability::Engine(match part {
        ir::CostPart::Mana(..)
        | ir::CostPart::ManaWithX { .. }
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::ManaCostOf(..)
        | ir::CostPart::ManaCostReduced { .. }
        | ir::CostPart::ManaReducedForEach { .. }
        | ir::CostPart::ManaFromTreasure(..) => "this mana cost paid as an ability resolves",
        ir::CostPart::Repeated { .. } | ir::CostPart::ManaAnyNumberOfTimes(..) => {
            "a payment repeated a chosen number of times"
        }
        ir::CostPart::Sacrifice { .. } => "a sacrifice by this payer as a payment",
        ir::CostPart::Discard { .. } | ir::CostPart::DiscardHand => {
            "a discard by this payer as a payment"
        }
        ir::CostPart::Move { .. } => "a payment that moves these objects",
        ir::CostPart::Life(..) => "a life payment by this payer",
        ir::CostPart::Energy(..)
        | ir::CostPart::EnergyOneOrMore
        | ir::CostPart::EnergyEqualToOwnManaValue => {
            "a chosen or computed amount of energy paid as an ability resolves"
        }
        ir::CostPart::Behold { .. } | ir::CostPart::BeholdAndExile(..) => {
            "this behold paid as an ability resolves"
        }
        ir::CostPart::Keyword { .. } | ir::CostPart::Exert(..) => {
            "this keyword action paid as an ability resolves"
        }
        ir::CostPart::Choice(..) => "a choice between these payments",
        ir::CostPart::Reveal { .. }
        | ir::CostPart::RevealTop(..)
        | ir::CostPart::RevealChoice(..) => "a reveal of a chosen number of cards as a payment",
        ir::CostPart::PlayerAction { .. }
        | ir::CostPart::EachPlayerAction { .. }
        | ir::CostPart::ObjectAction { .. } => "no possibility test of this payment action",
        ir::CostPart::Unspecialize(..) => "an unspecialize payment",
        ir::CostPart::RemoveCounters { .. } => "a counter chosen from a permanent as a payment",
        ir::CostPart::MoveCounters { .. } => "counters moved as a payment",
        ir::CostPart::Unattach(..) | ir::CostPart::UnattachFrom { .. } => {
            "an unattach paid as an ability resolves"
        }
        ir::CostPart::ExiledToGraveyard(..) => "an exiled card moved as a payment",
        ir::CostPart::PutCounters(..) => "counters that another player puts as a payment",
        ir::CostPart::TapSymbol
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Draw { .. }
        | ir::CostPart::Mill { .. }
        | ir::CostPart::ChangeTapState { .. }
        | ir::CostPart::Constrained { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Waterbend(..)
        | ir::CostPart::WaterbendX { .. }
        | ir::CostPart::Teamwork(..)
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::ShuffleFromHand
        | ir::CostPart::PlayFromTop(..)
        | ir::CostPart::SinglePlayersCards(..)
        | ir::CostPart::SpendPrintedResource { .. } => "this cost part paid as an ability resolves",
    })
}
