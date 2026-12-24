//! The engine gap of each replaced event that no replacement owner lowers.
//! A refusal names what the engine would need, not the slot that refused.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::super::context::NodeCapability;

/// The gap of an event of any form.
pub(super) fn event(event: &ir::ReplacementEvent) -> NodeCapability {
    use ir::ReplacementEvent as Event;
    match event {
        Event::Player { event, .. } => player(*event),
        Event::Object { event, .. } => object(*event),
        Event::Enter { .. } => NodeCapability::Engine("no replacement of another entry"),
        Event::Damage(..) => NodeCapability::Engine("no damage rule for these operands"),
        Event::Either(..) => NodeCapability::Engine("no replacement of alternative events"),
        Event::ZoneChange { .. } => {
            NodeCapability::Engine("no replacement of this zone change and destination")
        }
        Event::Primitive { .. } => NodeCapability::Engine("no replacement of a primitive event"),
        Event::EachPoint(..) => NodeCapability::Engine("no replacement of each point of an amount"),
        Event::Measured { .. } => {
            NodeCapability::Engine("no replacement that reads the pending amount")
        }
        Event::Tokens { .. } => NodeCapability::Engine("no replacement of token creation"),
        Event::Counters { .. } => NodeCapability::Engine("no replacement of counter placement"),
        Event::ProduceMana { .. } => NodeCapability::Engine("no replacement of this mana event"),
        Event::FirstEachTurn(..) => {
            NodeCapability::Engine("no replacement of the first event each turn")
        }
        Event::Discard { .. } => {
            NodeCapability::Engine("no discard replacement by cause, card or destination")
        }
        Event::CopySpell { .. } => NodeCapability::Engine("no replacement of spell copying"),
        Event::Countered { .. } => NodeCapability::Engine("no replacement of countering"),
        Event::DrawCausedBy { .. } => {
            NodeCapability::Engine("no replacement of a draw by its cause")
        }
        Event::ProduceColor { .. } => NodeCapability::Engine("no replacement of a produced color"),
        Event::Caused { .. } => NodeCapability::Engine("no replacement by the cause of an event"),
        Event::PutOntoBattlefield { .. } => {
            NodeCapability::Engine("no replacement of putting onto the battlefield")
        }
    }
}

/// The gap of an instruction that the source performs as it enters and that no
/// entry program holds. The entry changes of a program are tapped and counters
/// on the entering object, and its questions are an offer and a value.
pub(super) fn entry_operation(operation: &ir::Operation) -> NodeCapability {
    use ir::Operation as Op;
    NodeCapability::Engine(if matches!(operation, Op::PayAnyAmount { .. }) {
        "no entry payment of this amount or by this player"
    } else if matches!(operation, Op::ChooseObjects { .. }) {
        "no object chosen and linked as a permanent enters"
    } else if matches!(operation, Op::Note(..)) {
        "no noted value of an entering permanent"
    } else if matches!(operation, Op::ChooseAtRandom { .. }) {
        "no random number as a permanent enters"
    } else if matches!(operation, Op::CreateEmblem { .. }) {
        "no emblem made as a permanent enters"
    } else {
        "no action but tapping and entry counters as a permanent enters"
    })
}

/// The gap of an event that a player is about to perform.
pub(super) fn player(event: ir::ReplacedPlayerEvent) -> NodeCapability {
    use ir::ReplacedPlayerEvent as Event;
    NodeCapability::Engine(match event {
        Event::Draw
        | Event::DrawCards
        | Event::DrawExceptFirstInDrawStep
        | Event::DrawInDrawStep => "no replacement of a draw with this body or these players",
        Event::GainLife | Event::GainLifeByEffect => {
            "no replacement of this life gain for these players"
        }
        Event::LoseLife | Event::ReduceLifeTotal => "no replacement of life loss",
        Event::PayLife => "no replacement of a life payment",
        Event::LoseGame => "no replacement of losing the game",
        Event::GetEnergy => "no replacement of getting energy",
        Event::Mill => "no replacement of milling",
        Event::Scry => "no replacement of scrying",
        Event::Learn => "no replacement of learning",
        Event::Proliferate => "no replacement of proliferating",
        Event::BeginExtraTurn | Event::BeginTurn => "no replacement of this turn",
        Event::BeginDrawStep => "no replacement of this draw step",
        Event::RollDice | Event::RollD6 => "no replacement of die rolls",
        Event::Planeswalk | Event::PlaneswalkByDie | Event::RollPlanarDie => "no planar deck",
        Event::FlipCoin => "no replacement of coin flips",
        Event::SearchLibrary => "no replacement of a library search",
        Event::SetSchemeInMotion => "no scheme deck",
        Event::UntapPermanents => "no replacement of the untap step action",
        Event::EmpowerJace => "no replacement of empowering",
    })
}

/// The gap of an entry change that no entry owner lowers. Another change has
/// no owner at all.
pub(super) fn entry_change(change: &ir::EventChange) -> NodeCapability {
    use ir::BattlefieldState as State;
    NodeCapability::Engine(
        if matches!(
            change,
            ir::EventChange::Entry(State::CountersOfChoice { .. })
        ) {
            "no entry choice of a counter kind"
        } else if matches!(change, ir::EventChange::Entry(State::AttachedToChosen(..))) {
            "no choice of a host as a permanent enters"
        } else if matches!(change, ir::EventChange::SetController(..)) {
            "no choice of the controller as a permanent enters"
        } else if matches!(change, ir::EventChange::Entry(State::Changes(..))) {
            "no entry change of these characteristics or values"
        } else {
            "no entry change of this kind"
        },
    )
}

/// The gap of an event that is about to happen to an object.
pub(super) fn object(event: ir::ReplacedObjectEvent) -> NodeCapability {
    use ir::ReplacedObjectEvent as Event;
    NodeCapability::Engine(match event {
        Event::Destroyed => "no replacement of this destruction",
        Event::LeavesBattlefield => "no replacement of leaving the battlefield",
        Event::UntapsInUntapStep => "no replacement of this untap",
        Event::Connives => "no replacement of conniving",
        Event::Adapts => "no replacement of adapting",
        Event::Explores => "no replacement of exploring",
        Event::BecomesTapped => "no replacement of becoming tapped",
        Event::AssignsCombatDamage => "no replacement of combat damage assignment",
    })
}
