//! Paradox labels ordinary origin-filtered casts and quantities (CR 207.2c).
use crate::{AbilityAst, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn outside_hand_damage(labelled: bool) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![],
            vec![EffectSpec::Primitive(EffectPrimitive::MassDamage {
                amount: vizier_content_magic::paradox_program::count_plus_one(),
                permanent_types: vec![crate::PermanentType::Creature],
                required_subtypes: vec![],
                excluded_subtypes: Vec::new(),
                keyword: None,
                attacking: false,
                players: true,
                opponents_only: true,
                exclude_source: false,
            })],
            None,
        ),
        "spell.cast_origin_damage",
        if labelled {
            "paradox.damage"
        } else {
            "cast_origin.damage"
        },
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let kind = if spec.kind == crate::AbilityKind::Triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    match spec.effects.as_slice() {
        [
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count,
                recipient: EffectRecipient::AbilityController,
            }),
        ] if count == &vizier_content_magic::paradox_program::count() => {
            Some(vizier_content_magic::paradox_program::draw(kind))
        }
        [
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                counter: Some(counter),
                amount: crate::CounterChangeAmount::SourceCount,
                recipient: EffectRecipient::Source,
                optional: false,
            }),
        ] => Some(vizier_content_magic::paradox_program::double_source_counters(*counter, kind)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "compiler_paradox_tests.rs"]
pub(crate) mod tests;
