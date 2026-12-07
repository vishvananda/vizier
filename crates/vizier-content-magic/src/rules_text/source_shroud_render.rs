use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, Operation, ProgramKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextToken,
    UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
};

use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, effect_recipient,
};
use super::super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_source_wording(catalog, face, ability, false)
}

pub(super) fn render_explicit_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_source_wording(catalog, face, ability, true)
}

fn render_with_source_wording(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    explicit_source: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered source shroud resolution program",
        ))?;
    let [source, ability_parameter] = resolution.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source shroud resolution parameters",
        ));
    };
    let [
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::AsTarget {
            out: source_target,
            input: source_input,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: shroud_duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: continuous_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstDuration {
            out: untap_duration,
            value:
                DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep,
                },
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs: replacement_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = resolution.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source shroud resolution operations",
        ));
    };
    if resolution.kind != ProgramKind::Resolution
        || resolution.captures
            != [CaptureSpec {
                tag: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        || source.value_type != ValueType::Object
        || ability_parameter.value_type != ValueType::Ability
        || source_target.value_type != ValueType::Target
        || source_input != source
        || tap_inputs.as_slice() != [*source_target, *tapped]
        || captured != source
        || *capture_tag != UNTAP_STEP_RESTRICTION_TARGET_CAPTURE
        || shroud_duration.value_type != ValueType::Duration
        || continuous_inputs.as_slice() != [*ability_parameter, *shroud_duration]
        || untap_duration.value_type != ValueType::Duration
        || replacement_inputs.as_slice() != [*ability_parameter, *untap_duration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source shroud resolution contract",
        ));
    }

    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gains shroud until end of turn and doesn't untap during your next untap step.");
    output.text(if explicit_source {
        " Tap this creature."
    } else {
        " Tap it."
    });
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
