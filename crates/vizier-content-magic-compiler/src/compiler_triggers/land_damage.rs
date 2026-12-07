use crate::{
    AbilityAst, AbilityZone, PermanentType, TriggerControllerScope, TriggerEffect, TriggerPlayer,
    TriggerSubject,
};

use super::event_ast::{ZoneChangeTriggerParts, zone_change_trigger_ast};

pub(crate) fn land_controller_damage(
    from_zone: Option<AbilityZone>,
    to_zone: Option<AbilityZone>,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        zone_change_trigger_ast(
            ZoneChangeTriggerParts {
                from_zone,
                to_zone,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: vec![PermanentType::Land],
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
            },
            None,
            TriggerEffect::DealDamage {
                player: TriggerPlayer::SubjectController,
                amount,
            },
        ),
        "trigger.land_zone_change_damage",
        "trigger.zone_change_damage_subject_controller",
    )
}
