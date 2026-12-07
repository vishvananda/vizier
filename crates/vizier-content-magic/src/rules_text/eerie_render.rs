//! Decode Eerie's disjunction and ordinary effects from typed programs.
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProposalKind, SelectorKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("enchantment-entry or full Room unlock");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let enchantment = catalog
        .registries
        .card_types
        .id_for("Enchantment")
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.additional_events != [TriggerEventKind::RoomFullyUnlocked]
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![enchantment]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.exclude_source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.step.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let mut effect = if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                ..
            }
        )
    }) {
        let count = decoder.surveil_count()?;
        let mut output = TokenBuilder::default();
        output.text("Surveil ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Digits,
        }));
        output.text(".");
        output.finish()
    } else if program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::PlayersInTurnOrder,
                ..
            }
        )
    }) {
        super::group_life_loss_render::render(catalog, face, ability)?
    } else if decoder.proposal(ProposalKind::Draw).is_ok() {
        super::numeric_render::render_draw(catalog, face, ability, !ability.targets.is_empty())?
    } else if !ability.targets.is_empty() && decoder.proposal(ProposalKind::CounterChange).is_ok() {
        super::entry_target_counter_render::render_effect(catalog, face, ability)?
    } else if super::zone_render::decode_mill_target_player(program).is_ok() {
        super::zone_render::render_mill_target_player(catalog, face, ability)?
    } else {
        super::source_trigger_effect_render::render(catalog, ability)?
    };
    match effect.first_mut().ok_or_else(invalid)? {
        RulesTextToken::Text(text) => text
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase(),
        RulesTextToken::PlayerReference(_, case) => *case = TermCase::Lowercase,
        _ => return Err(invalid()),
    }
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability) == Some("trigger.eerie") {
        output.text("Eerie — ");
    }
    output
        .text("Whenever an enchantment you control enters and whenever you fully unlock a Room, ");
    output.extend(effect);
    Ok(output.finish())
}
