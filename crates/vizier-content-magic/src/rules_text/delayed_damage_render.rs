//! Decode the pinned target-damage watcher and its linked life-change payload.
use super::{
    AbilitySource, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use crate::{AbilityDefinition, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))?;
    if program != &crate::delayed_damage_life_gain::registration_program() {
        return None;
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("delayed target damage life gain");
    let payload = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id));
    if payload.is_none_or(|payload| {
        payload
            .trigger
            .as_ref()
            .is_none_or(|trigger| trigger.event != crate::TriggerEventKind::Damage)
    }) {
        return None;
    }
    Some((|| {
        if !payload.is_some_and(|payload| {
            crate::delayed_damage_life_gain::is_linked_payload(catalog, payload)
        }) {
            return Err(invalid());
        }
        let source = AbilitySource::new(catalog, ability.owner).ok_or_else(invalid)?;
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        let mut tokens = super::fragments::ability_activation_prefix(catalog, source, ability)?;
        tokens.push(RulesTextToken::Text("Whenever target ".to_owned()));
        tokens.extend(super::fragments::target_phrase(catalog, target)?);
        tokens.push(RulesTextToken::Text(
            " deals damage this turn, you gain that much life.".to_owned(),
        ));
        if let Some(activation) = &ability.activation {
            tokens.extend(super::fragments::activation_suffix(
                catalog, source, activation,
            ));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(ability.id),
            tokens,
        })
    })())
}
