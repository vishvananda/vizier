//! Typed untap restrictions and their activation envelope.
use super::{
    AbilityDefinition, AbilityKind, AbilitySource, ActionKind, DefinitionCatalog, DurationKind,
    ProgramDecoder, RulesTextErrorKind, RulesTextToken, TokenBuilder, ValueType, append_activation,
    append_activation_timing, object_subject, target_phrase,
};

use super::super::{
    fragments::source_subject,
    tap_next_untap_render::{self, TapWording},
};
use crate::{
    AbilityZone, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one untap-step restriction target",
        ));
    };
    if ability.kind == AbilityKind::Activated {
        append_activation(&mut output, catalog, face, ability)?;
    }
    if mechanic == "untap.target_step_restriction" {
        let [tap_target, tapped] = decoder.unique_action(ActionKind::SetObjectTapped)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap target and tapped-state inputs",
            ));
        };
        if !matches!(
            crate::decode_created_replacement(decoder.program),
            Some(crate::CreatedReplacement::UntapDuringControllersUntapStep { .. })
        ) || !decoder.boolean(*tapped)?
            || decoder.action_duration(ActionKind::CreateReplacementEffect, 1)?
                != DurationKind::WhileSourceRemainsTapped
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed source-tapped untap-step restriction",
            ));
        }
        decoder.require_validated_target(*tap_target)?;
        output.text("Tap target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(". It doesn't untap during its controller's untap step for as long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(" remains tapped.");
    } else {
        let [target_parameter, ability_parameter] = decoder.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "next untap restriction parameters",
            ));
        };
        if target_parameter.value_type != ValueType::Target
            || ability_parameter.value_type != ValueType::Ability
            || decoder
                .unique_action(ActionKind::RestrictObjectUntap)?
                .get(1)
                .is_none()
            || decoder.action_duration(ActionKind::RestrictObjectUntap, 1)?
                != vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed next untap-step restriction",
            ));
        }
        decoder.require_validated_target(*target_parameter)?;
        let entry = ability.kind == AbilityKind::Triggered;
        let named = matches!(
            mechanic,
            "untap.tap_target_next_step_restriction.named_target"
                | "untap.tap_target_next_step_restriction.cold_breath"
        );
        if entry {
            if mechanic == "untap.tap_target_next_step_restriction.cold_breath" {
                output.text("Cold Breath — ");
            }
            append_entry(catalog, face, ability, decoder, &mut output)?;
        }
        if mechanic == "untap.tap_target_next_step_restriction" || named {
            let wording = if entry {
                let named_subject = if named {
                    let TargetPredicate::OpponentPermanentTypes(types) = &target.predicate else {
                        return Err(invalid_entry());
                    };
                    let [kind] = types.as_slice() else {
                        return Err(invalid_entry());
                    };
                    Some(*kind)
                } else {
                    None
                };
                TapWording::Entry { named_subject }
            } else if named {
                return Err(invalid_entry());
            } else {
                TapWording::Sentence
            };
            tap_next_untap_render::append(catalog, target, decoder, &mut output, wording)?;
        } else {
            output.text(if entry { "target " } else { "Target " });
            output.extend(target_phrase(catalog, target)?);
            output.text(" doesn't untap during its controller's next untap step.");
        }
    }
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn append_entry(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid_entry)?;
    if decoder.program.kind != vizier_rules::ProgramKind::TriggerResolution
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
    {
        return Err(invalid_entry());
    }
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, ");
    Ok(())
}

fn invalid_entry() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("source-entry untap restriction")
}
