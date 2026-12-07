use super::{DelayedTiming, ScheduledAction, plan::ScheduledPlan};
use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, ManaColor, TargetSpecPredicate,
    TriggerControllerScope,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, Operation, Program, ProgramKind, QueryKind, Register,
    SelectorKind, ValueType,
};

pub(super) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let [
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient: crate::ResourceRecipient::ActivatingPlayer,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
        }),
        EffectSpec::ScheduledSpellAbility {
            recipient: EffectRecipient::Target,
            effect,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Activated || target_spec.predicate != TargetSpecPredicate::Player {
        return None;
    }
    let amount = choices.first()?.len();
    let expected = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .map(|color| vec![color; amount]);
    if amount == 0 || choices.as_slice() != expected {
        return None;
    }
    Some(ScheduledPlan::new(
        program(
            i64::try_from(amount).ok()?,
            crate::compiler_continuous_effect::duration_kind(spec.duration.clone()?),
        ),
        DelayedTiming::SpellCast {
            controller_scope: TriggerControllerScope::SourceController,
            object_filter: Box::new(TargetSpecPredicate::Any),
        },
        ScheduledAction::Effect(*effect.clone()),
    ))
}

fn program(amount: i64, duration_kind: vizier_rules::DurationKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let player = Register::new(2, ValueType::Player);
    let options = Register::new(3, ValueType::DecisionOptionSet);
    let color = Register::new(4, ValueType::Color);
    let count = Register::new(5, ValueType::Int);
    let duration = Register::new(6, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ProduceColoredMana),
            Capability::CoreAction(ActionKind::DeferSpellAbility),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: player,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs: vec![],
                maximum: 5,
            },
            Operation::Choose {
                out: color,
                player,
                options,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ConstInt {
                out: count,
                value: amount,
            },
            Operation::ApplyAction {
                kind: ActionKind::ProduceColoredMana,
                inputs: vec![player, color, count],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: duration_kind,
            },
            Operation::ApplyAction {
                kind: ActionKind::DeferSpellAbility,
                inputs: vec![ability, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn delayed_spell_cast_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.trigger.is_some() || !spec.targets.is_empty() {
        return None;
    }
    let duration = spec.duration.clone()?;
    let [
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event:
                crate::DelayedObjectEvent::SpellCast {
                    controller_scope,
                    object_filter,
                },
            subject: EffectRecipient::Source,
            effect,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let next_spell_copy = spec.kind == AbilityKind::Spell
        && spec.activation.is_none()
        && spec.mode_choice.is_none()
        && duration == crate::EffectDuration::UntilEndOfTurn
        && *controller_scope == TriggerControllerScope::SourceController
        && matches!(object_filter.as_ref(), TargetSpecPredicate::SpellCardTypes(types)
            if types.as_slice() == ["Instant", "Sorcery"])
        && effect.as_ref() == &EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceOnce);
    if !next_spell_copy && (spec.kind != AbilityKind::Activated || spec.activation.is_none()) {
        return None;
    }
    Some(ScheduledPlan::new(
        super::resolution::lower_delayed_spell_cast(
            crate::compiler_continuous_effect::duration_kind(duration.clone()),
        ),
        DelayedTiming::SpellCast {
            controller_scope: *controller_scope,
            object_filter: object_filter.clone(),
        },
        ScheduledAction::Effect(effect.as_ref().clone()),
    ))
}
