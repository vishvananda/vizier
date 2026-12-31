//! The entry rules of a resolving spell or ability.
//!
//! The characteristic changes of an arrival (rules 611.2e and 614.12):
//! "Return it to the battlefield. It's a Zombie in addition to its other
//! types." They are an ordinary continuous effect on the object that the move makes.
//! The program applies `EntryContinuousEffect` before it proposes the move,
//! and the engine creates the effect before the zone change commits, so the
//! entry triggers see it. The move itself keeps its other entry state.
//!
//! A rule of the entries of other permanents for a turn (rule 614.1c):
//! "Permanents enter tapped this turn." It is the restriction that a
//! permanent states, which the effect holds as a player rule contribution.
//!
//! Work: one pass over the changes, and one action for each moved object.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, IterationAuthority, Operation, Program,
    RegionKind, Register, ValueType,
};

use super::{
    AFFECTED, Emission, Lowered, Lowering, NodeCapability, Scope, capture_group, create_effect,
    lower_changes, lower_duration,
};
use crate::oracle_node::bindings::Resolution;

#[path = "arrival_aura.rs"]
mod aura;
use crate::oracle_node::objects::{self, Objects};
pub(in crate::oracle_node) use aura::aura_arrival;

/// Create the static rule `program` for a duration.
pub(in crate::oracle_node) fn this_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    program: &Program,
    duration: &ir::Duration,
) -> Lowered<()> {
    if !scope.continuous.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("second continuous effect"),
        ));
    }
    let Some(contribution) = vizier_content_magic::player_rule_contribution(program, AFFECTED.tag)
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no entry rule read without its permanent"),
        ));
    };
    let duration = lower_duration(lowering, duration, Some(scope.resolution))?;
    // The ability parameter precedes the values, as in every effect the
    // engine creates for an ability.
    let ability = scope.ability();
    let player = scope.controller();
    let player = objects::as_target(scope, player);
    scope.continuous_repeatable = false;
    scope.continuous.push(contribution);
    scope.emitter.capture(CaptureSpec {
        tag: AFFECTED.tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Target,
    });
    if matches!(scope.resolution, Resolution::Activated)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    scope.emitter.push(Operation::Capture {
        capture_tag: AFFECTED.tag,
        value: player,
    });
    create_effect(scope, ability, duration, None);
    Ok(())
}

/// Apply the changes of the destination to each moved object. The result is
/// the move without them, or `None` when it has no changes.
pub(in crate::oracle_node) fn arrival(
    lowering: &mut Lowering,
    scope: &mut Scope,
    moved: &Objects,
    destination: &ir::MovementDestination,
) -> Option<Lowered<ir::MovementDestination>> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    let mut entries = Vec::new();
    let mut states = Vec::new();
    for state in &arrival.states {
        if let ir::BattlefieldState::Changes(changes) = state {
            entries.push((changes, None));
        } else if let ir::BattlefieldState::ChangesUntil { changes, duration } = state {
            entries.push((changes, Some(duration)));
        } else {
            states.push(state.clone());
        }
    }
    let [(changes, duration)] = entries.as_slice() else {
        // Two durations need two creations on one arrival.
        return (!entries.is_empty()).then(|| {
            Err(lowering.refuse(
                "BattlefieldArrival",
                arrival,
                NodeCapability::Slot("second entry change duration"),
            ))
        });
    };
    let mut plain = arrival.clone();
    plain.states = states;
    let plain = ir::MovementDestination::Battlefield {
        controller: controller.clone(),
        arrival: plain,
    };
    Some(create(lowering, scope, moved, controller, changes, *duration).map(|()| plain))
}

fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    moved: &Objects,
    controller: &ir::EntryController,
    changes: &[ir::Change],
    duration: Option<&ir::Duration>,
) -> Lowered<()> {
    // Each creation captures in its own range of tags, and only the first
    // one of an ability needs no proof about the earlier ones.
    if !scope.continuous.is_empty() {
        return Err(lowering.refuse(
            "Change",
            &changes[0],
            NodeCapability::Slot("second continuous effect"),
        ));
    }
    let ability = scope.ability();
    let duration = match duration {
        // Rule 611.2a: an effect without an expiry lasts.
        None => DurationKind::Permanent,
        Some(duration) => lowering.field("duration", |lowering| {
            lower_duration(lowering, duration, None)
        })?,
    };
    // A returned Aura must have its enchant ability during host selection.
    let attached = matches!(moved, Objects::One(_))
        && scope.resolution == Resolution::Triggered
        && duration == DurationKind::Permanent
        && aura::grants(changes).is_some();
    let contributions = if attached {
        aura::lower(lowering, scope, changes)?
    } else {
        lower_changes(lowering, scope, changes, None, false)?
    };
    let becomes_aura = changes
        .iter()
        .any(|change| matches!(change, ir::Change::Subtypes(edit) if gives_aura(edit)));
    // A printed ability loss beside a grant as a permanent arrives has no
    // proven order (rule 613.7a), so that form stays refused.
    let loses_abilities = contributions
        .iter()
        .any(|change| matches!(change.kind, Emission::AbilityLoss));
    for change in &contributions {
        match change.kind {
            Emission::Contribution(_)
            | Emission::Restriction(_)
            | Emission::Prohibition(_)
            | Emission::ColorProtection
            | Emission::AbilityLoss
            | Emission::Captured(_) => {}
            Emission::GrantedInstance if attached || !becomes_aura && !loses_abilities => {}
            Emission::GrantedStatic | Emission::GrantedInstance => {
                return Err(lowering.refuse(
                    "Change",
                    &changes[0],
                    NodeCapability::Engine("grant of a whole ability to a permanent as it arrives"),
                ));
            }
        }
    }
    let group = capture_group(&contributions, false, AFFECTED);
    scope.continuous.clone_from(&group.programs);
    scope.continuous_repeatable = false;
    let affected_tag = group.captures[0].tag;
    for spec in group.captures {
        scope.emitter.capture(spec);
    }
    let region = crate::oracle_node::movement::resolve_region(scope, RegionKind::Battlefield, None);
    let values = group.values;
    let emit = |lowering: &mut Lowering, scope: &mut Scope, object: Register| -> Lowered<()> {
        let target = objects::as_target(scope, object);
        let controller = crate::oracle_node::movement::arrival::entry_controller(
            lowering, scope, controller, target,
        )?;
        scope.emitter.push(Operation::Capture {
            capture_tag: affected_tag,
            value: target,
        });
        for (capture_tag, value) in &values {
            scope.emitter.push(Operation::Capture {
                capture_tag: *capture_tag,
                value: *value,
            });
        }
        let out = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out,
            value: duration.clone(),
        });
        crate::oracle_node::operation::apply(
            scope,
            ActionKind::EntryContinuousEffect,
            vec![target, region, controller, ability, out],
            1,
        );
        Ok(())
    };
    match *moved {
        Objects::One(object) => emit(lowering, scope, object),
        // The moves of a set share one batch, which holds only proposals.
        // The effects of its members are created first.
        Objects::Set(set, maximum) => {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let emitted = emit(lowering, scope, item);
            let operations = scope.emitter.close_block();
            emitted?;
            scope.emitter.push(Operation::ForEach {
                collection: set,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
            Ok(())
        }
    }
}

/// Whether the edit can give its object the Aura subtype.
fn gives_aura(edit: &ir::SubtypeEdit) -> bool {
    use oracle_ir_grammar::model::mtg_types::{EnchantmentType, SubType};
    match edit {
        ir::SubtypeEdit::Add(types) => types.iter().any(|kind| matches!(kind, SubType::Aura)),
        ir::SubtypeEdit::Replace(replacement) => match replacement {
            ir::SubtypeReplacement::Enchantment(types) => types
                .iter()
                .any(|kind| matches!(kind, EnchantmentType::Aura)),
            ir::SubtypeReplacement::Land(_)
            | ir::SubtypeReplacement::Artifact(_)
            | ir::SubtypeReplacement::Creature(_) => false,
        },
        ir::SubtypeEdit::Remove(_) | ir::SubtypeEdit::Clear(_) => false,
    }
}
