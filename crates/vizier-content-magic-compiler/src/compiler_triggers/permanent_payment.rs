//! Triggered permanent payments shared by spell-cast and upkeep templates.

use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, PermanentType, ResolutionPaymentCostSpec,
    ResolutionPaymentOutcome, ResolutionPaymentRepetition, ResolutionPaymentSpec,
    ResolutionSacrificeChooser, ResolutionSacrificeOutcome, ResolutionSacrificeSpec,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerSpec, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn lower_counter_observed_spell(effect: &crate::EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        crate::EffectSpec::CounterTarget(crate::EffectRecipient::Target)
    ) {
        return None;
    }
    let object = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CounterStackObject,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn upkeep_sacrifice_lands_to_untap(
    quantity: u16,
    subtype: &str,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = Some(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::MoveSelectedPermanents {
            mandatory: false,
            destination: AbilityZone::Graveyard,
            selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
                permanent_types: vec![PermanentType::Land],
                required_subtypes: vec![subtype.to_owned()],
                color: None,
                tapped: None,
                excluded_keywords: Vec::new(),
                controller: Some(TriggerPlayer::AbilityController),
                creator: None,
            },
            quantity_variable: 0,
            minimum: quantity,
            maximum: quantity,
            exact_source_counter: None,
        },
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Paid,
        repetition: ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Source,
            }],
        ),
        "trigger.upkeep_controller_may_sacrifice_basic_lands_untap",
        "trigger.resolution_basic_land_sacrifice_untap",
    )
}

pub(crate) fn active_player_sacrifice_upkeep(
    permanent_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.resolution_sacrifice = Some(ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: TargetSpecPredicate::PermanentTypes(vec![permanent_type]),
        controller: TriggerPlayer::ActivePlayer,
        chooser: ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum: 1,
        effect_on: ResolutionSacrificeOutcome::Always,
    });
    (
        crate::ability_spec::trigger_ast(trigger, Vec::new()),
        "trigger.each_player_upkeep_sacrifice_permanent",
        "trigger.resolution_active_player_sacrifice_permanent",
    )
}

pub(crate) fn source_cast_counter_unless_sacrifice(
    permanent_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    // Stack cast observations only consider the spell that entered the stack.
    let trigger = TriggerSpec {
        event: TriggerEventKind::SpellCast,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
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
        resolution_payment: None,
        resolution_sacrifice: Some(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![permanent_type]),
            controller: TriggerPlayer::AbilityController,
            chooser: ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 0,
            effect_on: ResolutionSacrificeOutcome::DeclinedOrUnavailable,
        }),
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Stack],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
            duration: None,
        },
        "trigger.spell_cast_counter_unless_sacrifice_permanent",
        "trigger.resolution_counter_observed_spell",
    )
}
