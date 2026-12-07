use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, TriggerControllerScope, TriggerSubject,
    ZoneMoveDestination,
};

pub(crate) fn land_return(land_type: String) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ability = attached_zone_change_trigger(
        Vec::new(),
        crate::ZoneChangeReasonFilter::Any,
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: None,
            effects: vec![Box::new(source_return())],
        }),
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ability else {
        return None;
    };
    trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentSubtype(land_type));
    Some((
        ability,
        "trigger.attached_land_zone_change_optional_source_return",
        "trigger.attached_source_optional_owner_hand_return",
    ))
}

pub(crate) fn creature_return() -> (AbilityAst, &'static str, &'static str) {
    (
        attached_zone_change_trigger(
            vec![PermanentType::Creature],
            crate::ZoneChangeReasonFilter::DiesOrExiled,
            source_return(),
        ),
        "trigger.attached_creature_death_source_return",
        "trigger.attached_source_owner_hand_return",
    )
}

fn attached_zone_change_trigger(
    permanent_types: Vec<PermanentType>,
    zone_change_reason: crate::ZoneChangeReasonFilter,
    effect: EffectSpec,
) -> AbilityAst {
    crate::compiler_triggers::event_ast::zone_change_effect_trigger_ast(
        crate::compiler_triggers::event_ast::ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason,
            permanent_types,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
        },
        None,
        effect,
    )
}

pub(crate) fn optional(spec: &crate::AbilitySpec) -> Option<bool> {
    let trigger = spec.trigger.as_ref()?;
    (matches!(
        trigger.subject,
        TriggerSubject::AttachedObject | TriggerSubject::AttachedObjectMatching
    ) && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard))
    .then_some(())?;
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    let (optional, effect) = match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: None,
            effects,
        }) => {
            let [effect] = effects.as_slice() else {
                return None;
            };
            (true, effect.as_ref())
        }
        effect => (false, effect),
    };
    (effect == &source_return()).then_some(optional)
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    Some(vizier_content_magic::attached_source_return::program(
        optional(spec)?,
    ))
}

fn source_return() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
        object: crate::SourceMovementObject::Source,
        optional: false,
        destination: ZoneMoveDestination::OwnerHand,
        followup: None,
    }))
}
