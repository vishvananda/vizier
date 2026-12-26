//! A whole graveyard that goes into its owner's library before that library
//! is shuffled (CR 701.24a).
//!
//! The move states no order for the cards. It is complete only when the next
//! instruction shuffles the same library, so the cards move as one group
//! there.
//!
//! Work: one selection, one group move and one shuffle.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, RegionKind, Register};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{movement, objects, operation, players};

/// Whose library receives the cards. The move and the shuffle must agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Library {
    Controller,
    LoopPlayer(u32),
    Target { slot: u16, index: u16 },
    EventSubject,
    SourceOwner,
}

/// A selected graveyard and the player whose library receives it.
#[derive(Clone, Copy, Debug)]
pub(super) enum LibraryTransfer {
    Pending {
        cards: Register,
        owner: Register,
        library: Library,
        /// The result of the move instruction, for a later "that many".
        result: Option<u32>,
    },
    Shuffled,
}

/// The unordered move of a whole graveyard. `None` leaves the instruction to
/// the other owners of a move.
pub(super) fn begin(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let players = whole_graveyard(objects)?;
    let library = library_of(players)?;
    if !movement::ordinary_library_top(destination)
        || matches!(
            scope.library_transfer,
            Some(LibraryTransfer::Pending { .. })
        )
    {
        return None;
    }
    // In a loop, all graveyards move before the first shuffle. The loop
    // proves that only for a part that starts with its own graveyard.
    if let Some((binding, _)) = scope.loop_player
        && (library != Library::LoopPlayer(binding) || !scope.emitter.current_block().is_empty())
    {
        return None;
    }
    Some(lowering.field("objects", |lowering| {
        let owner = players::lower_single_player(lowering, scope, players)?;
        let cards = objects::whole_graveyard(lowering, scope, owner)?;
        scope.library_transfer = Some(LibraryTransfer::Pending {
            cards,
            owner,
            library,
            result: scope.result.filter(|result| *result != u32::MAX),
        });
        Ok(())
    }))
}

/// The shuffle that completes the move. `None` is an ordinary shuffle.
pub(super) fn finish(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Option<Lowered<()>> {
    let Some(LibraryTransfer::Pending {
        cards,
        owner,
        library,
        result,
    }) = scope.library_transfer
    else {
        return None;
    };
    if library_of(players) != Some(library) {
        return Some(Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("library transfer of another player"),
        )));
    }
    let region = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let mark = scope.emitter.mark();
    let moved = movement::move_batch(
        lowering,
        scope,
        objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS),
        region,
        owner,
    );
    Some(moved.map(|()| {
        // The cards move here, so the instruction that names them performed
        // this much.
        if let Some(result) = result {
            super::performed::note_library_transfer(scope, result, mark);
        }
        operation::apply(scope, ActionKind::ShuffleLibrary, vec![owner], 1);
        scope.library_transfer = Some(LibraryTransfer::Shuffled);
    }))
}

fn whole_graveyard(objects: &ir::ObjectSet) -> Option<&ir::PlayerSet> {
    let objects = if let ir::ObjectSet::Union(sets) = objects
        && let [single] = sets.as_slice()
    {
        single
    } else {
        objects
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players,
                zone: ir::EventZone::Graveyard,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects
    else {
        return None;
    };
    Some(players)
}

fn library_of(players: &ir::PlayerSet) -> Option<Library> {
    let ir::PlayerSet::One(player) = players else {
        return None;
    };
    if matches!(player, ir::PlayerRef::AbilityController) {
        return Some(Library::Controller);
    }
    if matches!(player, ir::PlayerRef::EventSubject) {
        return Some(Library::EventSubject);
    }
    if let ir::PlayerRef::Bound(binding) = player {
        return Some(Library::LoopPlayer(binding.0));
    }
    if let ir::PlayerRef::Target { slot, index } = player {
        return Some(Library::Target {
            slot: slot.0,
            index: *index,
        });
    }
    let ir::PlayerRef::OwnerOf(object) = player else {
        return None;
    };
    matches!(object.as_ref(), ir::ObjectRef::Source).then_some(Library::SourceOwner)
}
