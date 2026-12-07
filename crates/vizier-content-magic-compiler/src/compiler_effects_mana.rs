//! Lower the shared resource effect through Magic mana bindings.
use super::{mana_choice_program, resource_action_program};
use crate::EffectSpec;
use vizier_rules::{Program, ProgramKind};
pub(crate) fn lower_mana(effect: &EffectSpec, mana_ability: bool) -> Option<Program> {
    if let EffectSpec::LandQualifiedMana(scope) = effect {
        return mana_ability.then(|| {
            crate::compiler_mana::validated_resource_action_program(
                None,
                1,
                ProgramKind::ActivatedCost,
                Some(*scope),
            )
        });
    }
    if let Some(program) = crate::compiler_mana::lower_source_dependent(effect) {
        return mana_ability.then_some(program);
    }
    if matches!(effect, EffectSpec::Conditional { .. }) {
        return crate::compiler_mana::lower_conditional(effect);
    }
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
        choices,
        recipient:
            crate::ResourceRecipient::ActivatingPlayer | crate::ResourceRecipient::AbilityController,
        stored_kind,
        dynamic_count: None,
        validation: opponent_land,
    }) = effect
    else {
        return None;
    };
    if let Some(source) = stored_kind {
        if let (crate::ManaKindSource::ChosenColor, [output]) = (source, choices.as_slice())
            && let [fixed] = output.as_slice()
        {
            return mana_ability.then(|| {
                vizier_content_magic::chosen_color_mana_choice::program(
                    vizier_content_magic::mana_kind_from_program_tag(*fixed as i64)
                        .expect("mana color has a kind"),
                )
            });
        }
        return (mana_ability && choices.is_empty())
            .then(|| crate::compiler_mana::lower_stored(*source));
    }
    let Some((colors, amount)) = crate::ability_spec::uniform_mana_outputs(choices) else {
        if let [outputs] = choices.as_slice() {
            return (!*opponent_land)
                .then(|| crate::compiler_mana::lower_fixed(outputs, mana_ability))
                .flatten();
        }
        return mana_ability.then(|| mana_choice_program(choices)).flatten();
    };
    let resource = if let [color] = colors.as_slice() {
        Some(*color as i64)
    } else {
        None
    };
    let kind = if mana_ability {
        ProgramKind::ActivatedCost
    } else {
        ProgramKind::Resolution
    };
    if *opponent_land || resource.is_none() {
        Some(crate::compiler_mana::validated_resource_action_program(
            resource,
            i64::from(amount),
            kind,
            opponent_land.then_some(vizier_rules::LandManaScope::Opponent),
        ))
    } else {
        Some(resource_action_program(resource, i64::from(amount), kind))
    }
}
