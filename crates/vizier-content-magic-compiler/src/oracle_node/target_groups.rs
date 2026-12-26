//! A slot that takes more than one target, or a group that can be empty
//! (rule 601.2c): "any targets", target players, and a group of objects.
//!
//! Work: a fixed number of instructions for one slot.

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, SelectorKind, ValueType};

use super::bindings::{Scope, TargetGroup};
use super::context::{Lowered, Lowering, NodeCapability};
use super::targets::{
    group_objects, legal_targets, note_card_target, per_player, target_pair_slot,
};
use crate::{TargetChooser, TargetCountBinding, TargetSpecPredicate};

/// What the slot states about the number of its targets and who chooses them.
pub(super) struct Shape {
    pub position: u32,
    pub minimum: u16,
    pub maximum: u16,
    pub count_binding: TargetCountBinding,
    pub chooser: TargetChooser,
    pub permanent: bool,
}

/// Bind the group of one slot to what the body reads.
pub(super) fn announce(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    shape: &Shape,
    predicate: &TargetSpecPredicate,
) -> Lowered<()> {
    let Shape {
        position,
        minimum,
        maximum,
        count_binding,
        chooser,
        permanent,
    } = *shape;
    if any_target_group(scope, target, (minimum, maximum), count_binding) {
        // A later slot is read by its group, which may hold no target.
        let targets = if minimum == 0 && position == 1 {
            // The sole target group may be absent when zero targets were chosen.
            let ability = scope.ability();
            let targets = scope.emitter.register(ValueType::TargetSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            });
            targets
        } else {
            legal_targets(scope, position, maximum).1
        };
        scope.bindings.mixed_targets = Some((target.slot.0, targets, maximum));
    } else if chooser == TargetChooser::AbilityController
        && count_binding == TargetCountBinding::Fixed
        && player_group(scope, target, predicate)
    {
        // The body reads each still-legal player of the group (rule 608.2b).
        let targets = legal_targets(scope, position, maximum).1;
        scope.bindings.player_targets = Some((target.slot.0, targets, maximum));
    } else {
        // A player in a group would bind the controller parameter.
        if !matches!(target.kind, ir::TargetKind::Object(_)) {
            return Err(lowering.refuse(
                "TargetSpec",
                target,
                NodeCapability::Engine("a group of targets that can name a player"),
            ));
        }
        // Each opponent has a separate occurrence with its own identity
        // and limit. The body reads every still-legal occurrence once.
        let (group, maximum) = if per_player(chooser) {
            // A card in a graveyard is in the group of its owner.
            let permanents = permanent
                && matches!(
                    predicate,
                    TargetSpecPredicate::PermanentTypes(_)
                        | TargetSpecPredicate::Permanent
                        | TargetSpecPredicate::PermanentCharacteristics { .. }
                        | TargetSpecPredicate::ObjectMatching {
                            domain: vizier_content_magic::TargetObjectDomain::Permanent,
                            ..
                        }
                );
            let cards = matches!(
                predicate,
                TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    ..
                } | TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Graveyard,
                    ..
                }
            );
            if !permanents && !cards {
                return Err(lowering.refuse(
                    "TargetSpec",
                    target,
                    NodeCapability::Engine("a target for each opponent that is not a permanent"),
                ));
            }
            (None, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        } else {
            (
                (count_binding == TargetCountBinding::Fixed).then_some(position),
                maximum,
            )
        };
        if count_binding == TargetCountBinding::ExactlyChosenX
            && permanent
            && target.players.is_none()
            && chooser == TargetChooser::AbilityController
            && super::vocabulary::controlled_creatures(&target.filter)
        {
            scope.bindings.controlled_creature_x = Some(target.slot.0);
        }
        let (targets, objects) = group_objects(scope, group, maximum);
        note_card_target(scope, target, targets);
        scope.bindings.bind_group(
            target.slot.0,
            TargetGroup {
                targets,
                objects,
                maximum,
                permanent,
            },
        );
        super::zone_groups::note_group(scope, target);
        if minimum == 0 {
            scope.bindings.optional_groups.insert(target.slot.0);
        }
        if target_pair_slot(target, predicate, count_binding, chooser, permanent)
            && scope.resolution == super::bindings::Resolution::Spell
            && position == 1
            && (minimum, maximum) == (0, 2)
        {
            scope.counter_control = Some(super::bindings::CounterControl::Candidate(target.slot.0));
        }
    }
    Ok(())
}

/// A group of "any targets" that one body reads as a whole (rule 115.4).
fn any_target_group(
    scope: &Scope,
    target: &ir::TargetSpec,
    bounds: (u16, u16),
    count_binding: TargetCountBinding,
) -> bool {
    matches!(target.kind, ir::TargetKind::DamageRecipient)
        && matches!(target.filter, ir::ObjectFilter::Any)
        && target.players.is_none()
        && bounds != (1, 1)
        && matches!(
            count_binding,
            TargetCountBinding::Fixed | TargetCountBinding::ExactlyChosenX
        )
        && !scope.bindings.has_groups()
        && scope.bindings.mixed_targets.is_none()
}

/// The one group of players that a body reads. It can follow groups of
/// objects, because the read names its group.
fn player_group(scope: &Scope, target: &ir::TargetSpec, predicate: &TargetSpecPredicate) -> bool {
    matches!(target.kind, ir::TargetKind::Player)
        && matches!(
            predicate,
            TargetSpecPredicate::Player
                | TargetSpecPredicate::OpponentPlayer
                | TargetSpecPredicate::PlayerHolding(_)
        )
        && scope.bindings.player_targets.is_none()
        && scope.bindings.mixed_targets.is_none()
        && scope.bindings.division.is_none()
}
