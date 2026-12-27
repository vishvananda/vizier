//! A resolving spell or ability that requires blocks of creatures for a
//! duration (rules 509.1c and 611.2a).
//!
//! The effect captures each object that it names as it resolves. A creature
//! that leaves the battlefield is a new object (rule 400.7), so the
//! requirement does not follow it. A requirement on a described group changes
//! no characteristic and also applies to later members (rule 611.2c), so the
//! effect keeps the predicate as a live rule.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CapturedRuleKind, DurationKind, IterationAuthority, LiveRule, Operation, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::continuous::live::{self, Stated};
use super::continuous::{
    Effect, apply_rule, guarded, is_source_control, lower_duration, source_presence,
};
use super::objects::{self, Objects};
use super::rule_change::{self, Rule};

/// Lower a "must be blocked", "all creatures able to block it do so" or
/// "can't be the target of spells or abilities your opponents control"
/// effect. `None` leaves every other effect to its own owner.
pub(super) fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = operation
    else {
        return None;
    };
    if let [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeTargeted(written)))] =
        changes.as_slice()
        && rule_change::targeting::keeps_out_opponents(written)
    {
        let effect = Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        let stated = Stated::Rule(LiveRule::CantBeTargetedByOpponents);
        return Some(live::create(lowering, scope, operation, &effect, stated));
    }
    if let [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeTargeted(written)))] =
        changes.as_slice()
        && let Some((colors, opponents)) = rule_change::targeting::keeps_out_colored_spells(written)
    {
        let effect = Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        let stated = Stated::ColoredSpells { colors, opponents };
        return Some(live::create(lowering, scope, operation, &effect, stated));
    }
    let [ir::Change::Rule(change @ ir::RuleChange::RequireCombat { .. })] = changes.as_slice()
    else {
        return None;
    };
    if scope.pair_keyword_payload || scope.target_mana_payment.is_some() {
        return None;
    }
    if let ir::RuleChange::RequireCombat {
        action: ir::ObjectAction::Block(ir::ObjectFilter::SameObject(attacker)),
        amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
    } = change
    {
        let effect = Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        return Some(live::create_block_requirement(
            lowering, scope, operation, &effect, attacker,
        ));
    }
    let effect = Effect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    };
    let Some(rule) = lowering.trial(|lowering| rule_change::lower(lowering, change)) else {
        return described_blockers(lowering, scope, operation, &effect, change);
    };
    let (captured, live_rule) = if rule == Rule::MustBeBlockedIfAble {
        (
            CapturedRuleKind::MustBeBlockedIfAble,
            LiveRule::MustBeBlocked,
        )
    } else if rule == Rule::MustBeBlockedByAllAble {
        (
            CapturedRuleKind::MustBeBlockedByAllAble,
            LiveRule::MustBeBlockedByAllAble,
        )
    } else {
        return None;
    };
    if live::described(affected, evaluation).is_some() {
        return Some(live::create(
            lowering,
            scope,
            operation,
            &effect,
            Stated::Rule(live_rule),
        ));
    }
    Some(require(lowering, scope, &effect, captured))
}

/// "All creatures that match able to block it this turn do so": the
/// requirement keeps the predicate and captures each attacker. `None` leaves
/// every other change, and a filter that no predicate states, to the caller.
fn described_blockers(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    change: &ir::RuleChange,
) -> Option<Lowered<()>> {
    let ir::RuleChange::RequireCombat {
        action: ir::ObjectAction::BeBlocked(blockers),
        amount,
    } = change
    else {
        return None;
    };
    let each = matches!(amount, ir::RequirementAmount::Each);
    let one = matches!(
        amount,
        ir::RequirementAmount::AtLeast(ir::Expr::Constant(1))
    );
    // The engine ends the effect at this turn's cleanup.
    if !(each || one) || !matches!(effect.duration, ir::Duration::EndOfTurn) {
        return None;
    }
    let act = vizier_rules::ProhibitedAct::RequireBlockBy { each };
    let program = lowering.trial(|lowering| {
        super::static_ability::described_prohibition(lowering, blockers, act)
    })??;
    // An operand of a static source has no source to read here.
    if !requirement_is_captured(program.clone()) {
        return None;
    }
    Some(super::continuous::prohibition::capture_attacker(
        lowering,
        scope,
        operation,
        effect,
        |_| Ok(program),
    ))
}

/// Whether the engine reads every operand of the requirement once the
/// program captures its attacker.
fn requirement_is_captured(mut program: vizier_rules::Program) -> bool {
    program.captures = vec![vizier_rules::CaptureSpec {
        tag: super::continuous::AFFECTED.tag,
        kind: vizier_rules::CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }];
    vizier_content_magic::decode_timed_block_requirement(&program).is_some_and(|requirement| {
        requirement.operands.iter().all(|operand| {
            matches!(
                operand,
                vizier_content_magic::RuleOperand::Word(_)
                    | vizier_content_magic::RuleOperand::You
                    | vizier_content_magic::RuleOperand::Number(_)
            )
        })
    })
}

fn require(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    rule: CapturedRuleKind,
) -> Lowered<()> {
    let Effect {
        source,
        affected,
        duration,
        ..
    } = *effect;
    if !matches!(source, ir::ObjectRef::Source) {
        return Err(lowering.field("source", |lowering| {
            lowering.refuse("ObjectRef", source, NodeCapability::Slot("effect source"))
        }));
    }
    let node = duration;
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, node, Some(scope.resolution))
    })?;
    // A rule keeps no condition of its own. "While you control it" is part
    // of its duration (`query_duration`).
    if let DurationKind::WhileConditions(conditions) = &duration
        && !is_source_control(conditions)
    {
        return Err(lowering.field("duration", |lowering| {
            lowering.refuse(
                "Duration",
                node,
                NodeCapability::Engine("block requirement while this condition holds"),
            )
        }));
    }
    // Each subject is an identity, so the capture cannot replace a live query
    // with a locked set.
    let ir::EffectSubjects::Objects(set) = affected else {
        return Err(unsupported_subject(lowering, affected));
    };
    if !live::fixed_set(affected, effect.evaluation) {
        return Err(unsupported_subject(lowering, affected));
    }
    let objects = lowering.field("affected", |lowering| {
        lowering.field("Objects", |lowering| {
            objects::lower_objects(lowering, scope, set)
        })
    })?;
    scope.ability();
    let present = source_presence(lowering, scope, node, &duration)?;
    guarded(scope, present, |scope| match objects {
        Objects::One(object) => {
            let target = objects::as_target(scope, object);
            apply_rule(scope, rule, target, duration);
        }
        Objects::Set(collection, maximum) => {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let target = objects::as_target(scope, item);
            apply_rule(scope, rule, target, duration);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
        }
    });
    Ok(())
}

fn unsupported_subject(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
) -> crate::oracle_node::context::Refused {
    lowering.field("affected", |lowering| {
        lowering.refuse(
            "EffectSubjects",
            affected,
            NodeCapability::Engine("block requirement for a set that no predicate describes"),
        )
    })
}
