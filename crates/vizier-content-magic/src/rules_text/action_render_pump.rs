//! Pump and regeneration abilities: the typed decoders class coverage shares
//! with the renderer, and the renderers built on them.

use super::super::decode::ProgramDecoder;
use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_power_toughness_modifier,
    effect_recipient, object_subject,
};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::resolution_program;
use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, ManaSymbol, NumberExpr,
    StaticOperation, decode_static_operation, regeneration_shield_rider,
};
use vizier_rules::DurationKind;

#[path = "action_render_pump/controlled_creature_count.rs"]
mod controlled_creature_count;

/// A regeneration ability's typed effect: its resolution program regenerates
/// its one validated recipient (the source when the ability has no targets).
/// Shared by the renderer and compiled class coverage.
pub(crate) fn decode_regenerate(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.regenerate_target()
}

pub(in crate::rules_text) fn render_regenerate(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    decode_regenerate(catalog, ability)?;
    if let Some((_, rider)) = regeneration_shield_rider::linked(catalog, ability) {
        return render_regenerate_with_rider(catalog, face, ability, rider);
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Regenerate ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(".");
    if regeneration_shield_rider::linked_control(catalog, ability).is_some() {
        output.text(" You gain control of that creature if it regenerates this way.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_regenerate_with_rider(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    rider: CounterKind,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "regeneration activation",
        ))?;
    let mut output = TokenBuilder::default();
    if let Some(counter) = activation.variable_mana_cost_counter {
        let cost = activation.mana_cost.and_then(|id| catalog.cost(id));
        if !cost.is_some_and(|cost| cost.symbols == [ManaSymbol::Variable]) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one mana per source counter",
            ));
        }
        output.text("Pay ");
        output.token(RulesTextToken::ManaSymbol(ManaSymbol::Generic(1)));
        output.text(" for each ");
        output.token(RulesTextToken::Counter(counter));
        output.text(" counter on ");
        output.extend(object_subject(catalog, face, false));
        output.text(": ");
    } else {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Regenerate ");
    output.extend(object_subject(catalog, face, false));
    output.text(". ");
    append_rider(&mut output, rider);
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(in crate::rules_text) fn render_regeneration_rider(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    append_rider(
        &mut output,
        regeneration_shield_rider::for_child(catalog, ability).ok_or(
            RulesTextErrorKind::InvalidProgramShape("linked regeneration rider"),
        )?,
    );
    Ok(output.finish())
}

fn append_rider(output: &mut TokenBuilder, counter: CounterKind) {
    output.text("When it regenerates this way, put a ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" counter on it.");
}

/// A pump ability's typed effect: the change and its duration, decoded from
/// its programs. Shared by the renderer and compiled class coverage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DecodedPump {
    pub(crate) power: NumberExpr,
    pub(crate) toughness: NumberExpr,
    pub(crate) duration: DurationKind,
}

pub(crate) fn decode_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<DecodedPump, RulesTextErrorKind> {
    let continuous_id =
        *ability
            .programs
            .continuous
            .first()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "pump continuous contribution",
            ))?;
    if ability.programs.continuous.len() != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one pump continuous contribution",
        ));
    }
    let continuous =
        catalog
            .program(continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered pump contribution",
            ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed captured pump contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured power and toughness contribution",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let duration = if decoder
        .require_continuous_effect(&DurationKind::UntilEndOfTurn)
        .is_ok()
    {
        DurationKind::UntilEndOfTurn
    } else if decoder
        .require_continuous_effect(&DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::EffectController,
        })
        .is_ok()
    {
        DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::EffectController,
        }
    } else {
        decoder.require_continuous_effect(&DurationKind::WhileSourceRemainsTapped)?;
        DurationKind::WhileSourceRemainsTapped
    };
    decoder.require_continuous_target_capture(ability, target_capture)?;
    Ok(DecodedPump {
        power: decoder.captured_number(power_capture)?,
        toughness: decoder.captured_number(toughness_capture)?,
        duration,
    })
}

pub(in crate::rules_text) fn render_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        && program.operations.iter().any(|op| {
            matches!(
                op,
                vizier_rules::Operation::Choose {
                    kind: vizier_rules::DecisionKind::Boolean,
                    ..
                }
            )
        })
    {
        return super::super::modal_render::render_attached_pump_choice(catalog, face, ability);
    }
    if ability.targets.len() >= 2 {
        return super::targeted_pump_sequence::render(catalog, face, ability);
    }
    if let Ok(tokens) = super::super::object_count_render::render_pump(catalog, face, ability) {
        return Ok(tokens);
    }
    if let Some(tokens) = controlled_creature_count::render(catalog, face, ability)? {
        return Ok(tokens);
    }
    let DecodedPump {
        power,
        toughness,
        duration,
    } = decode_pump(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    match duration {
        DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::EffectController,
        } => output.text(" until your next turn."),
        DurationKind::UntilEndOfTurn => output.text(" until end of turn."),
        DurationKind::WhileSourceRemainsTapped => {
            output.text(" for as long as ");
            output.extend(object_subject(catalog, face, false));
            output.text(" remains tapped.");
        }
        DurationKind::UntilEndOfCombat
        | DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::PermittedPlayer,
        }
        | DurationKind::WhileSource
        | DurationKind::WhileConditions(_)
        | DurationKind::UntilNextStep { .. }
        | DurationKind::DuringNextTurn { .. }
        | DurationKind::UntilOccurrence(_)
        | DurationKind::Permanent => {
            unreachable!("validated pump duration")
        }
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
