use super::fragments::{
    TokenBuilder, append_power_toughness_modifier, effect_recipient, object_subject, target_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::trigger_render::SimpleTriggerContext;
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};

pub(super) fn render_keyword(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_triggered_keyword(catalog, source, ability, SimpleTriggerContext::SourceEnters)
}

pub(super) fn render_attack_keyword(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_triggered_keyword(
        catalog,
        source,
        ability,
        SimpleTriggerContext::SourceAttacks,
    )
}

fn render_triggered_keyword(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
    context: SimpleTriggerContext,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("triggered target characteristic effect");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let trigger = ability.trigger.as_deref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if target.minimum != 1
        || target.maximum != 1
        || target.chooser != crate::TargetChooser::AbilityController
        || target.maximum_source_counter.is_some()
        || !crate::ability_contract::unstaged_metadata(ability)
        || super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            source,
            ability,
            trigger,
        )? != context
    {
        return Err(invalid());
    }
    output.text(", ");
    output.extend(entry_target_phrase(catalog, source, ability)?);
    let keyword = match ability.programs.continuous.as_slice() {
        [_] => {
            let (keyword, vizier_rules::DurationKind::UntilEndOfTurn) =
                super::continuous_render::decode_keyword_grant(catalog, ability)?
            else {
                return Err(invalid());
            };
            output.text(" gains ");
            keyword
        }
        [_, _] => {
            let (power @ NumberExpr::Constant(_), toughness @ NumberExpr::Constant(_), keyword) =
                super::action_render::decode_combined_pump_keyword(catalog, ability)?
            else {
                return Err(invalid());
            };
            output.text(" gets ");
            append_power_toughness_modifier(&mut output, power, toughness);
            output.text(" and gains ");
            super::modal_render::keyword_id(catalog, keyword)?
        }
        _ => return Err(invalid()),
    };
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn.");
    Ok(output.finish())
}

pub(super) fn entry_target_phrase(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let [target] = ability.targets.as_slice()
        && matches!(
            target.predicate,
            crate::TargetPredicate::PermanentCharacteristics {
                exclude_source: true,
                ..
            }
        )
    {
        let mut target = target.clone();
        if let crate::TargetPredicate::PermanentCharacteristics { exclude_source, .. } =
            &mut target.predicate
        {
            *exclude_source = false;
        }
        let mut output = TokenBuilder::default();
        output.text("another target ");
        output.extend(target_phrase(catalog, &target)?);
        Ok(output.finish())
    } else {
        effect_recipient(catalog, source, ability, false)
    }
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let pump = crate::card_shape_enters_pump::decode_entry_pump_target(catalog, ability)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("entry target pump"))?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(" gets ");
    append_power_toughness_modifier(
        &mut output,
        NumberExpr::Constant(pump.power),
        NumberExpr::Constant(pump.toughness),
    );
    output.text(" until end of turn.");
    Ok(output.finish())
}
