//! Decode the controller's second-spell trigger and its ordinary effect programs.
use super::{
    decode::ProgramDecoder,
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("controller second spell trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::SpellCast
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.observation_condition != Some(TriggerObservationCondition::SpellCastOrdinal(2))
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability) == Some("trigger.flurry") {
        output.text("Flurry — ");
    }
    output.text("Whenever you cast your second spell each turn, ");
    output.extend(effects(catalog, face, ability)?);
    Ok(output.finish())
}

fn effects(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("second spell effects");
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let counter_scry = matches!(
        program.operations.get(2),
        Some(Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        })
    ) && matches!(
        program.operations.get(3),
        Some(Operation::ResolveRegion { .. })
    );
    let damage_life = matches!(
        program.operations.get(2),
        Some(Operation::Simultaneous { .. })
    ) && matches!(
        program.operations.get(4),
        Some(Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            ..
        })
    );
    if counter_scry || damage_life {
        // Decode each independent instruction with its canonical decoder and bindings.
        let mut copied = catalog.clone();
        let mut first = program.clone();
        first.operations = program.operations[..3].to_vec();
        first.operations.push(Operation::Return);
        first
            .parameters
            .retain(|p| (p.value_type == ValueType::Player) != counter_scry);
        copied.programs[id.index() as usize] = first;
        let mut tokens = ordinary(&copied, face, ability)?;
        let mut tail = program.clone();
        tail.operations = program.operations[3..].to_vec();
        tail.parameters
            .retain(|p| p.value_type == ValueType::Player);
        copied.programs[id.index() as usize] = tail;
        let mut rest = ordinary(&copied, face, ability)?;
        if damage_life {
            let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
                return Err(invalid());
            };
            last.strip_suffix('.').ok_or_else(invalid)?;
            last.pop();
            tokens.push(RulesTextToken::Text(" and ".to_owned()));
        } else {
            tokens.push(RulesTextToken::Text(" ".to_owned()));
            if let Some(RulesTextToken::Text(text)) = rest.first_mut() {
                text.get_mut(..1)
                    .ok_or_else(invalid)?
                    .make_ascii_uppercase();
            }
        }
        tokens.extend(rest);
        return Ok(tokens);
    }
    ordinary(catalog, face, ability)
}

fn ordinary(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if program.operations.iter().any(|op| {
        matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                ..
            }
        )
    }) {
        let count = ProgramDecoder::new(program)?.scry_count(false)?;
        return Ok(vec![RulesTextToken::Text(format!("scry {count}."))]);
    }
    let mut instruction = ability.clone();
    instruction.trigger = None;
    let mut tokens = super::each_opponent_damage_render::render(catalog, face, ability)
        .or_else(|_| super::numeric_render::render_damage(catalog, face, &instruction))
        .or_else(|_| super::misc_render::render_token_creation(catalog, face, &instruction))
        .or_else(|_| super::source_trigger_effect_render::render(catalog, ability))?;
    if let Some(RulesTextToken::Text(text)) = tokens.first_mut() {
        text.get_mut(..1)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("effect initial"))?
            .make_ascii_lowercase();
    }
    Ok(tokens)
}
