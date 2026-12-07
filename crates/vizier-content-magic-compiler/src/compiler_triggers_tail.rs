pub(crate) fn each_player_upkeep_damage_unless_paid(
    amount: i64,
    cost: ManaCostExpr,
    alternate_cost: ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            EffectSpec::DamageEachPlayerUnlessPaid {
                amount,
                cost,
                alternate_cost,
            },
        ),
        "trigger.each_player_upkeep_damage_unless_paid",
        "trigger.each_player_upkeep_damage_unless_paid",
    )
}

pub(super) fn attached_creature_death_toughness_damage() -> (AbilityAst, &'static str, &'static str)
{
    (
        zone_change_trigger_ast(
            ZoneChangeTriggerParts {
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: vec![PermanentType::Creature],
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
            },
            None,
            TriggerEffect::DamageSubjectControllerEqualToToughness,
        ),
        "trigger.attached_creature_dies_damage_toughness",
        "trigger.attached_zone_departure_dynamic_damage",
    )
}

/// Parses a death trigger that reanimates the card at the next end step and
/// keeps it only while its new controller keeps the source.
pub(crate) fn damaged_creature_death_reanimation() -> (AbilityAst, &'static str, &'static str) {
    let ast = event_ast::zone_change_effects_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: vec![PermanentType::Creature],
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::DamagedBySourceThisTurn,
        },
        None,
        vec![
            EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::Primitive(
                    crate::EffectPrimitive::MoveResolutionObject {
                        object: 0,
                        destination: crate::ZoneMoveDestination::SourceControllerBattlefield,
                        entry: None,
                    },
                ))),
            },
            EffectSpec::LinkedObjectControlLossSacrifice,
        ],
    );
    (
        ast,
        "trigger.creature_damaged_by_source_dies_reanimated",
        "zone.schedule_reanimate_damaged_creature",
    )
}
