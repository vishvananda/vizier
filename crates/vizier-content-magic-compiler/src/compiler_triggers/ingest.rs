//! CR 702.115: each instance triggers on combat damage to a player.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectPlayer, EffectPrimitive, EffectSpec,
    TargetSpecPredicate, TriggerSubject, ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_content_text::effect::ObjectSetChoice;
use vizier_rules::{Program, RegionKind};

fn effect() -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::MoveObjectSet {
        choice: ObjectSetChoice::Top(1),
        selection: crate::MagicMovementSetSelection {
            selector: crate::ObjectSetSelector {
                color: None,
                color_negated: false,
                region: RegionKind::Library,
                region_owner: Some(EffectPlayer::TriggerEventPlayer),
                permanent_types: Vec::new(),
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
            },
            object_owner: None,
        },
        destination: ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        },
    })
}

pub(crate) fn ingest() -> (AbilityAst, &'static str, &'static str) {
    (
        super::damage_trigger_ast(
            TriggerSubject::SourceCombatDamage,
            Some(TargetSpecPredicate::Player),
            effect(),
        ),
        "keyword.ingest",
        "keyword.ingest",
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    (spec.kind == AbilityKind::Triggered
        && spec.targets.is_empty()
        && spec.effects == [effect()]
        && spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::Damage
                && trigger.subject == TriggerSubject::SourceCombatDamage
                && trigger.object_filter == Some(TargetSpecPredicate::Player)
        }))
    .then(vizier_content_magic::ingest_program::program)
}

#[cfg(test)]
pub(crate) mod tests;
