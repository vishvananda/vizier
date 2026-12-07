//! CR 702.101: one independently payable trigger for each printed extort.
use crate::{
    AbilityAst, AbilityKind, AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    ResolutionPaymentCostSpec, ResolutionPaymentOutcome, ResolutionPaymentRepetition,
    ResolutionPaymentSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register,
    SelectorKind, ValueType,
};

pub(crate) fn extort() -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::SpellCast,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::Spell),
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Any,
        resolution_payment: Some(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Hybrid(
                    crate::ManaKind::White,
                    crate::ManaKind::Black,
                )],
            }),
            payer: TriggerPlayer::AbilityController,
            effect_on: ResolutionPaymentOutcome::Paid,
            repetition: ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }),
        resolution_sacrifice: None,
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(EffectPrimitive::DrainOpponentLife {
                amount: NumberExpr::Constant(1),
                beneficiary: EffectRecipient::AbilityController,
            })],
            duration: None,
        },
        "keyword.extort",
        "keyword.extort",
    )
}

pub(crate) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(EffectPrimitive::DrainOpponentLife {
        amount: NumberExpr::Constant(amount),
        beneficiary: EffectRecipient::AbilityController,
    }) = effect
    else {
        return None;
    };
    if *amount < 0 {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let players = Register::new(1, ValueType::PlayerSet);
    let loss = Register::new(2, ValueType::Int);
    let action = ActionKind::DrainOpponentLife;
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::CoreAction(action),
        ]
        .into_iter()
        .collect(),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: loss,
                value: *amount,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![players, controller, loss],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
#[path = "compiler_extort_tests.rs"]
pub(crate) mod tests;
