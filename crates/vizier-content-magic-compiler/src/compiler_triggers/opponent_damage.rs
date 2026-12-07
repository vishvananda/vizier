use crate::{
    AbilityAst, AbilityZone, PermanentType, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerObservationCondition, TriggerSpec, TriggerSubject,
};

pub(crate) fn other_entry(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    targeted_opponent_damage(
        crate::TriggerEventKind::ZoneChange,
        None,
        Some(TargetSpecPredicate::PermanentTypesOrSubtypes {
            card_types: vec![PermanentType::Artifact],
            subtypes: vec!["Villain".to_owned()],
        }),
        amount,
        "trigger.other_villain_or_artifact_entry_target_opponent_damage",
    )
}

fn targeted_opponent_damage(
    event: crate::TriggerEventKind,
    ordinal: Option<u32>,
    filter: Option<TargetSpecPredicate>,
    amount: i64,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let entry = event == crate::TriggerEventKind::ZoneChange;
    let trigger = TriggerSpec {
        event,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: ordinal.map(TriggerObservationCondition::SpellCastOrdinal),
        intervening_condition: None,
        from_zone: None,
        to_zone: entry.then_some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: filter,
        controller_scope: if entry {
            TriggerControllerScope::SourceController
        } else {
            TriggerControllerScope::Any
        },
        exclude_source: entry,
        subject: TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        super::entry_damage::targeted_trigger_ast(
            trigger,
            TargetSpecPredicate::OpponentPlayer,
            amount,
        ),
        "trigger.fixed_damage_target_opponent",
        mechanic,
    )
}
