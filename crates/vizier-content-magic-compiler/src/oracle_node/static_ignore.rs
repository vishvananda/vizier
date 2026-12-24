//! "That permanent's controller may sacrifice a land for that player to
//! ignore this effect until end of turn." The special action and the
//! restrictions that it exempts share one static ability (rule 116.2c).

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, ProgramKind, RestrictionKind};

use super::{Affected, NodeStatic, TYPE, lower_affected, rule_change};
use crate::EffectSpec;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::emit::Emitter;

/// A special action and the restrictions it exempts share one ability ID.
pub(in crate::oracle_node) fn pay_to_ignore(
    lowering: &mut Lowering,
    subjects: &ir::EffectSubjects,
    rules: &ir::Operand,
    payer: Option<&ir::PlayerRef>,
    cost: &ir::Cost,
    until: &ir::Duration,
) -> Lowered<NodeStatic> {
    let refuse =
        |lowering: &mut Lowering, slot| lowering.refuse(TYPE, subjects, NodeCapability::Slot(slot));
    let elsewhere = |lowering: &mut Lowering| {
        let gap = "ignoring a restriction that is not on the attached permanent";
        lowering.refuse(TYPE, subjects, NodeCapability::Engine(gap))
    };
    if !lowering.battlefield_only() || !matches!(until, ir::Duration::EndOfTurn) {
        return Err(refuse(lowering, "ignore restriction duration"));
    }
    let ir::EffectSubjects::Objects(ir::ObjectSet::One(attached)) = subjects else {
        return Err(elsewhere(lowering));
    };
    if !matches!(attached, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        return Err(elsewhere(lowering));
    }
    let Some(payer) = payer else {
        return Err(refuse(lowering, "ignore restriction payer"));
    };
    if !crate::oracle_node::cost::attached_controller(payer) {
        return Err(refuse(lowering, "ignore restriction payer"));
    }
    let sacrifice = crate::oracle_node::cost::ignore_payment(cost)
        .ok_or_else(|| refuse(lowering, "ignore restriction cost"))?;
    let rules = rule_change::ignored_rules(rules)
        .ok_or_else(|| refuse(lowering, "ignored restrictions"))?;
    let host = lowering.host_type();
    let Affected::Selector(selector) = lower_affected(lowering, subjects, host, &[])? else {
        return Err(refuse(lowering, "ignore restriction selector"));
    };
    let mut effects = Vec::new();
    for rule in &rules {
        effects.push(
            rule.attached_effect()
                .ok_or_else(|| refuse(lowering, "ignored restriction"))?,
        );
    }
    effects.push(
        crate::StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { sacrifice },
    );
    let mut emitter = Emitter::default();
    rule_change::emit_all(&rules, &mut emitter);
    let payment = emitter.constant(i64::from(sacrifice));
    emitter.push(Operation::EmitRestriction {
        kind: RestrictionKind::AllowControllerIgnoreAttachedRestrictions,
        inputs: vec![payment],
    });
    Ok(NodeStatic {
        contribution: None,
        effects: vec![EffectSpec::StaticSelectedPermanentEffects {
            selector: *selector,
            effects,
        }],
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}
