//! Owner of `ir::MovementDestination` for one moved object.
//!
//! A move is one zone move proposal that names the object, the destination
//! region and the ability's controller. A card that goes to a hand,
//! graveyard or library goes to its owner's (rule 400.3), so those regions
//! resolve through the object's owner.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, Operation, ProposalKind, QueryKind, RegionKind, Register, ValueType,
};

use super::bindings::{EventBinding, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

const TYPE: &str = "MovementDestination";

pub(super) mod arrival;
mod attached;
#[cfg(test)]
#[path = "movement/opponent_entry_tests.rs"]
mod opponent_entry_tests;
pub(in crate::oracle_node) use attached::{attaches, offered};
mod conditional;
pub(super) mod face_down;
pub(super) mod library;
mod order;
mod owner_positions;
use arrival::{countered_set, graveyard_aura, moves_one_at_a_time};
pub(super) use owner_positions::lower as lower_owner_positions;

/// Bind a history-selected move; the following delayed instruction owns its receipt.
pub(super) fn bind_damage_death_move(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    if scope.resolution != super::bindings::Resolution::Triggered
        || scope.extent != super::bindings::Extent::Step
        || scope.damage_death_move.is_some()
        || scope.scheduled.is_some()
        || !scope.emitter.body_is_empty()
        || !qualifiers.is_empty()
        || !(if scope.scheduled_successor_payload {
            super::objects::graveyard_event_destination(objects)
        } else {
            super::objects::source_damage_death_destinations(objects)
        })
        || !super::ordered_return::returned_to_battlefield(destination)
    {
        return false;
    }
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return false;
    };
    scope.damage_death_move = Some(result);
    true
}

/// Record the two distinct incarnations used by a deferred attachment move.
pub(super) fn bind_delayed_aura_move(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    if !qualifiers.is_empty() {
        return false;
    }
    if let Some(result) = scope.aura_payload_host {
        if let ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
            arrival,
        } = destination
            && !arrival.tapped
            && arrival.controller.is_none()
            && arrival.counters.is_empty()
            && matches!(arrival.states.as_slice(), [ir::BattlefieldState::AttachedTo(host)] if super::objects::after_singleton(host, result))
            && matches!(objects, ir::ObjectSet::One(aura) if super::aura_return::aura_after_host(aura))
            && !scope.aura_payload_seen
            && scope.final_step
        {
            scope.aura_payload_seen = true;
            return true;
        }
        return false;
    }
    if !scope.attached_graveyard_event
        || !scope.whole_step
        || scope.final_step
        || scope.aura_host_return.is_some()
        || !scope.emitter.program_is_empty()
        || scope.bindings.announces()
    {
        return false;
    }
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return false;
    };
    if let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Owner,
        arrival,
    } = destination
        && !arrival.tapped
        && arrival.controller.is_none()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 })
            if matches!(objects.as_ref(), ir::ObjectSet::InZone { objects, zone: ir::EventZone::Graveyard }
                if matches!(objects.as_ref(), ir::ObjectSet::One(ir::ObjectRef::EventDestination))))
    {
        scope.aura_host_return = Some(result);
        return true;
    }
    false
}

/// Bind a shuffled pile move until its arrival consumer is lowered.
pub(super) fn bind_cloak_target_pile(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    if scope.resolution != super::bindings::Resolution::Spell
        || scope.extent != super::bindings::Extent::Step
        || scope.cloak_target_pile.is_some()
        || !qualifiers.is_empty()
        || !matches!(destination, ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceDown, arrival
        } if arrival.counters.is_empty() && matches!(arrival.states.as_slice(),
            [ir::ExileState::ExilePile { shuffled: true }]))
    {
        return false;
    }
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return false;
    };
    let ir::ObjectSet::Union(sets) = objects else {
        return false;
    };
    let [first, second] = sets.as_slice() else {
        return false;
    };
    let (target, library) = if matches!(first, ir::ObjectSet::One(ir::ObjectRef::Target { .. })) {
        (first, second)
    } else {
        (second, first)
    };
    let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) = target else {
        return false;
    };
    let Some(binding) = scope.bindings.single_target() else {
        return false;
    };
    if slot.0 != 0 || !binding.permanent || !scope.emitter.validated_target_prefix(binding.register)
    {
        return false;
    }
    let Ok((ir::PlayerRef::AbilityController, count)) = super::objects::prefix(library) else {
        return false;
    };
    if count >= 32 {
        return false;
    }
    scope.cloak_target_pile = Some((result, count, binding.register));
    true
}

pub(super) fn bind_hand_exchange(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    if qualifiers.is_empty() {
        if let Some(super::bindings::HandExchange::Searched { result, player }) =
            scope.hand_exchange
            && matches!(objects, ir::ObjectSet::Selected(id) if id.0 == result)
            && matches!(destination, ir::MovementDestination::OwnersHand(arrival)
                if arrival.counters.is_empty() && arrival.states.is_empty())
        {
            scope.hand_exchange = Some(super::bindings::HandExchange::Returned { player });
            return true;
        }
        if scope.resolution == super::bindings::Resolution::Activated
            && scope.extent == super::bindings::Extent::Step
            && scope.emitter.body_is_empty()
            && scope.hand_exchange.is_none()
            && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
            && let ir::ObjectSet::Zone {
                scope:
                    ir::ZoneScope::Players {
                        players: ir::PlayerSet::One(owner),
                        zone: ir::EventZone::Hand,
                    },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            } = objects
            && ordinary_library_top(destination)
            && let ir::PlayerRef::Target { slot, index } = owner
            && let Some(target) = scope.bindings.target(slot.0, *index)
            && scope.bindings.single_player_target()
            && scope.bindings.opponent_targets.contains(&target.register)
        {
            scope.hand_exchange = Some(super::bindings::HandExchange::Moved {
                result,
                player: target.register,
            });
            return true;
        }
    }
    false
}

/// Bind the top card move until the delayed consumer supplies the schedule.
pub(super) fn face_down_top_exile(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    if !matches!(destination, ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceDown, arrival
    } if arrival.counters.is_empty() && arrival.states.is_empty())
        || !qualifiers.is_empty()
        || scope.resolution != super::bindings::Resolution::Activated
        || scope.extent != super::bindings::Extent::Step
        || !scope.before_delay
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
        || scope.face_down_top_exile.is_some()
    {
        return false;
    }
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return false;
    };
    let Ok((owner, count)) = super::objects::prefix(objects) else {
        return false;
    };
    if count != 1 || !matches!(owner, ir::PlayerRef::AbilityController) {
        return false;
    }
    scope.face_down_top_exile = Some(result);
    true
}

/// The scheduled program moves only the actual exile successor to its owner's hand.
pub(super) fn face_down_successor_return(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    let Some(expected) = scope.face_down_return else {
        return false;
    };
    if !qualifiers.is_empty()
        || scope.face_down_return_consumed
        || !matches!(destination, ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty())
        || !matches!(objects, ir::ObjectSet::InZone { zone: ir::EventZone::Exile, objects }
            if matches!(objects.as_ref(), ir::ObjectSet::One(ir::ObjectRef::Result {
                result, index: 0, phase: ir::ObjectPhase::After
            }) if result.0 == expected))
    {
        return false;
    }
    scope.face_down_return_consumed = true;
    true
}

/// The conditional source-ante continuation reads the existing ante before
/// the source moves. The receipt's after-set is therefore excluded exactly.
pub(super) fn owned_ante_after_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let (receipt, _, _, used) = scope.source_ante_payment?;
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("ante of a source that left its zone"),
        )
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Ante),
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return Some(Err(invalid(lowering)));
    };
    let matches_owner = |f: &ir::ObjectFilter| {
        matches!(
            f,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let excluded = |f: &ir::ObjectFilter| {
        matches!(f, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::InSet(set)
            if matches!(set.as_ref(), ir::ObjectSet::CostObjects {
                payment: ir::PaymentRef::Resolution(id), component,
                view: ir::CostObjectView::Performed, phase: ir::ObjectPhase::After,
            } if id.0 == receipt && component.as_slice() == [0])))
    };
    if used
        || !matches!(filters.as_slice(), [a, b] if (matches_owner(a) && excluded(b)) || (matches_owner(b) && excluded(a)))
        || !matches!(destination, ir::MovementDestination::OwnersGraveyard(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty())
    {
        return Some(Err(invalid(lowering)));
    }
    let controller = scope.controller();
    let ante = resolve_region(scope, RegionKind::Ante, None);
    let all = scope.emitter.register(ValueType::ObjectSet);
    let owned = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: all,
        selector: vizier_rules::SelectorKind::ObjectsInRegion,
        inputs: vec![ante],
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::Select {
        out: owned,
        selector: vizier_rules::SelectorKind::ObjectsInSetOwnedByPlayer,
        inputs: vec![all, controller],
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    let item = scope.emitter.register(ValueType::Object);
    let target = scope.emitter.register(ValueType::Target);
    let player = scope.emitter.register(ValueType::Player);
    let graveyard = scope.emitter.register(ValueType::Region);
    scope.emitter.require(Capability::OwnerQuery);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.push(Operation::Simultaneous {
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: owned,
            item,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: player,
                    kind: QueryKind::ObjectOwner,
                    inputs: vec![item],
                },
                Operation::ResolveRegion {
                    out: graveyard,
                    kind: RegionKind::Graveyard,
                    owner: Some(player),
                },
                Operation::AsTarget {
                    out: target,
                    input: item,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, graveyard, controller],
                },
            ],
        }],
    });
    scope.source_ante_payment.as_mut().expect("ante payment").3 = true;
    Some(Ok(()))
}

/// Finish the deployed group move only when the announcement and arrival
/// independently supply its target group and current source host.
pub(super) fn attachment_group_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let slot = scope.attachment_return_group?;
    Some((|| {
        if !scope.final_step
            || scope.extent != super::bindings::Extent::Whole
            || !scope.emitter.body_is_empty()
            || !matches!(objects, ir::ObjectSet::Targets(id) if id.0 == slot)
            || !matches!(destination, ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
                arrival,
            } if arrival.controller.is_none() && !arrival.tapped && arrival.counters.is_empty()
                && matches!(arrival.states.as_slice(), [ir::BattlefieldState::AttachedTo(ir::ObjectRef::AttachedToCurrentOrLastKnown(source))] if matches!(source.as_ref(), ir::ObjectRef::Source)))
        {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("arrival of this attachment group"),
            ));
        }
        let source = scope.source_object().ok_or_else(|| {
            lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("attachment group of a departed source"),
            )
        })?;
        let controller = scope.controller();
        let ability = scope.ability();
        let program = vizier_content_magic::attachment_return_program::program();
        if program.parameters.as_slice() != [source, controller, ability]
            || !scope.emitter.emit_sole_program(program)
        {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("attachment group beside another effect"),
            ));
        }
        scope.attachment_return_group = None;
        Ok(())
    })())
}

/// Ante one card from an independently selected library after its owner's
/// hand was discarded. The discard cannot change that library's order.
pub(super) fn ante_top_after_discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Ante(arrival) = destination else {
        return None;
    };
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("ante of these top cards"),
            )
        };
        if !arrival.counters.is_empty() || !arrival.states.is_empty() {
            return Err(invalid(lowering));
        }
        let (owner, count) = super::objects::library_prefix(lowering, objects)?;
        let Some(player) = scope.discarded_hand.take() else {
            return Err(invalid(lowering));
        };
        if count != 1
            || !matches!(owner, ir::PlayerRef::AbilityController)
            || !scope.emitter.only_discarded_hand(player)
        {
            return Err(invalid(lowering));
        }
        let ante = resolve_region(scope, RegionKind::Ante, None);
        let library = resolve_region(scope, RegionKind::Library, Some(player));
        let one = scope.emitter.constant(1);
        let cards = super::objects::top_cards(scope, library, one, 1);
        scope.emitter.require(Capability::ZoneMoveProposal);
        super::objects::each_optional(lowering, scope, cards, |_, scope, card| {
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![card, ante, player],
            });
            Ok(())
        })
    })())
}

/// Complete the deployed move when the independently lowered event and
/// selection supply its controller, departed object, and owner-hand slots.
pub(super) fn exploited_threshold_move(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> bool {
    if scope.subject_role != super::event_subject::Role::ExploitedCreature
        || scope.extent != super::bindings::Extent::Whole
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
        || !matches!(objects, ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        } if super::filter::opponents_creatures_below_exploited(filter))
        || !matches!(destination, ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty())
    {
        return false;
    }
    scope.controller();
    scope.emitter.parameter(ValueType::Object);
    scope
        .emitter
        .emit_sole_program(vizier_content_magic::exploit::return_smaller_program())
}

/// This destination leaves the card in its owner's graveyard without an
/// entering modification; it is the destination of the deployed draw rule.
pub(super) fn draw_replacement_graveyard(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::OwnersGraveyard(arrival)
        if arrival.counters.is_empty() && arrival.states.is_empty())
}

/// How the object enters its destination region.
enum Placement {
    /// The region's own placement: the top of a library.
    Ordinary,
    /// The bottom of the owner's library.
    LibraryBottom,
    /// A permanent enters tapped, before its entry triggers (rule 614.12).
    Tapped,
}

/// A normal top placement can be completed by an immediate owner shuffle.
pub(super) fn ordinary_library_top(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::Library {
        position: ir::LibraryPosition::Top,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } if arrival.counters.is_empty() && arrival.states.is_empty())
}

/// The engine action takes the attachment from the resolving source's live
/// reference or LKI and computes the position in the host owner's library.
/// It is a single move action, rather than a proposal followed by an action.
pub(super) fn attached_position(
    lowering: &mut Lowering,
    scope: &mut Scope,
    _subject: super::objects::SourceAttachment,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    if let ir::MovementDestination::Library {
        position: ir::LibraryPosition::Shuffled,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    {
        return Some((|| {
            plain_card_arrival(lowering, arrival)?;
            if scope.extent != super::bindings::Extent::Whole
                || scope.resolution != super::bindings::Resolution::Activated
                || scope.bindings.announces()
            {
                return Err(lowering.refuse(
                    TYPE,
                    destination,
                    NodeCapability::Engine("attached library shuffle in this program"),
                ));
            }
            scope.emitter.parameter(ValueType::Target);
            if !scope
                .emitter
                .emit_sole_program(crate::compiler_ordered_zones::attached_library::lower_program())
            {
                return Err(lowering.refuse(
                    TYPE,
                    destination,
                    NodeCapability::Engine("attached library shuffle in this program"),
                ));
            }
            scope.uses_attached_object = true;
            Ok(())
        })());
    }
    let ir::MovementDestination::Library {
        position: ir::LibraryPosition::FromTop(position),
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    else {
        return None;
    };
    Some((|| {
        plain_card_arrival(lowering, arrival)?;
        if scope.extent != super::bindings::Extent::Whole
            || scope.resolution != super::bindings::Resolution::Activated
        {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("attached library position in this program"),
            ));
        }
        let ir::Expr::Constant(position) = position else {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("attached library depth that is not fixed"),
            ));
        };
        if *position <= 0 || u32::try_from(*position).is_err() {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("attached library depth that is not fixed"),
            ));
        }
        let value = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::ConstInt {
            out: value,
            value: *position,
        });
        let kind = ActionKind::PositionAttachedObjectInLibrary;
        scope.uses_attached_object = true;
        scope.emitter.require(Capability::CoreAction(kind));
        scope.emitter.push(Operation::ApplyAction {
            kind,
            inputs: vec![value],
            continuation_slot: None,
            item_bound: 1,
        });
        Ok(())
    })())
}

/// Relocation is staged by the engine before a library reorder or populate.
/// Only an announced, mandatory singleton permanent target can use this
/// action: its validation must gate the entire resolving spell. The caller
/// also checks the target predicate required by the populate continuation.
pub(super) fn staged_target_move(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
    exile_for_populate: bool,
) -> Lowered<bool> {
    if !qualifiers.is_empty() || !scope.bindings.single_permanent_target() {
        return Ok(false);
    }
    if !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) if slot.0 == 0)
    {
        return Ok(false);
    }
    let is_hand = matches!(destination, ir::MovementDestination::OwnersHand(arrival)
        if arrival.counters.is_empty() && arrival.states.is_empty());
    let is_exile = matches!(destination, ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp, arrival,
    } if arrival.counters.is_empty() && arrival.states.is_empty());
    if (exile_for_populate && !is_exile) || (!exile_for_populate && !is_hand) {
        return Ok(false);
    }
    let target = super::objects::lower_single_object(lowering, scope, objects)?;
    let region = if is_exile {
        resolve_region(scope, RegionKind::Exile, None)
    } else {
        let owner =
            super::players::query_player(scope, QueryKind::Owner, Capability::OwnerQuery, target);
        resolve_region(scope, RegionKind::Hand, Some(owner))
    };
    let controller = scope.controller();
    let ability = scope.ability();
    let ordinal = scope.emitter.constant(0);
    let grant = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: grant,
        value: false,
    });
    let exile = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: exile,
        value: false,
    });
    scope.emitter.mark_departure(target);
    super::operation::apply(
        scope,
        ActionKind::RelocateObject,
        vec![target, region, controller, ability, ordinal, grant, exile],
        1,
    );
    Ok(true)
}

/// CR 712.14. The linked procedure returns transformed, without additional
/// entry changes. The value says whether the card returns under its owner's
/// control rather than the resolving ability's controller's. A captured
/// graveyard card returns through its own relocation instead.
pub(super) fn transformed_entry(
    scope: &Scope,
    destination: &ir::MovementDestination,
) -> Option<bool> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    if scope.graveyard_successor != EventBinding::Unavailable
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
        || !matches!(
            arrival.states.as_slice(),
            [ir::BattlefieldState::Transformed]
        )
    {
        return None;
    }
    match controller {
        ir::EntryController::Owner => Some(true),
        ir::EntryController::Player(player) => {
            matches!(player, ir::PlayerRef::AbilityController).then_some(false)
        }
    }
}

/// The engine supplies this discard as a conditional resolution input.
/// Its shared program checks that the card is still in the graveyard.
pub(super) fn move_discarded_card(
    lowering: &mut Lowering,
    scope: &mut Scope,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    if scope.extent == super::bindings::Extent::Whole
        && let ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        scope.emitter.parameter(ValueType::Object);
        scope.controller();
        if scope
            .emitter
            .emit_sole_program(vizier_content_magic::discarded_card_exile::program())
        {
            return Ok(());
        }
    }
    Err(lowering.refuse(
        TYPE,
        destination,
        NodeCapability::Engine("move of a discarded card to this destination"),
    ))
}

/// The deployed `AuraReturn` action takes the current or last-known host and
/// moves that host and all its Auras in one batch to their owners' hands.
pub(super) fn host_and_auras_to_hand(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> bool {
    if scope.resolution != super::bindings::Resolution::Triggered
        || scope.extent != super::bindings::Extent::Whole
        || !super::objects::host_and_attached_auras(objects)
        || !matches!(destination, ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty())
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
    {
        return false;
    }
    if scope.source_object().is_none() {
        return false;
    }
    scope.controller();
    let emitted = scope
        .emitter
        .emit_sole_program(vizier_content_magic::attached_upkeep_object_return::program());
    if emitted {
        scope.uses_attached_object = true;
    }
    emitted
}

/// Complete the deployed simultaneous return with the selection's typed
/// target and Aura color operands. The action uses the caster as Aura owner.
pub(super) fn target_and_owned_auras_to_hand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let selection = super::objects::target_and_owned_auras(objects)?;
    if !matches!(destination, ir::MovementDestination::OwnersHand(arrival)
        if arrival.counters.is_empty() && arrival.states.is_empty())
        || scope.resolution != super::bindings::Resolution::Spell
        || scope.extent != super::bindings::Extent::Whole
        || !scope.final_step
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
    {
        return None;
    }
    Some((|| {
        let target = super::objects::lower_object(lowering, scope, selection.target)?;
        let controller = scope.controller();
        let mask = selection
            .colors
            .iter()
            .fold(0, |bits, color| bits | i64::from(color.runtime_bit()));
        let mask = scope.emitter.constant(mask);
        super::operation::apply(
            scope,
            ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
            vec![target, controller, mask],
            1,
        );
        Ok(())
    })())
}

/// Linked movements use the engine's existing exile and owner-return
/// procedures. No modified arrival can be represented by those procedures.
pub(super) fn linked(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    if let Some(receipt) = scope.copy_exile_receipt {
        let valid = matches!(objects, ir::ObjectSet::Created(result) if result.0 == receipt)
            && matches!(destination, ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp, arrival
            } if arrival.counters.is_empty() && arrival.states.is_empty())
            && scope.final_step
            && !scope.copy_exile_seen;
        if valid {
            scope.copy_exile_seen = true;
            return Some(Ok(()));
        }
        return Some(Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("exile of created tokens here"),
        )));
    }
    if scope.attached_departure
        && let Some(aura) = super::objects::departed_host_aura(objects)
    {
        return Some(lowering.field("destination", |lowering| {
            departed_host_aura_return(lowering, scope, aura, destination)
        }));
    }
    if let ir::MovementDestination::Exile {
        visibility,
        arrival,
    } = destination
    {
        let ordinary = matches!(visibility, ir::ExileVisibility::FaceUp)
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
            && scope.extent == super::bindings::Extent::Whole
            && scope.emitter.body_is_empty();
        let eligible = ordinary
            && (scope.source_entry
                || (scope.resolution == super::bindings::Resolution::Activated
                    && !scope.optional_resolution))
            && super::objects::sole_permanent(scope, objects);
        // An optional singleton stays a group. Only the return procedure
        // needs a scalar target. The ordinary record keeps actual arrivals.
        let singleton = matches!(objects, ir::ObjectSet::Targets(ir::TargetSlot(0)))
            && scope
                .bindings
                .group(0)
                .is_some_and(|group| group.maximum == 1 && group.permanent);
        lowering.exile.record_move(
            eligible,
            ordinary && scope.source_entry && (eligible || singleton),
        );
        if eligible && scope.source_entry {
            lowering.exile.record_entry_writer();
        }
    }
    // The paired procedures of hideaway, of a champion's return and of a paid
    // sacrifice keep their own records. Every other move of "cards exiled
    // with this" moves the set that the engine's record yields.
    if !super::objects::cards_exiled_with_source(objects) {
        return None;
    }
    if matches!(destination, ir::MovementDestination::OwnersHand(arrival)
        if arrival.counters.is_empty() && arrival.states.is_empty())
        && scope.bindings.source_departed()
        && lowering.exile.pairs_hideaway()
    {
        return Some(lowering.field("objects", |lowering| {
            super::linked_exile::return_to_hand(lowering, scope, objects)
        }));
    }
    if matches!(destination, ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Owner, arrival,
    } if !arrival.tapped && arrival.controller.is_none()
        && arrival.counters.is_empty() && arrival.states.is_empty())
        && ((scope.paid_source_sacrifice && lowering.exile.pairs_retention())
            || (scope.bindings.source_departed() && lowering.exile.pairs_departure()))
    {
        return Some(lowering.field("objects", |lowering| {
            super::linked_exile::return_cards(lowering, scope, objects)
        }));
    }
    None
}

/// "Choose target face-up exiled card. Its owner shuffles it into their
/// library": the announcement holds the card in exile, so a shuffle names the
/// target itself (rules 608.2b and 701.24a).
fn announced_exile_card<'a>(
    objects: &'a ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<&'a ir::ObjectSet> {
    let ir::ObjectSet::InZone {
        objects: named,
        zone: ir::EventZone::Exile,
    } = objects
    else {
        return None;
    };
    let shuffled = matches!(
        destination,
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Shuffled,
            ..
        }
    );
    (shuffled
        && matches!(
            named.as_ref(),
            ir::ObjectSet::One(ir::ObjectRef::Target { .. })
        ))
    .then_some(named.as_ref())
}

/// Lower the objects of a move, then the move of each. A set moves as one
/// batch; a set of at most one object needs none.
pub(super) fn lower_set_or_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    if let Some(lowered) = lowering.field("destination", |lowering| {
        graveyard_aura(lowering, scope, objects, destination)
    }) {
        return lowered;
    }
    let objects = announced_exile_card(objects, destination).unwrap_or(objects);
    let attachable = attached::without_host_test(objects, destination);
    let objects = attachable.as_ref().unwrap_or(objects);
    super::zone_groups::admit_move(lowering, objects, destination)?;
    if let Some(lowered) = super::zone_groups::shuffle_in(lowering, scope, objects, destination) {
        return lowered;
    }
    if let Some(lowered) = super::library_top::between_steps(lowering, scope, objects, destination)
    {
        return lowered;
    }
    if let Some(lowered) = super::take::committed_move(lowering, scope, objects, destination) {
        return lowered;
    }
    let hand_group = hand_group(scope, objects, destination);
    // A target or a choice names the card until this instruction moves it.
    let held = matches!(
        objects,
        ir::ObjectSet::Targets(_) | ir::ObjectSet::Selected(_)
    );
    // One card needs no order in its library, also after a library read.
    let one = super::card_sets::narrows_one(scope, objects)
        || super::objects::arrivals(objects, &ir::EventZone::Exile)
            .is_some_and(|result| super::receipt::moved_at_most_one(scope, result));
    let exile_result = super::objects::exile_arrivals(objects);
    let revealed = matches!(destination, ir::MovementDestination::OwnersGraveyard(_))
        && super::card_sets::public_libraries(scope, objects);
    let objects = lowering.field("objects", |lowering| {
        if let Some(rest) = super::scan::rest(scope, objects) {
            return Ok(super::objects::Objects::Set(
                rest,
                vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            ));
        }
        if let Some(rest) = super::card_sets::found_rest(lowering, scope, objects) {
            return rest.map(|(set, maximum)| super::objects::Objects::Set(set, maximum));
        }
        super::library_top::moved(lowering, scope, objects, destination)
            .unwrap_or_else(|| super::zone_groups::lower_objects(lowering, scope, objects))
    })?;
    if let super::objects::Objects::Set(set, bound) = &objects
        && exile_result.is_some_and(|result| scope.transitions_after.contains_key(&result))
        && let Some(entry) =
            arrival::under_chosen_opponent(lowering, scope, *set, *bound, destination)
    {
        return entry;
    }
    if super::cloak::manifest_pile(scope, &objects, destination) {
        return Ok(());
    }
    if let Some(lowered) = lowering.field("destination", |lowering| {
        face_down::exile(lowering, scope, &objects, destination)
            .or_else(|| face_down::enter(lowering, scope, &objects, destination))
    }) {
        return lowered;
    }
    if let Some(clauses) = conditional::clauses(destination) {
        return lowering.field("destination", |lowering| {
            conditional::lower(lowering, scope, objects, clauses)
        });
    }
    if let Some(counted) = conditional::counted(destination) {
        return lowering.field("destination", |lowering| {
            conditional::lower_counted(lowering, scope, objects, counted)
        });
    }
    if let Some(host) = attached::described_host(destination) {
        return lowering.field("destination", |lowering| {
            attached::to_described(lowering, scope, objects, host)
        });
    }
    if let Some(host) = attached::host(destination) {
        return lowering.field("destination", |lowering| {
            attached::lower(lowering, scope, objects, host)
        });
    }
    if let super::objects::Objects::Set(set, bound) = &objects
        && (*bound == 1 || one)
        && moves_one_at_a_time(destination)
    {
        return super::objects::each_optional(lowering, scope, *set, |lowering, scope, object| {
            lowering.field("destination", |lowering| {
                held.then(|| library::lower_held(lowering, scope, object, destination))
                    .flatten()
                    .unwrap_or_else(|| lower_move(lowering, scope, object, destination, false))
            })
        });
    }
    // The effects of a moved set are applied before its batch of moves.
    let plain = lowering.field("destination", |lowering| {
        objects
            .is_set()
            .then(|| super::continuous::arrival_changes(lowering, scope, &objects, destination))
            .flatten()
            .transpose()
    })?;
    let destination = plain.as_ref().unwrap_or(destination);
    if let super::objects::Objects::Set(set, bound) = &objects
        && let Some(lowered) = lowering.field("destination", |lowering| {
            countered_set(lowering, scope, *set, *bound, destination)
        })
    {
        return lowered;
    }
    if let super::objects::Objects::Set(set, bound) = &objects
        && *bound > 1
        && let Some(lowered) = lowering.field("destination", |lowering| {
            order::lower(lowering, scope, *set, destination, revealed)
        })
    {
        return lowered;
    }
    let batch = objects.is_set();
    let result = objects.each(lowering, scope, |lowering, scope, object| {
        lowering.field("destination", |lowering| {
            (held && !batch)
                .then(|| library::lower_held(lowering, scope, object, destination))
                .flatten()
                .unwrap_or_else(|| lower_move(lowering, scope, object, destination, batch))
        })
    });
    if result.is_ok() {
        scope.optional_hand_move = hand_group;
    }
    result
}

/// Move one object to the destination. In a `batch` of simultaneous
/// moves, several cards that reach one library need an order its owner
/// chooses (rule 401.4), which only `lower_set_or_object` asks, so a library
/// destination is refused here.
pub fn lower_move(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    batch: bool,
) -> Lowered<()> {
    if scope.optional_payment_context
        && !scope.optional_target_hand_move
        && scope.subject_role == super::event_subject::Role::AttachedCombatDealer
        && scope
            .bindings
            .target(0, 0)
            .is_some_and(|target| target.register == object)
        && !batch
        && let ir::MovementDestination::OwnersHand(arrival) = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        scope.optional_target_hand_move = true;
        return Ok(());
    }
    // Rule 611.2e: the changes of an arrival begin before the move.
    if !batch
        && let Some(plain) = super::continuous::arrival_changes(
            lowering,
            scope,
            &super::objects::Objects::One(object),
            destination,
        )
    {
        return lower_move(lowering, scope, object, &plain?, batch);
    }
    if !batch
        && let one = super::objects::Objects::One(object)
        && let Some(lowered) = face_down::exile(lowering, scope, &one, destination)
            .or_else(|| face_down::enter(lowering, scope, &one, destination))
    {
        return lowered;
    }
    if let Some(lowered) = arrival::lower(lowering, scope, object, destination, batch) {
        return lowered;
    }
    if let Some(lowered) = library::lower(lowering, scope, object, destination, batch) {
        return lowered;
    }
    if let Some(lowered) =
        arrival::exiled_with_counters(lowering, scope, object, destination, batch)
    {
        return lowered;
    }
    let (kind, by_owner, placement) = match destination {
        // Rule 400.3: a card put into another player's hand goes to its
        // owner's hand.
        ir::MovementDestination::OwnersHand(arrival)
        | ir::MovementDestination::Hand { arrival, .. } => {
            plain_card_arrival(lowering, arrival)?;
            (RegionKind::Hand, true, Placement::Ordinary)
        }
        ir::MovementDestination::OwnersGraveyard(arrival) => {
            plain_card_arrival(lowering, arrival)?;
            (RegionKind::Graveyard, true, Placement::Ordinary)
        }
        ir::MovementDestination::Library {
            position, order, ..
        } if batch => {
            return Err(lowering.refuse(TYPE, destination, library::set_gap(position, order)));
        }
        // One card has one order, so every order places it the same way.
        ir::MovementDestination::Library {
            position,
            order:
                ir::MovementOrder::DestinationDefault
                | ir::MovementOrder::Random
                | ir::MovementOrder::By(_),
            arrival,
        } => {
            let placement = match position {
                ir::LibraryPosition::Top => Placement::Ordinary,
                ir::LibraryPosition::Bottom | ir::LibraryPosition::BottomRandom => {
                    Placement::LibraryBottom
                }
                ir::LibraryPosition::Shuffled
                | ir::LibraryPosition::FromTop(..)
                | ir::LibraryPosition::TopOrBottom { .. } => {
                    return Err(lowering.refuse(
                        TYPE,
                        destination,
                        NodeCapability::Engine("library position with this order"),
                    ));
                }
            };
            plain_card_arrival(lowering, arrival)?;
            (RegionKind::Library, true, placement)
        }
        ir::MovementDestination::Library {
            position,
            order: order @ ir::MovementOrder::ShuffleExcluding { .. },
            ..
        } => {
            return Err(lowering.refuse(TYPE, destination, library::set_gap(position, order)));
        }
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            (RegionKind::Exile, false, Placement::Ordinary)
        }
        ir::MovementDestination::Exile {
            visibility,
            arrival,
        } => {
            return Err(lowering.refuse(
                TYPE,
                destination,
                arrival::exile_refusal(*visibility, arrival),
            ));
        }
        ir::MovementDestination::Battlefield { arrival, .. }
            if arrival.controller.is_none()
                && arrival.counters.is_empty()
                && arrival.states.is_empty() =>
        {
            let entry = if arrival.tapped {
                Placement::Tapped
            } else {
                Placement::Ordinary
            };
            (RegionKind::Battlefield, false, entry)
        }
        ir::MovementDestination::Battlefield { arrival, .. } => {
            return Err(lowering.refuse(TYPE, destination, arrival::refusal(arrival)));
        }
        // Rule 408.1: the command zone is shared.
        ir::MovementDestination::CommandZone(arrival) => {
            plain_card_arrival(lowering, arrival)?;
            (RegionKind::Command, false, Placement::Ordinary)
        }
        ir::MovementDestination::Ante(..) => {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("move of this object to the ante"),
            ));
        }
        ir::MovementDestination::OwnersPlanarDeck { .. } => {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("move to a planar deck"),
            ));
        }
    };
    let owner = by_owner.then(|| {
        if let EventBinding::Read { target, owner } | EventBinding::AuraRead { target, owner } =
            scope.graveyard_successor
            && target == object
        {
            return owner;
        }
        super::players::query_player(scope, QueryKind::Owner, Capability::OwnerQuery, object)
    });
    let region = resolve_region(scope, kind, owner);
    let controller = if let EventBinding::AuraRead { target, owner } = scope.graveyard_successor
        && target == object
    {
        // The Aura goes to its owner even when controlled by another
        // player. The capture contract reserves the two registers for
        // the optional move's graveyard and eligibility test.
        scope.emitter.register(ValueType::Region);
        scope.emitter.register(ValueType::Bool);
        owner
    } else if kind == RegionKind::Hand
        && scope
            .bindings
            .controller_graveyard_targets
            .contains(&object)
        && let Some(owner) = owner
    {
        // The validated target's owner supplies the controller operand
        // (rule 400.3). The damage event can bind a different player.
        owner
    } else if matches!(
        destination,
        ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Owner,
            ..
        }
    ) {
        super::players::query_player(scope, QueryKind::Owner, Capability::OwnerQuery, object)
    } else if let ir::MovementDestination::Battlefield {
        controller: entry, ..
    } = destination
    {
        arrival::entry_controller(lowering, scope, entry, object)?
    } else {
        scope.controller()
    };
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.mark_departure(object);
    let mut inputs = vec![object, region, controller];
    match placement {
        Placement::Ordinary | Placement::Tapped => {
            if matches!(placement, Placement::Tapped) {
                let tapped = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::ConstBool {
                    out: tapped,
                    value: true,
                });
                inputs.push(tapped);
            }
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            });
        }
        Placement::LibraryBottom => {
            let kind = ActionKind::PlaceTargetAtLibraryBottom;
            scope.emitter.require(Capability::CoreAction(kind));
            scope.emitter.push(Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            });
        }
    }
    Ok(())
}

/// A card arrival that changes nothing about the card.
pub(super) fn plain_card_arrival(
    lowering: &mut Lowering,
    arrival: &ir::CardArrival,
) -> Lowered<()> {
    if arrival.counters.is_empty() && arrival.states.is_empty() {
        Ok(())
    } else {
        Err(lowering.refuse(
            "CardArrival",
            arrival,
            NodeCapability::Engine("changes to a card outside the battlefield"),
        ))
    }
}

/// Rule 608.2h. When all selected cards share a destination and a
/// player, resolve both once and move the bounded set simultaneously.
pub(super) fn move_batch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: super::objects::Objects,
    destination: Register,
    player: Register,
) -> Lowered<()> {
    scope.emitter.require(Capability::ZoneMoveProposal);
    cards.each(lowering, scope, |_, scope, card| {
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![card, destination, player],
        });
        Ok(())
    })
}

/// The group of at most one target that returns to its owner's hand.
pub(super) fn hand_group(
    scope: &Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<super::bindings::TargetGroup> {
    if let ir::ObjectSet::Targets(slot) = objects
        && let ir::MovementDestination::OwnersHand(arrival) = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return scope
            .bindings
            .group(slot.0)
            .filter(|group| group.maximum == 1);
    }
    None
}

/// The register holding one region, of a player when `owner` names one.
pub fn resolve_region(scope: &mut Scope, kind: RegionKind, owner: Option<Register>) -> Register {
    let region = scope.emitter.register(ValueType::Region);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.push(Operation::ResolveRegion {
        out: region,
        kind,
        owner,
    });
    region
}

#[cfg(test)]
#[path = "movement_tests.rs"]
mod tests;
/// Finish the deployed attachment choice from independently classified
/// source and destination operands. The event supplies both LKI objects.
pub(super) fn departed_host_aura_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    _aura: super::objects::DepartedHostAura,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    let supported = matches!(destination, ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::ControllerOf(host)),
        arrival,
    } if matches!(host.as_ref(), ir::ObjectRef::EventSubject)
        && arrival.controller.is_none() && !arrival.tapped
        && arrival.counters.is_empty() && arrival.states.is_empty());
    if !supported
        || !scope.attached_departure
        || scope.extent != super::bindings::Extent::Whole
        || !scope.final_step
        || scope.optional_resolution
        || scope.bindings.announces()
        || !scope.emitter.program_is_empty()
    {
        return Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine("Aura return under the departed host controller"),
        ));
    }
    scope.emitter.parameter(ValueType::Object);
    scope.emitter.parameter(ValueType::Object);
    if !scope
        .emitter
        .emit_sole_program(vizier_content_magic::attached_controller_return::program())
    {
        return Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine("departed host Aura return"),
        ));
    }
    scope.attached_departure_return = true;
    Ok(())
}

pub(super) fn attached_damage_movement(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Lowered<()> {
    if scope.extent == super::bindings::Extent::Whole
        && staged_target_move(lowering, scope, objects, destination, qualifiers, false)?
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("damage recipient target movement"),
    ))
}

pub(super) fn exile_sacrificed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    target: Register,
) -> Lowered<()> {
    let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
        ..
    } = operation
    else {
        unreachable!("movement dispatch")
    };
    if !scope.final_step
        || !qualifiers.is_empty()
        || !matches!(destination, ir::MovementDestination::Exile { visibility: ir::ExileVisibility::FaceUp, arrival } if arrival.counters.is_empty() && arrival.states.is_empty())
        || !super::payment_input::sacrifice_union(scope, objects, &ir::ObjectPhase::After)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("exile of a sacrificed card here"),
        ));
    }
    let creatures = scope.emitter.parameter(ValueType::ObjectSet);
    let source = scope.emitter.parameter(ValueType::Object);
    scope.emitter.capture(vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 0,
        value: source,
    });
    scope.emitter.require(Capability::DamageProposal);
    scope.emitter.require(Capability::ZoneMoveProposal);
    super::operation::apply(
        scope,
        ActionKind::DealSacrificedPowerDamageAndExile,
        vec![target, creatures, source],
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

pub(super) fn spent_x_face_down_cast(operation: &ir::Operation, selected: u32) -> bool {
    use ir::{
        Count, Expr::Constant, ObjectPhase, ObjectRef, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    let Operation::PlayCards {
        actor: One(AbilityController),
        action: ir::CardPlayAction::CastSpell,
        cards:
            ObjectSet::One(ObjectRef::Result {
                result,
                phase: ObjectPhase::After,
                index: 0,
            }),
        count: Count::UpTo(Constant(1)),
        terms,
        group: None,
    } = operation
    else {
        return false;
    };
    result.0 == selected
        && matches!(terms.as_ref(), ir::PlayTerms {
        limit: None, during: None, cost: ir::PlayCost::Free, spend_as: None,
        into_exile: false, condition: None, effects, flash: false, may_look: false,
        then: None, cast_filter: None,
        face_down: Some(ir::FaceDownAs {
            power: Constant(2),
            toughness: Constant(2),
            creature_type: None,
            artifact: false,
        }),
    } if effects.is_empty())
}

pub(super) fn bind_selected_move(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    super::flow::exile_payment::prepare(scope, objects, destination, qualifiers)
        || super::cloak::bind_move(scope, objects, destination, qualifiers)
        || bind_cloak_target_pile(scope, objects, destination, qualifiers)
        || bind_hand_exchange(scope, objects, destination, qualifiers)
        || bind_delayed_aura_move(scope, objects, destination, qualifiers)
        || face_down_top_exile(scope, objects, destination, qualifiers)
        || face_down_successor_return(scope, objects, destination, qualifiers)
}

/// Lower the source and arrival operands of an Aura successor move.
pub(super) fn aura_return_fact(
    operation: &ir::Operation,
    result: u32,
) -> Option<super::bindings::AuraReturnFact> {
    use super::bindings::AuraReturnFact as Fact;
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    super::objects::departed_host_aura(objects)?;
    if !qualifiers.is_empty()
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
    {
        return None;
    }
    if let [
        ir::BattlefieldState::AttachedTo(ir::ObjectRef::Result {
            result: selected,
            phase: ir::ObjectPhase::After,
            index: 0,
        }),
    ] = arrival.states.as_slice()
    {
        Some(Fact::MoveAttached {
            result,
            selected: selected.0,
        })
    } else if matches!(arrival.states.as_slice(), [ir::BattlefieldState::NotAnAura]) {
        Some(Fact::MoveNonAura(result))
    } else {
        None
    }
}
