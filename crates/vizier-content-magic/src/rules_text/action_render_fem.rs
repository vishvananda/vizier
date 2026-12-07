use super::super::decode::ProgramDecoder;
use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};
use vizier_rules::ActionKind;

pub(in crate::rules_text) fn render_delayed_unblocked_counter(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one delayed unblocked creature target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::super::SemanticTokenKind::CardType),
    )?;
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || !matches!(
            &target.predicate,
            TargetPredicate::SourceControllerPermanentTypes(required_types)
                if required_types.as_slice() == [creature]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "delayed unblocked creature target",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "delayed unblocked activated ability",
        ))?;
    if !ability.additional_costs.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "delayed unblocked ability has no additional cost",
        ));
    }
    ProgramDecoder::new(super::resolution_program(catalog, ability)?)?
        .require_action(ActionKind::CreateDelayedTriggeredAbility)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This turn, when target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" attacks and isn't blocked, it assigns no combat damage this turn and you put a ");
    output.token(RulesTextToken::Counter(crate::CounterKind::Cube));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(in crate::rules_text) fn render_coordinated_land_selection(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated coordinated land-selection procedure",
        ))?;
    if !ability.targets.is_empty() || ability.additional_costs.len() != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "activated coordinated land-selection procedure",
        ));
    }
    let program = super::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "resource controller",
        ));
    };
    let [
        vizier_rules::Operation::Select {
            out: players,
            selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
            inputs: selected,
            ..
        },
        vizier_rules::Operation::ConstInt { out: mode, .. },
        vizier_rules::Operation::ConstInt { out: parameter, .. },
        vizier_rules::Operation::ApplyAction {
            kind: ActionKind::EachPlayerResourceSequence,
            inputs,
            ..
        },
        vizier_rules::Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "coordinated resource program",
        ));
    };
    if !selected.is_empty()
        || controller.value_type != vizier_rules::ValueType::Player
        || inputs.as_slice() != [*players, *mode, *parameter, *controller]
        || vizier_rules::ResourceSequenceKind::from_operands(
            decoder.integer(*mode)?,
            decoder.integer(*parameter)?,
        ) != Some(vizier_rules::ResourceSequenceKind::CoordinatedTapAndLandDestruction)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "coordinated resource operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Each player may tap any number of untapped white creatures they control. For each creature tapped this way, that player chooses up to two Plains. Then destroy all Plains that weren't chosen this way by any player.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
