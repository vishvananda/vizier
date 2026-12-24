//! Procedures that this area cannot run, by the engine part that each needs.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The part that is absent for an operation that no owner can lower yet. The
/// votes, piles and repeated payments are named by `missing`.
pub(super) fn absent_part(operation: &ir::Operation) -> &'static str {
    if matches!(operation, ir::Operation::DraftFromSpellbook { .. }) {
        return "draft from a spellbook that no pinned source lists";
    }
    if matches!(operation, ir::Operation::RetargetEach { .. }) {
        return "new targets for each of several stack objects";
    }
    // The engine distributes at resolution only as the whole program of one
    // ability, which the body owner reads before this point.
    if let ir::Operation::DistributeCounters { any_number, .. } = operation {
        return if *any_number {
            "counters distributed at resolution beside other instructions or objects"
        } else {
            "counters distributed at resolution among a bounded number of objects"
        };
    }
    if let ir::Operation::PutCountersEach { up_to, .. } = operation {
        return if *up_to {
            "choosing how many counters each object gets"
        } else {
            "a counter number read from each recipient"
        };
    }
    // The instruction owner takes a search. One that reaches this owner
    // stands where no continuation can resume it.
    if matches!(operation, ir::Operation::Search { .. }) {
        return "decision within a sequence";
    }
    // Rule 904: a face-down scheme deck in the command zone and an archenemy
    // who sets its top card in motion.
    if matches!(operation, ir::Operation::AbandonScheme { .. }) {
        return "no scheme deck";
    }
    // Rule 901: a planar deck in the command zone, a face-up plane and the
    // planar die.
    if matches!(
        operation,
        ir::Operation::PlanarRevealAndPlaneswalk { .. }
            | ir::Operation::SearchPlanarDeck { .. }
            | ir::Operation::ShufflePlanarDeck { .. }
            | ir::Operation::PlaneswalkToSearchedPlane { .. }
            | ir::Operation::ChoosePlaneAffiliations { .. }
            | ir::Operation::ChooseRevealThenJoinPlaneAffiliations { .. }
            | ir::Operation::CollectPlayerSuggestions { .. }
    ) {
        return "no planar deck";
    }
    // Rule 123: the stickers of each player's chosen sheets.
    if matches!(
        operation,
        ir::Operation::PutSticker { .. } | ir::Operation::PutStickers { .. }
    ) {
        return "no sticker sheets";
    }
    // Rule 727: every card goes back and a new game starts inside the
    // resolution.
    if matches!(operation, ir::Operation::RestartGame { .. }) {
        return "no procedure that restarts the game";
    }
    // Rule 729: the engine starts the subgame of an ability, but not one that
    // asks for agreement or keeps objects in the main game.
    if matches!(operation, ir::Operation::StartSubgame { .. }) {
        return "no subgame with consent or retained objects";
    }
    if matches!(
        operation,
        ir::Operation::PerformPhysicalAction { .. }
            | ir::Operation::ChooseFavoriteArt { .. }
            | ir::Operation::SearchForFavoriteArt { .. }
            | ir::Operation::GiftOutsideCard { .. }
    ) {
        return "no action at the physical table";
    }
    if matches!(operation, ir::Operation::BecomeHeadChef { .. }) {
        return "no head chef designation";
    }
    if matches!(
        operation,
        ir::Operation::JoinRavnicanGuildFromEventSpell { .. }
    ) {
        return "no guild of a player";
    }
    if matches!(operation, ir::Operation::GainPrintedResource { .. }) {
        return "no printed symbol resource of a player";
    }
    // A boon is a delayed trigger of a player that lasts until its uses are
    // spent (a digital card mechanic).
    if let ir::Operation::CreateBoon { actor, times, .. } = operation {
        return boon_gap(actor, times);
    }
    // A return that the exile before it does not pair with.
    if matches!(
        operation,
        ir::Operation::ReturnAfter {
            duration: ir::Duration::UntilEvent(_),
            ..
        }
    ) {
        return "temporary exile that ends at an event other than the source leaving";
    }
    if matches!(operation, ir::Operation::ReturnAfter { .. }) {
        return "temporary exile that is not a face-up exile until the source leaves";
    }
    missing(operation)
}

/// What the engine lacks for a vote that reaches the lowering of one player's
/// operation, for a hidden choice or for a repeated payment.
pub(super) fn missing(operation: &ir::Operation) -> &'static str {
    if matches!(operation, ir::Operation::RevealChoices { .. }) {
        return "no hidden choices that are revealed together";
    }
    if let ir::Operation::Vote { secret, .. } = operation {
        return if *secret {
            "no hidden ballot before the votes are revealed"
        } else {
            "no vote outside turn order from the controller"
        };
    }
    "no repeated payment counted during a resolution"
}

/// What the engine lacks for "pay any amount" outside the offers that it has.
pub(super) fn any_amount(resource: ir::PaidResource) -> &'static str {
    match resource {
        ir::PaidResource::Energy => "no amount of energy chosen during a resolution",
        ir::PaidResource::Mana => "no amount of mana chosen by this payer during a resolution",
        ir::PaidResource::Life => "no amount of life chosen here",
    }
}

/// What the engine lacks for each procedure that has no owner. `None` is an
/// operation whose refusal another area states.
pub(super) fn unrun(operation: &ir::Operation) -> Option<&'static str> {
    use ir::Operation as O;
    let gap = if let O::JoinResults { .. } = operation {
        "one receipt for the results of alternative branches"
    } else if let O::ChoosePowerToughness { .. } = operation {
        "no choice among printed pairs of power and toughness"
    } else if let O::TakeSpell { .. } = operation {
        "no control change of a spell on the stack"
    } else if let O::SetX { .. } = operation {
        "no X that an effect gives to a spell or ability"
    } else if let O::LimitX { .. } = operation {
        "no limit on an announced X that the body states"
    } else if let O::Bid { .. } = operation {
        "no round of bids"
    } else if let O::Guess { .. } = operation {
        "no hidden choice that another player guesses"
    } else if let O::RedistributeLife(..) = operation {
        "no redistribution of life totals"
    } else if let O::FightEach { .. } = operation {
        "no fight of many pairs at one time"
    } else if let O::EachPlayer { .. } = operation {
        "no action that each player of a set takes as itself"
    } else if let O::EachObject { .. } = operation {
        "no instruction repeated for each object of a set"
    } else if let O::EachNumber { .. } = operation {
        "no instruction repeated for each number of a range"
    } else if let O::Populate { .. } = operation {
        "populate with a change to how the token enters"
    } else if let O::ReduceSpeed { .. } = operation {
        "no reduction of speed"
    } else if let O::ChooseDefender { .. } = operation {
        "no choice of a defending player or planeswalker by an effect"
    } else if let O::CreateTriggerRule { .. } = operation {
        "no temporary change to how often abilities trigger"
    } else if let O::ChooseOracleDefinitionAtRandom { .. } | O::CopyOracleDefinition { .. } =
        operation
    {
        "no card definition drawn from the whole card pool"
    } else if let O::CopyEach { .. } = operation {
        "no copy of each of several objects that are chosen at resolution"
    } else if let O::TurnFaceDownAs { .. } = operation {
        "no face-down turn with characteristics that the effect states"
    } else if let O::ActivateMatchingAbilitiesInResolution { .. } = operation {
        "no activation of abilities that an effect orders"
    } else if let O::DraftExternalLoyaltyAbilities { .. } = operation {
        "draft needs card data that no pinned source has"
    } else {
        return None;
    };
    Some(gap)
}

/// The part that the delayed trigger of this boon lacks.
fn boon_gap(actor: &ir::PlayerSet, times: &ir::Expr) -> &'static str {
    if !matches!(times, ir::Expr::Constant(1)) {
        return "no delayed trigger with a number of uses";
    }
    if !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        return "no delayed trigger that another player controls";
    }
    "no boon that a card can ask about"
}
