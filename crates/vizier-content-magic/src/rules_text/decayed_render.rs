//! Render the two executable abilities that make up Decayed as a single keyword.

use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

use crate::{AbilityDefId, AbilityDefinition, DefinitionCatalog, TriggerEventKind, TriggerSubject};

use super::decode::ProgramDecoder;
use super::schedule_payload::{PayloadAction, linked_payload};
use super::token::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken, TermCase,
};

fn anchor(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| mechanic.external_id == "keyword.decayed")
}

pub(super) fn companion(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    candidates: &[AbilityDefId],
) -> Option<AbilityDefId> {
    if !anchor(catalog, ability) {
        return None;
    }
    let mut intrinsic = catalog.intrinsic_abilities(ability.owner)?.iter().copied();
    intrinsic.find(|id| *id == ability.id)?;
    let block = intrinsic.next()?;
    (candidates.contains(&block)
        && catalog
            .ability(block)
            .is_some_and(|ability| crate::decode_cant_block(catalog, ability)))
    .then_some(block)
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    include_reminder: bool,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [attack, block] = ids else {
        return Ok(None);
    };
    let Some(attack) = catalog.ability(*attack) else {
        return Ok(None);
    };
    if companion(catalog, attack, ids) != Some(*block) {
        return Ok(None);
    }
    if validate_schedule(catalog, attack)? != "attacks" {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Decayed attack trigger",
        ));
    }
    let keyword = catalog
        .registries
        .keywords
        .id_for("Decayed")
        .ok_or(RulesTextErrorKind::MissingMechanic)?;
    let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
    if include_reminder {
        tokens.push(RulesTextToken::Text(
            " (This creature can't block. When it attacks, sacrifice it at end of combat.)"
                .to_owned(),
        ));
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::Ability(attack.id),
        tokens,
    }))
}

pub(super) fn render_sacrifice_schedule(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let event = validate_schedule(catalog, ability)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(ability.id),
        tokens: vec![RulesTextToken::Text(format!(
            "When this creature {event}, sacrifice it at end of combat."
        ))],
    })
}

fn validate_schedule(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'static str, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("combat schedules source sacrifice");
    let trigger = ability.trigger.as_ref().ok_or(invalid.clone())?;
    let event = match (trigger.event, trigger.additional_events.as_slice()) {
        (TriggerEventKind::AttackersDeclared, []) => "attacks",
        (TriggerEventKind::AttackersDeclared, [TriggerEventKind::BecomesBlocking]) => {
            "attacks or blocks"
        }
        (TriggerEventKind::BecomesBlocking, []) => "blocks",
        _ => return Err(invalid),
    };
    if trigger.subject != TriggerSubject::Source
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid);
    }
    let program = ability
        .programs
        .resolution
        .and_then(|program| catalog.program(program))
        .ok_or(invalid.clone())?;
    let boundary = ProgramDecoder::new(program)?.captured_subject_scheduled_boundary()?;
    if boundary != ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat)
        || linked_payload(catalog, ability, Some(boundary)).is_none_or(|(payload, _)| {
            !matches!(payload.action, PayloadAction::Sacrifice) || payload.attacked.is_some()
        })
    {
        return Err(invalid);
    }
    Ok(event)
}

pub(super) fn token_reminder(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .token_definitions
        .iter()
        .filter_map(|id| catalog.token(*id))
        .any(|token| {
            token
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .any(|ability| companion(catalog, ability, &token.abilities).is_some())
        })
}
