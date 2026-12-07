use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, PermanentType, ResolutionPaymentCostSpec,
    ResolutionPaymentSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerPlayer, TriggerSubject,
};

pub(crate) fn source_enters_sacrifices_land() -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Land,
        ])),
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: Some(crate::ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            controller: TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Always,
        }),
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: Vec::new(),
            duration: None,
        },
        "trigger.source_enters_sacrifices_land",
        "trigger.resolution_sacrifice_land",
    )
}

pub(crate) fn entry_unless_creatures_sacrificed(
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        // CR 700.7: “this enchantment” identifies the source even if its type changed.
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: Some(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::MoveSelectedPermanents {
                mandatory: false,
                destination: AbilityZone::Graveyard,
                selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
                    permanent_types: vec![PermanentType::Creature],
                    required_subtypes: Vec::new(),
                    color: None,
                    tapped: None,
                    excluded_keywords: Vec::new(),
                    controller: Some(TriggerPlayer::AbilityController),
                    creator: None,
                },
                quantity_variable: 0,
                minimum: count,
                maximum: count,
                exact_source_counter: None,
            },
            payer: TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        }),
        resolution_sacrifice: None,
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: Vec::new(),
            duration: None,
        },
        "trigger.source_enters_unless_sacrifices_four",
        "trigger.resolution_sacrifice_four_unless",
    )
}

pub(crate) fn source_enters_exiles_target_ast(
    target: TargetSpecPredicate,
    kind: crate::LinkedExileProcedureKind,
) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(crate::TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: Some(AbilityZone::Battlefield),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: vec![crate::ability_spec::one(target)],
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ManageLinkedExile {
                recipient: EffectRecipient::Target,
                kind,
            },
        )],
        duration: None,
    }
}
