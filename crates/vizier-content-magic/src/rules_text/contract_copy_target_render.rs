use vizier_rules::ActionKind;

use crate::rules_text::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetControllerRelation,
    TargetPredicate,
};

use super::{
    ProgramDecoder, RulesTextErrorKind, RulesTextToken, TokenBuilder, ability_activation_prefix,
    target_phrase,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("color-preserving targeted spell copy");
    let [target, replace_colors, colors, retarget] =
        decoder.unique_action(ActionKind::CopyTargetSpell)?
    else {
        return Err(invalid());
    };
    if decoder.program.parameters.as_slice() != [*target]
        || target.value_type != vizier_rules::ValueType::Target
        || !decoder.program.captures.is_empty()
        || decoder.program.kind != vizier_rules::ProgramKind::Resolution
        || decoder.core.booleans().get(replace_colors) != Some(&false)
        || decoder.core.integers().get(colors) != Some(&0)
        || decoder.core.booleans().get(retarget) != Some(&true)
    {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let instant = catalog.registries.card_types.id_for("Instant").ok_or(
        RulesTextErrorKind::InvalidProgramShape("instant card type registry entry"),
    )?;
    let sorcery = catalog.registries.card_types.id_for("Sorcery").ok_or(
        RulesTextErrorKind::InvalidProgramShape("sorcery card type registry entry"),
    )?;
    if target.minimum != 1 || target.maximum != 1 || !target.distinct {
        return Err(invalid());
    }
    let controlled = match &target.predicate {
        TargetPredicate::SpellTypes(types)
            if matches!(ability.kind, AbilityKind::Spell | AbilityKind::Triggered)
                && types.as_slice() == [instant, sorcery] =>
        {
            false
        }
        TargetPredicate::SpellCharacteristics {
            required_types,
            controller: TargetControllerRelation::SourceController,
            excluding_abilities_from_other_sources: None,
        } if required_types.as_slice() == [instant, sorcery] => true,
        _ => return Err(invalid()),
    };

    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell => output.text("Copy target "),
        AbilityKind::Activated => {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text("Copy target ");
        }
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            let prefix = match trigger.intervening_condition.as_ref() {
                Some(crate::TriggerConditionDefinition::SourceWasCast) if controlled => {
                    ", if you cast it, copy target "
                }
                None => ", copy target ",
                Some(_) => return Err(invalid()),
            };
            let mut unconditional = trigger.clone();
            unconditional.intervening_condition = None;
            if append_simple_trigger_prefix(&mut output, catalog, face, ability, &unconditional)?
                != SimpleTriggerContext::SourceEnters
            {
                return Err(invalid());
            }
            output.text(prefix);
        }
        AbilityKind::Static => return Err(invalid()),
    }
    output.extend(target_phrase(catalog, target)?);
    if controlled {
        output.text(" you control");
    }
    output.text(". You may choose new targets for the copy.");
    if ability.kind == AbilityKind::Activated {
        super::append_activation_timing(&mut output, catalog, face, ability);
    }
    Ok(output.finish())
}
