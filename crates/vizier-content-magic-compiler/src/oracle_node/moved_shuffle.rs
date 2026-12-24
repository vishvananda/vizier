//! "This creature and target creature", "this artifact and your graveyard",
//! "each nonland permanent they control": one set goes into the owners'
//! libraries, which are then shuffled.
//!
//! The players who shuffle are a set that the program holds from before the
//! move (rules 701.24c and 701.24d). It names the owner of each member, also
//! of the source when it left the zone that the text names. A card that left
//! does not move (rule 400.7).
//!
//! Work: one selection of the set, one move for each present card and one
//! shuffle for each player.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Register,
    SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use super::{operation, union_sets, zone_groups};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    members: &[ir::ObjectSet],
) -> Lowered<()> {
    let moved = lowering.field("objects", |lowering| {
        union_sets::lower(lowering, scope, objects, members)
    })?;
    let Objects::Set(moved, maximum) = moved else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("shuffle of a moved set"),
        ));
    };
    shuffle_in_owners(lowering, scope, moved, maximum)
}

/// Each present member goes into its owner's library, and each owner of a
/// member shuffles once. An empty set names no library.
pub(super) fn shuffle_in_owners(
    lowering: &mut Lowering,
    scope: &mut Scope,
    moved: Register,
    maximum: u16,
) -> Lowered<()> {
    let owners = select(
        scope,
        SelectorKind::OwnersOfObjects,
        moved,
        ValueType::PlayerSet,
        MAXIMUM_BOUNDED_ITEMS,
    );
    let present = select(
        scope,
        SelectorKind::PresentObjects,
        moved,
        ValueType::ObjectSet,
        maximum,
    );
    Objects::Set(present, maximum).each(lowering, scope, |_, scope, card| {
        zone_groups::into_library(scope, card);
        Ok(())
    })?;
    let player = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    operation::apply(scope, ActionKind::ShuffleLibrary, vec![player], 1);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: owners,
        item: player,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

fn select(
    scope: &mut Scope,
    selector: SelectorKind,
    set: Register,
    value: ValueType,
    maximum: u16,
) -> Register {
    let out = scope.emitter.register(value);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs: vec![set],
        maximum,
    });
    out
}
