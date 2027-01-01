//! The objects that damage, arrivals and face changes of this turn name,
//! as the rules history of their game records them. Removing marked damage does
//! not remove a record (rule 120.3), and a permanent that left and returned is
//! a new object with none (rule 400.7). The history names a departed permanent
//! by its last known information, so the same read answers for it. A card that
//! left a graveyard is another object, so no arrival names it.
//!
//! Work: one pass over the history facts for each version of them, then one
//! set lookup for each object. A selection does not scan the history for each
//! candidate.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::cell::RefCell;
use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::HistoryZone;

use crate::state::{
    FlowId, Happening, HistoryFactKind, HistoryFacts, HistoryRecipient, HistorySpan,
    ObjectReference, TurnId,
};

/// The index of one version of one history, for one turn of one flow. It is a
/// memo and not part of the state.
struct Index {
    /// Monotonic version of the [`HistoryFacts`] buffer this index was built
    /// from; every mutation assigns a fresh version so equal versions imply
    /// identical facts.
    version: u64,
    flow: FlowId,
    turn: TurnId,
    damaged: BTreeSet<ObjectReference>,
    dealers: BTreeSet<ObjectReference>,
    /// Each damaged object with a source that damaged it.
    damaged_by: BTreeSet<(ObjectReference, ObjectReference)>,
    /// Each source that has dealt damage in this game and remains.
    ever_dealers: BTreeSet<ObjectReference>,
    /// Each source with a player that it damaged.
    damaged_players: BTreeSet<(ObjectReference, PlayerId)>,
    buried: BTreeSet<ObjectReference>,
    buried_from_battlefield: BTreeSet<ObjectReference>,
    /// Arrivals, face changes and noncombat damage, keyed by the exact incarnation.
    happenings: BTreeSet<(ObjectReference, u32)>,
    buried_from_library: BTreeSet<ObjectReference>,
}

impl Index {
    fn build(facts: &HistoryFacts, flow: FlowId, turn: TurnId) -> Self {
        let mut damaged = BTreeSet::new();
        let mut dealers = BTreeSet::new();
        let mut damaged_by = BTreeSet::new();
        let mut damaged_players = BTreeSet::new();
        let mut ever_dealers = BTreeSet::new();
        let mut buried = BTreeSet::new();
        let mut buried_from_battlefield = BTreeSet::new();
        let mut happenings = BTreeSet::new();
        let mut buried_from_library = BTreeSet::new();
        for fact in facts.iter() {
            if let HistoryFactKind::DamagedThisGame { source, .. } = &fact.kind
                && fact.flow == flow
            {
                ever_dealers.insert(source.clone());
            }
            if fact.span != HistorySpan::Turn || fact.flow != flow || fact.turn != turn {
                continue;
            }
            if let HistoryFactKind::Damage {
                source, recipient, ..
            } = &fact.kind
            {
                dealers.extend(source.clone());
                match recipient {
                    HistoryRecipient::Object(object) => {
                        damaged.insert(object.clone());
                        if let Some(source) = source {
                            damaged_by.insert((object.clone(), source.clone()));
                        }
                    }
                    HistoryRecipient::Player(player) => {
                        if let Some(source) = source {
                            damaged_players.insert((source.clone(), *player));
                        }
                    }
                }
            }
            if let HistoryFactKind::Happened { object, happening } = &fact.kind {
                match happening {
                    Happening::Milled
                    | Happening::Discarded
                    | Happening::TurnedFaceUp
                    | Happening::NoncombatDamaged => {
                        happenings.insert((object.clone(), happening.code()));
                    }
                    Happening::Targeted
                    | Happening::Tapped
                    | Happening::RetainedDraw
                    | Happening::CountersPut(_)
                    | Happening::AttackedPlayer(_)
                    | Happening::CountersPutBy { .. }
                    | Happening::ExcessDamaged(_)
                    | Happening::TargetedBy(_) => {}
                }
            }
            // The arrival names the new object; the departure of a move
            // names the old one.
            if let HistoryFactKind::Moved {
                object: Some(object),
                change,
            } = &fact.kind
                && !change.departed
                && !change.attacked
                && change.to == Some(HistoryZone::Graveyard)
            {
                buried.insert(object.clone());
                if change.from == Some(HistoryZone::Battlefield) {
                    buried_from_battlefield.insert(object.clone());
                }
                if change.from == Some(HistoryZone::Library) {
                    buried_from_library.insert(object.clone());
                }
            }
        }
        Self {
            version: facts.version(),
            flow,
            turn,
            damaged,
            dealers,
            damaged_by,
            damaged_players,
            ever_dealers,
            buried,
            buried_from_battlefield,
            happenings,
            buried_from_library,
        }
    }

    fn covers(&self, facts: &HistoryFacts, flow: FlowId, turn: TurnId) -> bool {
        self.version == facts.version() && self.flow == flow && self.turn == turn
    }
}

thread_local! {
    static LAST: RefCell<Option<Index>> = const { RefCell::new(None) };
}

fn read<T>(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    answer: impl FnOnce(&Index) -> T,
) -> T {
    LAST.with_borrow_mut(|last| {
        if !last
            .as_ref()
            .is_some_and(|index| index.covers(facts, flow, turn))
        {
            *last = None;
        }
        answer(last.get_or_insert_with(|| Index::build(facts, flow, turn)))
    })
}

/// Whether any source dealt damage to `object` in this turn.
pub(super) fn was_dealt_damage(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| index.damaged.contains(object))
}

/// Whether the permanent `object` has dealt damage since it entered.
pub(super) fn has_dealt_damage(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| {
        index.ever_dealers.contains(object)
    })
}

/// Whether the permanent `object` dealt damage in this turn.
pub(super) fn dealt_damage(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| index.dealers.contains(object))
}

/// Whether `source` dealt damage to `object` in this turn.
pub(super) fn was_dealt_damage_by(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
    source: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| {
        index.damaged_by.contains(&(object.clone(), source.clone()))
    })
}

/// Whether the permanent `object` dealt damage to `player` in this turn.
pub(super) fn dealt_damage_to(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
    player: PlayerId,
) -> bool {
    read(facts, flow, turn, |index| {
        index.damaged_players.contains(&(object.clone(), player))
    })
}

/// Whether the graveyard card `object` was put there in this turn.
pub(super) fn put_into_graveyard(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| index.buried.contains(object))
}

/// Whether the indexed event happened to this object during this turn.
pub(super) fn happened(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
    how: Happening,
) -> bool {
    read(facts, flow, turn, |index| {
        index.happenings.contains(&(object.clone(), how.code()))
    })
}

/// Whether the graveyard card `object` was put there from a library in this
/// turn.
pub(super) fn put_into_graveyard_from_library(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| {
        index.buried_from_library.contains(object)
    })
}

/// Whether the graveyard card `object` was put there from the battlefield in
/// this turn.
pub(super) fn put_into_graveyard_from_battlefield(
    facts: &HistoryFacts,
    flow: FlowId,
    turn: TurnId,
    object: &ObjectReference,
) -> bool {
    read(facts, flow, turn, |index| {
        index.buried_from_battlefield.contains(object)
    })
}
