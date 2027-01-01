//! Owner of `ir::ObjectSet::AnyZone` when a filter names a single owner.
//!
//! By rule 400.3, a card can only be in its owner's graveyard, hand, or
//! library, so uniting the four shared zones with that player's three private
//! or graveyard zones visits every object they could own.
//!
//! Work: linear in the total number of objects across those seven zones.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::Lowered;
use super::context::Lowering;
use super::{filter, movement, objects, players};

/// "A card from your graveyard" can stand in the tree as every zone of the
/// game narrowed to the zone of one player. It names that zone alone.
pub(super) fn named_zone(set: &ir::ObjectSet) -> Option<ir::ObjectSet> {
    if let ir::ObjectSet::AnyZone(filter) = set
        && let ir::ObjectFilter::InZone(scope) = filter
        && let ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(_),
        } = scope
    {
        return Some(ir::ObjectSet::Zone {
            scope: scope.clone(),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        });
    }
    None
}

/// Select every object in the game matching `objects` when it is
/// `ObjectSet::AnyZone(filter)` and `filter` names a single owner.
/// Returns `None` for any other set or when no single owner is named.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects_set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let ir::ObjectSet::AnyZone(filter_node) = objects_set else {
        return None;
    };
    let owner_ref = single_owner(filter_node)?;
    Some(lower_owned(lowering, scope, filter_node, owner_ref))
}

fn single_owner(filter_node: &ir::ObjectFilter) -> Option<&ir::PlayerSet> {
    if let ir::ObjectFilter::OwnedBy(players @ ir::PlayerSet::One(_)) = filter_node {
        return Some(players);
    }
    if let ir::ObjectFilter::AllOf(parts) = filter_node {
        return parts.iter().find_map(|part| {
            if let ir::ObjectFilter::OwnedBy(players @ ir::PlayerSet::One(_)) = part {
                Some(players)
            } else {
                None
            }
        });
    }
    None
}

fn lower_owned(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter_node: &ir::ObjectFilter,
    owner_ref: &ir::PlayerSet,
) -> Lowered<Register> {
    let owner = lowering.field("owner", |lowering| {
        players::lower_single_player(lowering, scope, owner_ref)
    })?;
    let reads = filter::Reads {
        zone: false,
        exile: false,
        source: true,
        names: true,
        card_subtypes: true,
        computed: true,
        arrivals: false,
        stack: false,
        on_stack: false,
        spell_or_permanent: false,
        spell_target: false,
        controlled_target: false,
        caster_is_controller: false,
        target: false,
        rule_numbers: false,
        rule_bounds: false,
        live_permanents: false,
        attached: false,
    };
    let lowered_filter = lowering.field("filter", |lowering| {
        filter::lower_reading(lowering, scope, reads, filter_node)
    })?;
    let shared = [
        RegionKind::Battlefield,
        RegionKind::Stack,
        RegionKind::Exile,
        RegionKind::Command,
    ];
    let player_regions = [RegionKind::Graveyard, RegionKind::Hand, RegionKind::Library];
    let mut all = select_region(scope, shared[0], None);
    for kind in &shared[1..] {
        let next = select_region(scope, *kind, None);
        all = union(scope, all, next);
    }
    for kind in player_regions {
        let next = select_region(scope, kind, Some(owner));
        all = union(scope, all, next);
    }
    objects::select_matching(lowering, scope, all, MAXIMUM_BOUNDED_ITEMS, lowered_filter)
}

fn select_region(scope: &mut Scope, kind: RegionKind, owner: Option<Register>) -> Register {
    let region = movement::resolve_region(scope, kind, owner);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn union(scope: &mut Scope, first: Register, second: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![first, second],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}
