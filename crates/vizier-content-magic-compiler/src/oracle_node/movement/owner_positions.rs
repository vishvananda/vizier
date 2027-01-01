//! An owner partition of a target set. The domain and the body must name
//! exactly the same set. Its legal members are already bound at the start
//! of resolution (rules 608.2b and 608.2c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, ChoosingPlayers, MAXIMUM_BOUNDED_ITEMS, ObjectSetZoneChangeMode};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering};
use super::super::each_player_choice::{holds_joint_choice, select_by_players};
use super::super::operation::apply;

fn owned_by(filter: &ir::ObjectFilter, binding: u32) -> bool {
    matches!(filter, ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(
        ir::PlayerRef::Bound(owner)
    )) if owner.0 == binding)
}

/// Players who own one or more of the targets of a slot. The comprehension
/// has its own binding, distinct from the binding of a loop over its result.
fn owners(domain: &ir::PlayerSet) -> Option<u16> {
    let ir::PlayerSet::Matching { binding, condition } = domain else {
        return None;
    };
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    let ir::ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    let ir::ObjectSet::Targets(slot) = objects.as_ref() else {
        return None;
    };
    owned_by(filter, binding.0).then_some(slot.0)
}

pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let slot = owners(domain)?;
    let group = scope.bindings.group(slot)?;
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    objects:
                        ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ir::ObjectKind::Permanent,
                            filter: ir::ObjectFilter::AllOf(parts),
                        },
                    destination:
                        ir::MovementDestination::Library {
                            position:
                                ir::LibraryPosition::TopOrBottom {
                                    chooser: ir::LibraryChooser::Owners,
                                },
                            arrival,
                            order: ir::MovementOrder::DestinationDefault,
                        },
                    qualifiers,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ([ir::ObjectFilter::InSet(set), owner] | [owner, ir::ObjectFilter::InSet(set)]) =
        parts.as_slice()
    else {
        return None;
    };
    if !matches!(set.as_ref(), ir::ObjectSet::Targets(id) if id.0 == slot)
        || !owned_by(owner, binding)
        || !group.permanent
        || !qualifiers.is_empty()
        || result.0 != u32::MAX
        || !scope.emitter.changes_nothing_yet()
        || scope.loop_player.is_some()
        || scope.repeated_choice.is_some()
        || scope.coin_process.is_some()
        || scope.life_loss_repeat.is_some()
        || holds_joint_choice(scope)
    {
        return None;
    }
    Some(super::plain_card_arrival(lowering, arrival).map(|()| {
        let controller = scope.controller();
        let (top, bottom) = select_by_players(
            scope,
            controller,
            ChoosingPlayers::OwnerLibraryEdges,
            group.objects,
            false,
            (0, MAXIMUM_BOUNDED_ITEMS),
        );
        let mode = ObjectSetZoneChangeMode::AtBothEndsOfOwnersLibraries;
        let mode = scope.emitter.constant(i64::from(mode.tag()));
        scope.emitter.mark_departure(group.objects);
        apply(
            scope,
            ActionKind::ObjectSetZoneChange,
            vec![top, mode, bottom],
            group.maximum,
        );
    }))
}
