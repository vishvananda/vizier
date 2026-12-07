//! Decode heroic from its cast predicate and ordinary typed effect program.
use vizier_rules::{ActionKind, ProposalKind};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("cast targeting source trigger");
    let trigger = ability.trigger.as_ref().ok_or(error.clone())?;
    if trigger.event != TriggerEventKind::SpellCast
        || trigger.object_filter != Some(TargetPredicate::SpellTargetingSource)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.step.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(error);
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(error.clone())?;
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|entry| entry.external_id == "trigger.heroic")
    {
        output.text("Heroic — ");
    }
    output.text("Whenever you cast a spell that targets this creature, ");
    if let Some(body) =
        super::contract_render::inspected_library_body(catalog, ability, program, false)?
    {
        output.extend(body);
    } else if let Ok([player, count]) = decoder.proposal(ProposalKind::Draw) {
        decoder.require_player_parameter(*player)?;
        if decoder.integer(*count)? != 1 {
            return Err(error);
        }
        output.text("draw a card.");
    } else if let Ok([player, amount]) = decoder.proposal(ProposalKind::LifeChange) {
        decoder.require_player_parameter(*player)?;
        let amount = decoder.integer(*amount)?;
        if amount <= 0 {
            return Err(error);
        }
        output.text("you gain ");
        output.token(number(amount));
        output.text(" life.");
    } else if decoder.action(ActionKind::ReorderRegionTop).is_ok() {
        output.text("scry ");
        output.token(number(i64::from(decoder.scry_count(false)?)));
        output.text(".");
    } else {
        let [source, _, amount] = decoder.proposal(ProposalKind::CounterChange)? else {
            return Err(error);
        };
        if program.parameters.as_slice() != [*source] || decoder.integer(*amount)? <= 0 {
            return Err(error);
        }
        let change = decoder.counter_change()?;
        let amount = decoder.integer(*amount)?;
        output.text("put ");
        if amount == 1 {
            output.text(super::fragments::counter_indefinite_article(change.counter));
        } else {
            output.token(number(amount));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(change.counter));
        output.text(if amount == 1 { " on it." } else { "s on it." });
    }
    Ok(output.finish())
}

fn number(amount: i64) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    })
}
