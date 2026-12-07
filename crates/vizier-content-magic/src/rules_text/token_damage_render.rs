//! Grouped token combat-damage observation and a controller-bound draw.
use super::{
    fragments::{TokenBuilder, source_subject},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("controlled token combat damage draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.subject != TriggerSubject::ControlledCreatureTokensCombatDamage
        || trigger.event != TriggerEventKind::Damage
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.object_filter != Some(TargetPredicate::Player)
    {
        return Err(invalid());
    }
    let body = if ability.targets.is_empty()
        && *program == crate::convert_program::token_damage_draw()
    {
        "draw a card."
    } else if ability.targets.len() == 1
        && ability.targets[0].predicate == TargetPredicate::CapturedCombatDamageGraveyardSpell
        && *program == crate::convert_program::token_damage_exile()
    {
        "exile target instant or sorcery card with mana value equal to the damage dealt from their graveyard."
    } else if ability.targets.len() == 1
        && ability.targets[0].predicate == TargetPredicate::CapturedCombatDamageGraveyardSpell
        && *program == crate::convert_program::token_damage_copy_cast()
    {
        "exile target instant or sorcery card with mana value equal to the damage dealt from their graveyard. Copy it. You may cast the copy without paying its mana cost. If you do, convert "
    } else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    output.text(format!(
        "Whenever one or more creature tokens you control deal combat damage to a player, {body}"
    ));
    if *program == crate::convert_program::token_damage_copy_cast() {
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
        output.text(".");
    }
    Ok(output.finish())
}
