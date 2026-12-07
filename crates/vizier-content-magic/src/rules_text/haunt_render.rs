//! Decode haunt and its exemplar's payoff from complete typed contracts.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerObservationCondition,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("haunt typed contract")
}

pub(super) fn keyword(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !crate::haunt_program::valid_keyword(catalog, ability) {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Haunt".into())])
}

fn destruction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    prefix: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let regeneration = super::decode::ProgramDecoder::new(program)?.destroy_target()?;
    let mut tokens = super::action_render::render_destroy(catalog, face, ability, regeneration)?;
    let Some(RulesTextToken::Text(first)) = tokens.first_mut() else {
        return Err(invalid());
    };
    *first = format!("{prefix}{}{}", first[..1].to_lowercase(), &first[1..]);
    Ok(tokens)
}

pub(super) fn payoff(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let entry = ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.to_zone == Some(AbilityZone::Battlefield));
    if !crate::haunt_program::valid_contract(ability, false, entry) {
        return Err(invalid());
    }
    let spell = ["Instant", "Sorcery"].into_iter().any(|name| {
        catalog
            .registries
            .card_types
            .id_for(name)
            .is_some_and(|id| face.type_line.card_types.contains(&id))
    });
    destruction(
        catalog,
        face,
        ability,
        if entry {
            "When this creature enters, "
        } else if spell {
            "When the creature this card haunts dies, "
        } else {
            "When the creature it haunts dies, "
        },
    )
}

pub(super) fn destruction_token_payoff(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    // The linked token payoff retains the trigger controller in its typed
    // resolution program. The catalog mirrors those program captures on the
    // ability, so require their exact identity before checking the ordinary
    // Haunt trigger shape. The effect decoder below also checks the capture is
    // bound to the controller parameter and that all action operands match.
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.captures != program.captures
        || !matches!(
            ability.captures.as_slice(),
            [vizier_rules::CaptureSpec {
                kind: vizier_rules::CaptureKind::ControllerAtCreation,
                value_type: vizier_rules::ValueType::Player,
                ..
            }]
        )
    {
        return Err(invalid());
    }
    let mut trigger_shape = ability.clone();
    trigger_shape.captures.clear();
    if !crate::haunt_program::valid_contract(&trigger_shape, false, false) {
        return Err(invalid());
    }
    let spell = ["Instant", "Sorcery"].into_iter().any(|name| {
        catalog
            .registries
            .card_types
            .id_for(name)
            .is_some_and(|id| face.type_line.card_types.contains(&id))
    });
    let mut tokens =
        super::food_render::render_destroy_then_create_creature_token(catalog, face, ability)?;
    let Some(RulesTextToken::Text(first)) = tokens.first_mut() else {
        return Err(invalid());
    };
    let prefix = if spell {
        "When the creature this card haunts dies, "
    } else {
        "When the creature it haunts dies, "
    };
    *first = format!("{prefix}{}{}", first[..1].to_lowercase(), &first[1..]);
    Ok(tokens)
}

pub(super) fn discard_payoff(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !crate::haunt_program::valid_contract(ability, false, false)
        || ability.targets
            != [crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: crate::TargetPredicate::Player,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }]
    {
        return Err(invalid());
    }
    let mut untriggered = ability.clone();
    untriggered.trigger = None;
    let mut tokens = super::action_render::render_chosen_discard(catalog, face, &untriggered)?;
    let Some(RulesTextToken::Text(first)) = tokens.first_mut() else {
        return Err(invalid());
    };
    let spell = ["Instant", "Sorcery"].into_iter().any(|name| {
        catalog
            .registries
            .card_types
            .id_for(name)
            .is_some_and(|id| face.type_line.card_types.contains(&id))
    });
    let prefix = if spell {
        "When the creature this card haunts dies, "
    } else {
        "When the creature it haunts dies, "
    };
    *first = format!("{prefix}{}{}", first[..1].to_lowercase(), &first[1..]);
    Ok(tokens)
}

pub(super) fn group(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ids: &[crate::AbilityDefId],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if !ids
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(TriggerObservationCondition::HauntedCreatureDies)
            })
        })
    {
        return Ok(None);
    }
    let [entry, death] = ids else {
        return Err(invalid());
    };
    let entry = catalog.ability(*entry).ok_or_else(invalid)?;
    let death = catalog.ability(*death).ok_or_else(invalid)?;
    if !crate::haunt_program::valid_contract(entry, false, true)
        || !crate::haunt_program::valid_contract(death, false, false)
        || entry.owner != death.owner
        || entry.ordinal != death.ordinal
        || entry.programs.resolution.and_then(|id| catalog.program(id))
            != death.programs.resolution.and_then(|id| catalog.program(id))
        || entry.targets != death.targets
    {
        return Err(invalid());
    }
    destruction(
        catalog,
        face,
        entry,
        "When this creature enters or the creature it haunts dies, ",
    )
    .map(Some)
}
