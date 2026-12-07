//! Decode the actual parity, guarded transform action and token definition.
use super::{
    fragments::{TokenBuilder, source_subject},
    misc_render::{TokenQuantity, append_token_creation},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("convert parity token trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(TriggerObservationCondition::SpellManaValueParity { odd }) =
        trigger.observation_condition
    else {
        return Err(invalid());
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::SpellCast
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.object_filter != Some(TargetPredicate::Spell)
        || !ability.targets.is_empty()
        || *program != crate::convert_program::then_token()
    {
        return Err(invalid());
    }
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text(format!(
        "Whenever you cast a spell with an {} mana value, convert ",
        if odd { "odd" } else { "even" }
    ));
    if ability
        .traits
        .contains(&crate::AbilityTrait::CardNameSelfReference)
        || ability
            .traits
            .contains(&crate::AbilityTrait::ShortCardNameSelfReference)
    {
        output.extend(source_subject(catalog, face, ability, false));
    } else {
        output.text("this permanent");
    }
    output.text(". If you do, ");
    append_token_creation(
        &mut output,
        catalog,
        face,
        TokenQuantity::Fixed(1),
        token,
        true,
        false,
    )?;
    output.text(".");
    Ok(output.finish())
}
