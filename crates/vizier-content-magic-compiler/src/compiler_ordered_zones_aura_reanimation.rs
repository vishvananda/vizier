//! Compile an Aura's linked graveyard return and departure payload.

use vizier_rules::{Program, Ruleset};

use crate::{
    AbilityAst, AbilityLink, AbilityLinkRole, AbilitySpec, AbilityZone, CompiledAbility,
    EffectSpec, PermanentType, TargetSpecPredicate, TriggerSubject,
};

use super::source_zone_trigger;

pub(crate) fn enchant() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(TargetSpecPredicate::ZoneCards {
                zone: AbilityZone::Graveyard,
                card_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            })],
            vec![EffectSpec::AuraAttachment],
            None,
        ),
        "keyword.enchant_creature_card_in_a_graveyard",
        "attachment.aura_graveyard_card",
    )
}

pub(crate) fn entry(tapped: bool) -> (AbilityAst, &'static str, &'static str) {
    let (syntax, mechanic) = if tapped {
        (
            "trigger.source_entry_reanimate_attached_creature_card_tapped",
            "zone.reanimate_attached_creature_card_tapped",
        )
    } else {
        (
            "trigger.source_entry_reanimate_attached_creature_card",
            "zone.reanimate_attached_creature_card",
        )
    };
    (
        crate::ability_spec::trigger_ast(
            source_zone_trigger(Some(AbilityZone::Battlefield)),
            vec![EffectSpec::ReanimateAttachedGraveyardCreature { tapped }],
        ),
        syntax,
        mechanic,
    )
}

pub(crate) fn is_entry(spec: &AbilitySpec) -> bool {
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::ReanimateAttachedGraveyardCreature { .. }]
    )
}

pub(super) fn lower(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::ReanimateAttachedGraveyardCreature { tapped } = effect else {
        return None;
    };
    Some(vizier_content_magic::aura_reanimation::return_program(
        *tapped,
    ))
}

pub(crate) fn departure(
    face: usize,
    origin: usize,
    group: usize,
    source: String,
    ruleset: &Ruleset,
) -> Result<CompiledAbility, String> {
    let mut trigger = source_zone_trigger(Some(AbilityZone::Any));
    trigger.subject = TriggerSubject::Any;
    let ast = crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::SacrificeBoundObject]);
    let program = vizier_content_magic::aura_reanimation::sacrifice_program();
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    Ok(CompiledAbility {
        face_index: u32::try_from(face).expect("source face index fits u32"),
        ordinal: (u32::MAX / 2)
            .checked_add(u32::try_from(origin).expect("source ability index fits u32"))
            .expect("delayed sacrifice ordinal"),
        intrinsic: false,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        context_syntax: Vec::new(),
        syntax_form: "internal.scheduled_resolution".to_owned(),
        mechanic_id: "zone.sacrifice_linked_animated_creature".to_owned(),
        link: Some(AbilityLink {
            group: u32::try_from(group).expect("linked ability group fits u32"),
            role: AbilityLinkRole::Pair,
        }),
        spec: AbilitySpec::from_ast(&ast),
        ast,
        program,
        condition_program: None,
        payment_preparation_program: None,
        payment_alternate_program: None,
        continuous_programs: Vec::new(),
        verification,
        modes: Vec::new(),
    })
}
