use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, TriggerControllerScope, TriggerSubject,
};

use super::event_ast::{ZoneChangeTriggerParts, zone_change_effects_trigger_ast};

pub(crate) fn source_leaves_subtype_damage(
    amount: crate::NumberExpr,
    subtype: String,
) -> (AbilityAst, &'static str, &'static str) {
    (
        zone_change_effects_trigger_ast(
            ZoneChangeTriggerParts {
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: Vec::new(),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
            },
            None,
            vec![EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                opponents_only: false,
                exclude_source: false,
                amount,
                permanent_types: vec![PermanentType::Creature],
                required_subtypes: vec![subtype],
                excluded_subtypes: Vec::new(),
                keyword: None,
                attacking: false,
                players: false,
            })],
        ),
        "trigger.source_leaves_mass_damage_subtype",
        "trigger.source_leaves_mass_damage_subtype",
    )
}
