//! The "you" of a static ability is its source's controller after layer 2
//! (rules 109.5 and 613.1b).
use vizier_content_magic::{DefinitionCatalog, StaticOperation};
use vizier_core::{ObjectId, PlayerId};

use super::{
    CharacteristicError, CharacteristicRules, MagicState,
    derive_before_power_toughness_without_static, derive_controller_since,
};
use crate::state::GameInstanceId;

/// The "you" of a static ability of `source`, or else none where the source
/// has no controller. `stated` is what the derivation without static
/// abilities gives: it has read every other change of control.
///
/// `matched` is the object whose controller the caller is deriving, if it
/// reads the contributions for that. Such a read asks only for the sources
/// that are attached to the object, because only they give it away by their
/// controller. So the reads follow the chain of control Auras upwards, and it
/// ends. A game without a control source does one lookup.
pub(super) fn source_controller(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    stated: Option<PlayerId>,
    matched: Option<ObjectId>,
) -> Result<Option<PlayerId>, CharacteristicError> {
    let game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    if !state.has_printed_control_source(game, catalog, rules)? {
        return Ok(stated);
    }
    if let Some(matched) = matched
        && !state
            .attachment_sources_of_derived_host(game, matched)?
            .contains(&source)
    {
        return Ok(stated);
    }
    if !taken(state, catalog, rules, game, source)? {
        return Ok(stated);
    }
    let (given, _) = derive_controller_since(state, catalog, rules, source)?;
    Ok(given.or(stated))
}

/// Whether a static control ability is on an attachment of `source`. Auras
/// that hold each other in a ring give none of them away here, because no
/// controller of the ring can be derived first. The work is one lookup for
/// each control Aura of the chain above the source.
fn taken(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
    source: ObjectId,
) -> Result<bool, CharacteristicError> {
    let mut found = false;
    let mut seen = Vec::new();
    let mut hosts = vec![source];
    while let Some(host) = hosts.pop() {
        for &attachment in state.attachment_sources_of_derived_host(game, host)? {
            if !gives_control(state, catalog, rules, attachment)? {
                continue;
            }
            if attachment == source {
                return Ok(false);
            }
            found = true;
            if !seen.contains(&attachment) {
                seen.push(attachment);
                hosts.push(attachment);
            }
        }
    }
    Ok(found)
}

fn gives_control(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    attachment: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_before_power_toughness_without_static(state, catalog, rules, attachment)?;
    for ability in current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
    {
        for contribution in &ability.static_contributions {
            let operations = catalog
                .static_operations(contribution.program)
                .map_err(|_| CharacteristicError::UnknownAbility)?;
            if operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::SetControllerToSourceController
                        | StaticOperation::SetControllerToMonarch
                )
            }) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
