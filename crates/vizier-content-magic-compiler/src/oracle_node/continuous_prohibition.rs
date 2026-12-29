//! Owner of the block prohibitions that a resolving spell or ability creates
//! from a described set of creatures (rules 509.1b and 611.2).
//!
//! "Can't be blocked by" described creatures captures the attacker. "Creatures
//! that match can't block" names no object. In each, the contribution holds
//! the filter of the blockers, and the engine tests each proposed blocker as
//! blocks are declared, so a creature's characteristics at that time decide
//! (rule 611.2c). "Any creature" and "Walls" as the blockers of one attacker
//! keep the contributions that already hold them.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_rules::{
    CaptureKind, CaptureSpec, DurationKind, IterationAuthority, Operation, Program, ProgramKind,
    ProhibitedAct, Register, RestrictionKind, ValueType,
};

use super::{
    AFFECTED, Effect, check_effect_source, create_effect, creation, lower_duration, lower_subjects,
    source_presence, stable_attack_rule_subject,
};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::filter;
use crate::oracle_node::objects::{self, Objects};

/// The filter of a subject that describes permanents on the battlefield. Its
/// members are not fixed, unlike announced targets or a result.
pub(super) fn described_group(affected: &ir::EffectSubjects) -> Option<&ir::ObjectFilter> {
    if let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    }) = affected
    {
        Some(filter)
    } else {
        None
    }
}

/// "Creatures that match can't block this creature this turn", as the
/// evasion of this creature against those creatures.
pub(super) fn create_source_evasion(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    creatures: &ir::ObjectFilter,
) -> Lowered<()> {
    let attacker = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    let evaluation = ir::EffectEvaluation::Snapshot;
    if !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("block restriction between two described sets"),
        ));
    }
    let evasion = Effect {
        source: effect.source,
        affected: &attacker,
        changes: effect.changes,
        duration: effect.duration,
        evaluation: &evaluation,
    };
    create_block(lowering, scope, operation, &evasion, creatures)
}

/// The blockers filter of a change that this owner holds.
pub(super) fn described_blockers(changes: &[ir::Change]) -> Option<&ir::ObjectFilter> {
    let [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(blockers)))] =
        changes
    else {
        return None;
    };
    (!matches!(
        blockers,
        ir::ObjectFilter::Any | ir::ObjectFilter::Subtype(SubType::Wall)
    ))
    .then_some(blockers)
}

/// "This creature can't be blocked by ..." for a filter that no closed rule
/// holds. `None` leaves the rule to the closed rules. The engine tests the
/// predicate on each blocker as blocks are declared (rule 509.1b).
pub(in crate::oracle_node) fn static_block(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Lowered<Option<Program>> {
    let ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(blockers)) = rule else {
        return Ok(None);
    };
    if lowering
        .trial(|lowering| super::super::rule_change::lower(lowering, rule))
        .is_some()
    {
        return Ok(None);
    }
    contribution(lowering, blockers).map(Some)
}

/// The contribution without its captured attacker.
pub(in crate::oracle_node) fn contribution(
    lowering: &mut Lowering,
    blockers: &ir::ObjectFilter,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    let lowered = lowering.field("BeBlocked", |lowering| {
        filter::lower_reading(lowering, &mut scope, filter::Reads::default(), blockers)
    })?;
    let admitted = lowered
        .inputs
        .iter()
        .all(|input| matches!(input, filter::Input::Subtype(_)));
    let Some(predicate) = lowered.predicate.filter(|predicate| {
        admitted && vizier_content_magic::blocker_predicate_is_supported(predicate)
    }) else {
        return Err(lowering.refuse(
            "ObjectFilter",
            blockers,
            NodeCapability::Engine("block restriction over blockers that no predicate describes"),
        ));
    };
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::BlockAffected,
        predicate: Some(predicate),
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// Whether no contribution describes these blockers only because they name
/// players. A number of an object stays out: the live rule keeps its value
/// at the start, and rule 611.2c reads it at each block.
fn names_fixed_players(lowering: &mut Lowering, blockers: &ir::ObjectFilter) -> bool {
    if lowering
        .trial(|lowering| contribution(lowering, blockers))
        .is_some()
    {
        return false;
    }
    // The player that the resolution chose is not known to a new scope.
    let chosen = serde_json::to_string(blockers)
        .is_ok_and(|text| text.contains(r#"{"kind":"One","args":{"kind":"Chosen"}}"#));
    chosen
        || lowering
            .trial(|lowering| {
                let reads = filter::Reads::default();
                filter::lower_reading(lowering, &mut Scope::default(), reads, blockers)
            })
            .is_some_and(|lowered| {
                lowered.inputs.iter().all(|input| {
                    matches!(input, filter::Input::Controller | filter::Input::Subtype(_))
                })
            })
}

pub(super) fn create_block(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    blockers: &ir::ObjectFilter,
) -> Lowered<()> {
    // The event object is also the affected attacker. Keep the comparison
    // live: its power is read when the block is proposed, not at resolution.
    if event_subject_power_comparison(effect.affected, blockers) {
        return capture_attacker(lowering, scope, operation, effect, |_| {
            let mut emitter = crate::oracle_node::emit::Emitter::default();
            emitter.push(Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByGreaterPower,
                inputs: Vec::new(),
            });
            Ok(emitter.finish(ProgramKind::ContinuousContribution))
        });
    }
    // A contribution of this owner names one attacker. The live rule keeps
    // the predicate of a described set of attackers beside that of the
    // blockers.
    // Blockers of particular players are live too: the players stay the
    // same, and no contribution of the card names them.
    if super::live::described(effect.affected, effect.evaluation).is_some()
        || names_fixed_players(lowering, blockers)
    {
        return super::live::create_block_restriction(lowering, scope, operation, effect, blockers);
    }
    capture_attacker(lowering, scope, operation, effect, |lowering| {
        lowering.field("changes", |lowering| contribution(lowering, blockers))
    })
}

/// This closed restriction is equivalent only when the comparison names
/// the affected event object, and the blocker filter has no other terms.
fn event_subject_power_comparison(
    affected: &ir::EffectSubjects,
    blockers: &ir::ObjectFilter,
) -> bool {
    if !matches!(
        affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject))
    ) {
        return false;
    }
    let ir::ObjectFilter::AllOf(parts) = blockers else {
        return false;
    };
    if parts.len() != 2 {
        return false;
    }
    let creature =
        |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::CardType(CardType::Creature));
    let greater = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::Property {
                property: ir::Property::Power,
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::ObjectProperty {
                        object: ir::ObjectRef::EventSubject,
                        property: ir::Property::Power,
                        information: ir::Information::CurrentOrLastKnown,
                    },
                },
            }
        )
    };
    (creature(&parts[0]) && greater(&parts[1])) || (greater(&parts[0]) && creature(&parts[1]))
}

/// One effect for each attacker that the subject names: the contribution
/// that `stated` gives, with that attacker captured.
pub(in crate::oracle_node) fn capture_attacker(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    stated: impl FnOnce(&mut Lowering) -> Lowered<Program>,
) -> Lowered<()> {
    let source = check_effect_source(lowering, effect);
    // The ability parameter precedes the values, as in every effect the
    // engine creates for an ability.
    let ability = scope.ability();
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, effect.duration, Some(scope.resolution))
    });
    let program = stated(lowering);
    let (duration, mut program) = (duration?, program?);
    source?;
    // A rule keeps no condition of its own. "While you control it" is part
    // of its duration (`query_duration`).
    if let DurationKind::WhileConditions(conditions) = &duration
        && !super::is_source_control(conditions)
    {
        return Err(lowering.refuse(
            "Duration",
            effect.duration,
            NodeCapability::Engine("block prohibition while this condition holds"),
        ));
    }
    if !stable_attack_rule_subject(effect.affected, effect.evaluation)
        && !super::live::fixed_set(effect.affected, effect.evaluation)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("block restriction between two described sets"),
        ));
    }
    let affected = lowering.field("affected", |lowering| {
        lower_subjects(lowering, scope, effect.affected, false)
    })?;
    let tag = if scope.continuous.is_empty() {
        AFFECTED.tag
    } else {
        creation::next(lowering, scope, operation, &[])?.tag
    };
    let capture = CaptureSpec {
        tag,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    };
    program.captures = vec![capture];
    scope.continuous_repeatable = false;
    scope.continuous.push(program);
    scope.emitter.capture(capture);
    let present = source_presence(lowering, scope, effect.duration, &duration)?;
    if matches!(scope.resolution, Resolution::Activated)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    let emit = |scope: &mut Scope, target: Register| {
        scope.emitter.push(Operation::Capture {
            capture_tag: capture.tag,
            value: target,
        });
        create_effect(scope, ability, duration.clone(), present);
    };
    match affected {
        Objects::One(object) => {
            let target = objects::as_target(scope, object);
            emit(scope, target);
        }
        Objects::Set(set, maximum) => {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let target = objects::as_target(scope, item);
            emit(scope, target);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection: set,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod comparison_tests {
    use super::*;

    fn filter() -> serde_json::Value {
        serde_json::json!({"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Property","args":{"property":"Power","test":{
                "kind":"Compare","args":{"comparison":"Greater","value":{
                    "kind":"ObjectProperty","args":{"object":{"kind":"EventSubject"},
                        "property":"Power","information":"CurrentOrLastKnown"}
                }}
            }}}
        ]})
    }

    fn admitted(value: serde_json::Value) -> bool {
        let blockers = serde_json::from_value(value).unwrap();
        event_subject_power_comparison(
            &ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
            &blockers,
        )
    }

    #[test]
    fn comparison_requires_exact_subject_and_no_extra_blocker_qualifiers() {
        let original = filter();
        assert!(admitted(original.clone()));
        let mut swapped = original.clone();
        swapped["args"].as_array_mut().unwrap().swap(0, 1);
        assert!(admitted(swapped));
        for (path, replacement) in [
            ("comparison", serde_json::json!("GreaterOrEqual")),
            ("object", serde_json::json!({"kind":"Source"})),
            ("property", serde_json::json!("Toughness")),
        ] {
            let mut changed = original.clone();
            let args = &mut changed["args"][1]["args"]["test"]["args"];
            if path == "comparison" {
                args[path] = replacement;
            } else {
                args["value"]["args"][path] = replacement;
            }
            assert!(!admitted(changed), "{path}");
        }
        let mut extra = original.clone();
        extra["args"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"kind":"Attacking"}));
        assert!(!admitted(extra));
        let blockers = serde_json::from_value(original).unwrap();
        assert!(!event_subject_power_comparison(
            &ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            &blockers,
        ));
    }
}
