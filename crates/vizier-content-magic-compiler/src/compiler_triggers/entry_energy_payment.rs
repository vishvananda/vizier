//! Entry energy, an optional player-counter payment, then a separate reflexive trigger.
use crate::{
    AbilityAst, AbilityKind, CounterKind, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    ResolutionPaymentCostSpec, ResolutionPaymentSpec,
};
use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn gain_then_optional_damage(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    let mut child = super::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipient: EffectRecipient::OtherCreatures,
        })],
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut child else {
        unreachable!("source entry builds a triggered ability");
    };
    trigger.event = crate::TriggerEventKind::Reflexive;
    trigger.subject = crate::TriggerSubject::Any;
    trigger.to_zone = None;
    let reflexive = crate::compiler_collect_evidence::ReflexiveSpec {
        ordinal: 0,
        ability: Box::new(child),
        syntax: "internal.player_counter_damage",
        mechanic: "internal.player_counter_damage",
    };
    let mut parent = super::source_entry_trigger_ast(None, None, Vec::new());
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut parent else {
        unreachable!("source entry builds a triggered ability");
    };
    trigger.resolution_payment = Some(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::PlayerCounters {
            counter: CounterKind::Energy,
            minimum: 1,
            reflexive,
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![super::entry_energy::gain(amount)],
        alternate_effects: Vec::new(),
    });
    (
        parent,
        "trigger.source_enters_energy_payment",
        "trigger.source_entry_energy_payment",
    )
}

pub(crate) fn prepare(
    ast: &mut AbilityAst,
    index: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { trigger, .. } = ast else {
        return None;
    };
    let ResolutionPaymentCostSpec::PlayerCounters { reflexive, .. } =
        &mut trigger.resolution_payment.as_mut()?.cost
    else {
        return None;
    };
    reflexive.ordinal = u32::MAX.checked_sub(u32::try_from(index).ok()?)?;
    Some((
        reflexive.ordinal,
        *reflexive.ability.clone(),
        reflexive.syntax,
        reflexive.mechanic,
    ))
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    (spec.kind == AbilityKind::Triggered
        && spec.effects.is_empty()
        && spec.targets.is_empty()
        && spec.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(
                payment.cost,
                ResolutionPaymentCostSpec::PlayerCounters { .. }
            )
        }))
    .then_some(())?;
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![Register::new(0, ValueType::Object)],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![Operation::Return],
    })
}
