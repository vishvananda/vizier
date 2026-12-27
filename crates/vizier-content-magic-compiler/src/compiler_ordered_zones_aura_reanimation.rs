//! Compile an Aura's linked graveyard return and departure payload.

use vizier_rules::{Program, Ruleset};

use crate::{
    AbilityLink, AbilityLinkRole, AbilitySpec, AbilityZone, CompiledAbility, EffectSpec,
    TriggerSubject,
};

use super::source_zone_trigger;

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
        x_not_zero: false,
        chosen_cost_objects: None,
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
        activation_cost_adjustment: None,
        activation_mana_colors_among: None,
        static_value: None,
        payment_preparation_program: None,
        payment_alternate_program: None,
        event_body: None,
        continuous_programs: Vec::new(),
        verification,
        modes: Vec::new(),
        display: None,
        tokens: Vec::new(),
        keywords: Vec::new(),
        trigger_captures: None,
        payment_capture: None,
        entry_subtype: None,
        trigger_optional: false,
        resolves_with_illegal_targets: false,
        uses_attached_object: false,
        resolution_number_choice: None,
        resolution_subgame: None,
        static_selector: None,
        static_condition: None,
        named_conjure: Vec::new(),
        rampage: false,
    })
}
