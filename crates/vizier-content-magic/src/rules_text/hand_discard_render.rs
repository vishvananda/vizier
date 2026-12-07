//! Decode the typed revealed nonland-discard action into Oracle vocabulary.
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType, TargetPredicate};
use vizier_rules::ActionKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(super::fragments::ability_activation_prefix(
            catalog, source, ability,
        )?);
    }
    let prefix = render_prefix(ability, program)?;
    if let Some(trigger) = &ability.trigger
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
    {
        output.text("When this creature enters, target opponent reveals their hand. You choose a nonland card from it. That player discards that card.");
    } else {
        output.extend(prefix);
    }

    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        .unwrap_or_default();
    if mechanic.starts_with("discard.revealed_nonland.surveil") {
        let index = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: ActionKind::RevealHandDiscardByChooser,
                        ..
                    }
                )
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "revealed discard prefix",
            ))?;
        let mut tail = program.clone();
        tail.operations = program.operations[index + 1..].to_vec();
        tail.parameters = vec![program.parameters[1]];
        let count = ProgramDecoder::new(&tail)?.surveil_count()?;
        output.text(format!("\nSurveil {count}."));
        if mechanic.ends_with(".reminder") && count == 1 {
            output.text(
                " (Look at the top card of your library. You may put it into your graveyard.)",
            );
        }
    }
    if let Some(activation) = &ability.activation {
        output.extend(super::fragments::activation_suffix(
            catalog, source, activation,
        ));
    }
    Ok(output.finish())
}

pub(in crate::rules_text) fn render_prefix(
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let index = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: ActionKind::RevealHandDiscardByChooser,
                    ..
                }
            )
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "revealed discard action",
        ))?;
    let mut prefix = program.clone();
    prefix.operations.truncate(index + 1);
    prefix.operations.push(vizier_rules::Operation::Return);
    let decoder = ProgramDecoder::new(&prefix)?;
    let [player, chooser, count, excluded] =
        decoder.action(ActionKind::RevealHandDiscardByChooser)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "revealed hand discard operands",
        ));
    };
    decoder.require_validated_target(*player)?;
    decoder.require_player_parameter(*chooser)?;
    if decoder.integer(*count)? != 1
        || decoder.integer(*excluded)? != i64::from(PermanentType::Land.runtime_bit())
        || ability.targets.len() != 1
        || ability.targets[0].predicate != TargetPredicate::OpponentPlayer
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "revealed nonland discard contract",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.");
    Ok(output.finish())
}

/// Render only the closed, positive type operand; legacy exclusion masks are
/// never interpreted as spell types.
pub(super) fn render_spell_types(
    catalog: &DefinitionCatalog,
    _source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("revealed spell discard contract");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, chooser, count, operand] =
        decoder.action(ActionKind::RevealHandSpellDiscardByChooser)?
    else {
        return Err(invalid());
    };
    decoder.require_validated_target(*player)?;
    decoder.require_player_parameter(*chooser)?;
    if decoder.integer(*count)? != 1
        || ability.targets.len() != 1
        || ability.targets[0].predicate != TargetPredicate::OpponentPlayer
    {
        return Err(invalid());
    }
    let description =
        match vizier_rules::RevealedHandSpellTypes::from_operand(decoder.integer(*operand)?) {
            Some(vizier_rules::RevealedHandSpellTypes::Instant) => "an instant card",
            Some(vizier_rules::RevealedHandSpellTypes::Sorcery) => "a sorcery card",
            Some(vizier_rules::RevealedHandSpellTypes::InstantOrSorcery) => {
                "an instant or sorcery card"
            }
            None => return Err(invalid()),
        };
    let mut output = TokenBuilder::default();
    output.text("Target opponent reveals their hand. You choose ");
    output.text(description);
    output.text(" from it. That player discards that card.");
    Ok(output.finish())
}
