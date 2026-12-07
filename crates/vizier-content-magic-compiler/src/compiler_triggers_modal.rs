use crate::{
    AbilityAst, AbilityZone, ModeChoiceSpec, ModeSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn attached_tap_modal(
    attached_type: crate::PermanentType,
    modes: Vec<ModeSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::PermanentTapped,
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
        object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![attached_type])),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: Some(ModeChoiceSpec {
                allow_repetition: false,
                extension: crate::ModeChoiceExtension {
                    choose_on_resolution: false,
                    commander_both: false,
                    spree_costs: Vec::new(),
                    awaken: None,
                    cleave: None,
                    overload: None,
                    escalate: None,
                    entwine: None,
                },
                minimum: 1,
                maximum: 1,
                modes,
            }),
            effects: Vec::new(),
            duration: None,
        },
        "trigger.attached_tap_modal",
        "trigger.attached_tap_modal_choice",
    )
}
