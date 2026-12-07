//! A paid mana instruction queues a separate ability whose targets are chosen later.
use crate::{
    AbilityAst, ResolutionPaymentCostSpec, SourceTapCondition, TriggerPlayer, TriggerSpec,
};

pub(crate) fn step_payment(
    step: crate::TriggerStep,
    controller_scope: crate::TriggerControllerScope,
    cost: crate::ManaCostExpr,
    spell: crate::SpellEffectSpec,
    syntax: &'static str,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger =
        crate::ability_spec::step_trigger_spec(step, controller_scope, SourceTapCondition::Any);
    // The companion is nonintrinsic: the typed payment edge, rather than a
    // second observation of the parent's event, is its only invocation site.
    let companion = crate::ability_spec::trigger_ast_with_targets(
        trigger.clone(),
        spell.targets,
        spell.effects,
    );
    attach_payment(trigger, cost, companion, syntax, mechanic)
}

pub(crate) fn pay_for_effect(
    trigger: TriggerSpec,
    cost: crate::ManaCostExpr,
    spell: crate::SpellEffectSpec,
    syntax: &'static str,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let mut reflexive = trigger.clone();
    reflexive.event = crate::TriggerEventKind::Reflexive;
    reflexive.subject = crate::TriggerSubject::Any;
    reflexive.controller_scope = crate::TriggerControllerScope::Any;
    reflexive.step = None;
    reflexive.from_zone = None;
    reflexive.to_zone = None;
    let companion = AbilityAst::TriggeredEffects {
        trigger: Box::new(reflexive),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: spell.targets,
        effects: spell.effects,
        duration: spell.duration,
        mode_choice: None,
    };
    attach_payment(trigger, cost, companion, syntax, mechanic)
}

fn attach_payment(
    mut trigger: TriggerSpec,
    cost: crate::ManaCostExpr,
    companion: AbilityAst,
    syntax: &'static str,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::FixedReflexive {
            cost,
            reflexive: crate::compiler_collect_evidence::ReflexiveSpec {
                ordinal: 0,
                ability: Box::new(companion),
                syntax,
                mechanic,
            },
        },
        payer: TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    (
        crate::ability_spec::trigger_ast(trigger, Vec::new()),
        "trigger.optional_mana_reflexive",
        "trigger.optional_mana_reflexive",
    )
}
