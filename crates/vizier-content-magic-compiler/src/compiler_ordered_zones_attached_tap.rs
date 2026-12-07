pub(crate) fn destroy_then_optional_reattach() -> (AbilityAst, &'static str, &'static str) {
    (
        attached_tap_reassignment_ast(),
        "trigger.attached_land_tapped_destroy_then_may_reattach",
        "attachment.destroy_then_optional_reattach",
    )
}

pub(crate) fn reattachment_land_selector() -> ObjectSetSelector {
    ObjectSetSelector {
        color: None,
        color_negated: false,
        region: RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Land],
        controller: None,
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

fn attached_tap_reassignment_ast() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::TriggerEventObject,
                regeneration_allowed: true,
            },
            EffectSpec::MayAttachObject {
                player: TriggerPlayer::SubjectController,
                source: EffectRecipient::Source,
                selector: reattachment_land_selector(),
            },
        ],
        duration: None,
    }
}
