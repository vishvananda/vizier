//! What the engine or a frame lacks for a number that no owner arm lowers.
//! Each variant has a name, so a refusal states the fact that is absent.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::super::context::NodeCapability;

/// The gap of a number that `lower_int` does not lower in this form.
pub(super) fn gap(expr: &ir::Expr) -> NodeCapability {
    use NodeCapability::{Engine, Slot};
    use ir::Expr as E;
    match expr {
        E::EventHistory {
            measure, window, ..
        } => history(measure, window),
        E::Game(value) => game(value),
        E::DistributionUpTo(..) => Engine("division of less than the number"),
        E::DistributedShare(..) => Engine("share of a division outside its announcement"),
        E::DieResult(..) | E::DieResultAt { .. } => Engine("result of a die roll"),
        E::Dice(..) => Engine("dice roll as a number"),
        E::CountCoinOutcomes { .. } => Engine("coin outcomes of this receipt"),
        E::Primitive { .. } => Engine("rules-defined primitive number"),
        E::AmongPlayers { .. } => Engine("one number over a set of players"),
        E::LargestSharedGroup { .. } => Engine("size of the largest group with a shared value"),
        E::ManaSpentFrom { .. } => Engine("source of the spent mana"),
        E::AsOf { .. } => Engine("number at an earlier moment"),
        E::TurnNumber => Engine("turn number"),
        E::EventActivationX => Engine("record of the X of an activated ability"),
        E::CastX(..) => Engine("record of the X of a cast object"),
        E::ObjectProperty { .. } | E::CountCounters { .. } => {
            Engine("value captured at another moment")
        }
        E::ChosenParity | E::ChosenNumber => Engine("number that a player chose"),
        E::ChosenPowerToughness { .. } => Engine("chosen power and toughness"),
        E::PartySize(..) => Engine("party of another player or after an effect"),
        E::TimesActivatedThisTurn => Engine("activations of an ability this turn"),
        E::ExcessDamage { .. } => Engine("damage beyond lethal damage"),
        E::TimesMutated(..) => Engine("times that this object mutated"),
        E::Earlier { what, .. } => earlier(what),
        E::Stickers { .. } => Engine("no sticker sheets"),
        E::Noted { .. } => Engine("number that an instruction noted"),
        E::DraftNoted { .. } => Engine("number noted during a draft"),
        E::Difference(..) => Engine("difference without a sign"),
        E::DamageBy(..) => Engine("damage that one object dealt"),
        E::AdditionalCostPaid(..) => Engine("times an additional cost was paid"),
        E::ModesChosen(..) => Engine("number of chosen modes"),
        E::TurnsSinceForetold => Engine("turns since a card was foretold"),
        E::ChosenColorsOf(..) => Engine("number of chosen colors"),
        E::ManaOf { .. } => Engine("number of mana symbols that mana has"),
        E::CountersPaid { .. } => Engine("record of the counters paid as a cost"),
        E::SharedValues { .. } => Engine("values that objects share"),
        E::RepeatedCostsUnpaid { .. } => Engine("unpaid repetitions of a cost"),
        E::ActivationCostSymbols(..) => Engine("symbols in an activation cost"),
        E::ClampedDamage(..) => Engine("damage limited by its recipient"),
        E::PerformedTotal(..) => Engine("record of the total that was performed"),
        E::SharingWithAnother { .. } => Engine("objects that share a value with another"),
        E::SurveilKeptOnTop(..) => Engine("cards that a surveil kept on top"),
        E::RequestedDrawCount { .. } => Engine("number of cards that a draw would draw"),
        E::DamagePreventedBy(..) => Engine("amount of prevented damage"),
        E::CountersPlaced { .. } => Engine("record of the counters that an instruction placed"),
        E::EventActivationCountersRemoved { .. } => {
            Engine("record of the counters removed to activate an ability")
        }
        E::CountNameLetter { .. } => Engine("letters in a card name"),
        E::CountDistinctCreatureTypesFrom { .. } => Engine("creature types from a list"),
        E::CountCreatureTypeMatching { .. } => Engine("creature types that match"),
        E::EntryLifePaid(..) => Engine("life paid as the source entered"),
        E::ConvokeCount(..) => Engine("creatures that convoked a spell"),
        // These have owner arms, which name their own refusals.
        E::Votes(..)
        | E::TimesResolvedThisTurn
        | E::BoundValue(..)
        | E::Performed(..)
        | E::Constant(..)
        | E::EventAmount
        | E::AnnouncedX
        | E::StartingLife(..)
        | E::PlayerNumber { .. }
        | E::CountPlayers(..)
        | E::Aggregate { .. }
        | E::CountDistinct { .. }
        | E::CountManaSymbols { .. }
        | E::ManaSpent { .. }
        | E::CountObjects(..)
        | E::Add(..)
        | E::Subtract(..)
        | E::Multiply(..)
        | E::Minimum(..)
        | E::Maximum(..)
        | E::Divide { .. }
        | E::PaidCountersRemoved { .. }
        | E::CountersRemoved(..)
        | E::TimesKicked(..)
        | E::Exponentiate(..)
        | E::AbilitiesAmong { .. }
        | E::Conditional { .. } => Slot("number operand"),
    }
}

fn history(measure: &ir::HistoryMeasure, window: &ir::HistoryWindow) -> NodeCapability {
    use NodeCapability::Engine;
    use ir::HistoryMeasure as M;
    if !matches!(window, ir::HistoryWindow::ThisTurn) {
        return Engine("history of a window other than this turn");
    }
    match measure {
        M::TotalAmount => Engine("history total inside a player loop"),
        M::DistinctSources | M::MostFromOneSource => Engine("damage history by source"),
        M::DistinctCauses => Engine("history of causing abilities"),
        M::Occurrences | M::Property(..) | M::Distinct(_) => Engine("record of this event"),
    }
}

fn game(value: &ir::GameValue) -> NodeCapability {
    use NodeCapability::Engine;
    use ir::GameValue as G;
    match value {
        G::Stake | G::WinningBid => Engine("bidding game"),
        G::LifePaid => Engine("record of the life paid"),
        G::LifeLostThisWay => Engine("record of the life lost by an earlier instruction"),
        G::ManaPaidThisWay => Engine("record of the mana paid by an earlier instruction"),
        G::PlayersWhoLost => Engine("players who lost the game"),
        G::ResolutionsThisTurn => Engine("resolutions of an ability this turn"),
        G::ExcessDamageThisWay => Engine("damage beyond lethal damage"),
        G::ManaLostThisWay => Engine("mana lost by an earlier instruction"),
        G::EachValue => Engine("value of each repetition"),
        G::MostDiscardedThisWay => Engine("greatest number that one player discarded"),
    }
}

fn earlier(what: &ir::EarlierObjects) -> NodeCapability {
    use NodeCapability::Engine;
    use ir::EarlierObjects as O;
    Engine(match what {
        O::Revealed => "measure of cards that an earlier instruction or cost revealed",
        O::Devoured => "record of devoured creatures",
        O::Evidence => "record of the cards exiled as evidence",
        O::Returned => "receipt of a return",
        O::Exiled | O::LastExiled | O::Milled | O::PutInGraveyard | O::LeftGraveyard => {
            "measure of the cards of an earlier move without an arrival record"
        }
        O::Sacrificed | O::Discarded | O::Tapped | O::Countered => {
            "measure of objects that an earlier instruction or cost acted on"
        }
        O::It
        | O::Found
        | O::Unattached
        | O::Selected
        | O::Webslung
        | O::Manifested
        | O::Targeted
        | O::Shuffled
        | O::Entered
        | O::SpellBecame
        | O::CopiedSpell
        | O::Created
        | O::LastCast
        | O::GainedControl
        | O::Conjured
        | O::LastDrawn
        | O::Sought => "measure of an earlier instruction or payment of this kind",
    })
}
