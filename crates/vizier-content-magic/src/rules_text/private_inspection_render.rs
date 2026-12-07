//! Render observations from their verified viewer, subject and bounds.
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Register};

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, number, target_phrase,
};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};

pub(super) fn library(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    let prefix = append_prefix(&mut output, catalog, face, ability)?;
    append_library(&mut output, prefix, ability, decoder)?;
    append_suffix(&mut output, catalog, face, ability);
    Ok(output.finish())
}

pub(super) fn append_library(
    output: &mut TokenBuilder,
    prefix: &'static str,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<(), RulesTextErrorKind> {
    let [viewer, owner, count] = decoder.unique_action(ActionKind::InspectLibraryTop)? else {
        return Err(invalid());
    };
    let count_value = u16::try_from(decoder.integer(*count)?).map_err(|_| invalid())?;
    if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count_value)
        || !decoder.program.operations.iter().any(|operation| {
            matches!(operation,
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                continuation_slot: None,
                item_bound,
                ..
            } if *item_bound == count_value)
        })
    {
        return Err(invalid());
    }
    let possessive = library_owner(ability, decoder, *viewer, *owner)?;
    output.text(prefix);
    output.text(" at the top ");
    if count_value == 1 {
        output.text("card");
    } else {
        output.token(number(i64::from(count_value), NumberStyle::Word));
        output.text(" cards");
    }
    output.text(" of ");
    output.text(possessive);
    output.text(" library.");
    Ok(())
}

fn library_owner(
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    viewer: Register,
    owner: Register,
) -> Result<&'static str, RulesTextErrorKind> {
    decoder.require_player_parameter(viewer)?;
    decoder.require_player_parameter(owner)?;
    match ability.targets.as_slice() {
        [] if viewer == owner && decoder.program.parameters.first() == Some(&viewer) => Ok("your"),
        [_] if decoder.program.parameters.starts_with(&[owner, viewer]) && viewer != owner => {
            target_possessive(ability)
        }
        _ => Err(invalid()),
    }
}

pub(super) fn target_possessive(
    ability: &AbilityDefinition,
) -> Result<&'static str, RulesTextErrorKind> {
    match ability.targets.as_slice() {
        [target] if target.minimum == 1 && target.maximum == 1 => match target.predicate {
            TargetPredicate::Player => Ok("target player's"),
            TargetPredicate::OpponentPlayer => Ok("target opponent's"),
            _ => Err(invalid()),
        },
        _ => Err(invalid()),
    }
}

pub(super) fn object(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [viewer, subject] = decoder.unique_action(ActionKind::InspectObject)? else {
        return Err(invalid());
    };
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetPredicate::FaceDownCreature
        || decoder.program.parameters.as_slice() != [*subject, *viewer]
    {
        return Err(invalid());
    }
    decoder.require_player_parameter(*viewer)?;
    decoder.require_validated_target(*subject)?;
    let mut output = TokenBuilder::default();
    let prefix = append_prefix(&mut output, catalog, face, ability)?;
    output.text(prefix);
    output.text(" at target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    append_suffix(&mut output, catalog, face, ability);
    Ok(output.finish())
}

pub(super) fn hand(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.inspect_hand(false)?;
    let [viewer, owner, _random] = decoder.unique_action(ActionKind::InspectHand)? else {
        return Err(invalid());
    };
    if viewer == owner || !decoder.program.parameters.starts_with(&[*owner, *viewer]) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    let prefix = append_prefix(&mut output, catalog, face, ability)?;
    output.text(prefix);
    output.text(" at ");
    output.text(target_possessive(ability)?);
    output.text(" hand.");
    append_suffix(&mut output, catalog, face, ability);
    Ok(output.finish())
}

pub(super) fn append_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<&'static str, RulesTextErrorKind> {
    if let Some(trigger) = ability.trigger.as_deref() {
        if !crate::card_shape::is_source_entry_trigger(trigger) {
            return Err(invalid());
        }
        super::trigger_render::append_simple_trigger_prefix(
            output, catalog, face, ability, trigger,
        )?;
        output.text(", ");
        return Ok("look");
    }
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    Ok("Look")
}

pub(super) fn append_suffix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) {
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("private inspection operands")
}
