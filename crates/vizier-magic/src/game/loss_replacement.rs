//! A one-use replacement of its controller's next game loss (rule 614.1a).
//! Keep the creating ability on the public rule through the order decision.
//! Only the chosen alternative ends, before running its event body (616.1).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, DefinitionCatalog, ProgramId,
};
use vizier_core::PlayerId;
use vizier_rules::{ActionKind, Capability, DurationKind};

use super::event_body::BodyRule;
use super::query::RulesQuery;
use super::{EngineFault, effect_creation};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    PendingTrigger, PendingTriggerOrigin, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource,
    TypedValue,
};

pub(super) const NEXT_LOSS: RuleTag = RuleTag(70_509);

pub(super) fn creates(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.programs.event_body.is_some()
        && ability
            .programs
            .resolution
            .and_then(|program| catalog.program(program))
            .is_some_and(|program| {
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::ReplaceNextGameLoss))
            })
}

pub(super) fn create(
    query: RulesQuery<'_>,
    id: EffectId,
    source: ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    ability: AbilityDefId,
    duration: &DurationKind,
) -> Result<MagicEventKind, EngineFault> {
    if !matches!(duration, DurationKind::UntilEndOfTurn) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let effect = EffectState {
        id,
        game: query.address().game,
        flow: Some(query.active_flow_id()),
        duration: effect_creation::effect_duration(query, duration.clone(), &source, controller),
        source: RulesSource::Object(source),
        controller: Some(controller),
        created_at: query.next_timestamp(),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Requirement,
            query: NEXT_LOSS,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::AbilityDefinition(ability)],
    };
    if !validate(query, &effect) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(effect)))
}

pub(super) fn is_rule(effect: &EffectState) -> bool {
    matches!(&effect.kind, EffectKind::Query(rule) if rule.query == NEXT_LOSS)
}

/// Both recipient boundaries check the link to the pinned event body.
pub(super) fn validate(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    if !is_rule(effect) {
        return true;
    }
    let [TypedValue::AbilityDefinition(ability)] = effect.captured.as_slice() else {
        return false;
    };
    let catalog = query.pack.catalog();
    let Some(definition) = catalog.ability(*ability) else {
        return false;
    };
    let source = match &effect.source {
        RulesSource::Object(reference) => query.reference_object(reference),
        RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => None,
    };
    let Some(source) = source else {
        return false;
    };
    let bound = match definition.kind {
        AbilityKind::Spell => {
            matches!(&source.role, ObjectRole::Spell(spell)
                if spell.program == effect.program && Some(spell.controller) == effect.controller)
                && source
                    .representation
                    .card_like()
                    .and_then(|card| query.pack.spell_ability_definition_for_face(card.face.face))
                    .is_some_and(|spell| spell.id == *ability)
        }
        // A permanent may have changed controllers since activation.
        AbilityKind::Activated => effect.controller.is_some(),
        AbilityKind::Triggered | AbilityKind::Static => false,
    };
    bound
        && matches!(&effect.kind, EffectKind::Query(rule)
            if rule.kind == RuleQueryKind::Requirement && rule.predicate.is_none() && rule.priority == 0)
        && effect.flow == Some(query.active_flow_id())
        && matches!(effect.duration, Duration::UntilEndOfTurn(_))
        && definition.programs.resolution == Some(effect.program)
        && creates(catalog, definition)
}

fn available(query: RulesQuery<'_>, effect: &EffectState, player: PlayerId) -> bool {
    is_rule(effect) && effect.controller == Some(player) && query.duration_active(&effect.duration)
}

/// Called only for an otherwise legal loss, including a directed loss.
pub(super) fn rules(query: RulesQuery<'_>, player: PlayerId) -> Result<Vec<BodyRule>, EngineFault> {
    let mut rules = super::event_body::rules(
        query,
        player,
        &vizier_content_magic::StaticRestriction::ReplaceGameLossWithBody,
    )?;
    if query.pack.has_event_bodies() {
        for (_, effect) in query.effects() {
            if !available(query, effect, player) {
                continue;
            }
            let (RulesSource::Object(source), [TypedValue::AbilityDefinition(ability)]) =
                (&effect.source, effect.captured.as_slice())
            else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            rules.push(BodyRule::created(query, *ability, source.clone(), player)?);
        }
    }
    Ok(rules)
}

pub(super) fn directed(
    query: RulesQuery<'_>,
    player: PlayerId,
    after: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let reason = crate::state::EndReason::Rule(super::loss::DIRECTED_LOSS_RULE);
    if let Some(loss) = super::loss::attempt(query, player, reason)? {
        let alternatives = rules(query, player)?;
        if alternatives.is_empty() {
            after.push(loss);
        } else {
            super::event_body::record(query, after, alternatives, &[TypedValue::Player(player)])?;
        }
    }
    Ok(())
}

/// A pending record and its creator refer to the same incarnation. Neither
/// follows the card into exile. A second indistinguishable rule stays live.
pub(super) fn consume(
    query: RulesQuery<'_>,
    trigger: &PendingTrigger,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let PendingTriggerOrigin::Card {
        source, ability, ..
    } = &trigger.origin
    else {
        return Ok(());
    };
    let catalog = query.pack.catalog();
    if !catalog
        .ability(*ability)
        .is_some_and(|definition| creates(catalog, definition))
    {
        return Ok(());
    }
    for (id, effect) in query.effects() {
        if !available(query, effect, trigger.controller)
            || effect.captured.as_slice() != [TypedValue::AbilityDefinition(*ability)]
        {
            continue;
        }
        let RulesSource::Object(mut creator) = effect.source.clone() else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if query.resume_information_reference(&mut creator).is_some() && creator == *source {
            events.push(MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(effect.clone()),
            });
            return Ok(());
        }
    }
    Err(EngineFault::InvalidResolutionEffect)
}

/// The observer can retain this wait only when the queue names exactly the
/// controller's public one-use effects. No decision handle travels with it.
pub(super) fn public_order(
    graph: &crate::SemanticReferenceGraph,
    pack: Option<&crate::CardPack>,
) -> bool {
    use crate::{SemanticCostSource, SemanticQueuedTrigger, SemanticTriggerCapture};

    let Some(order) = &graph.pending_trigger_order else {
        return false;
    };
    let player = order.decision_player;
    if order.queued.len() < 2
        || !graph
            .decision_control
            .is_some_and(|control| control.subject == player && control.authority != graph.viewer)
    {
        return false;
    }
    let mut alternatives = std::collections::BTreeMap::new();
    for effect in &graph.effects {
        let rule = match &effect.kind {
            EffectKind::Query(rule) => rule,
            EffectKind::Continuous(_)
            | EffectKind::Replacement(_)
            | EffectKind::Prevention(_)
            | EffectKind::DelayedTrigger(_)
            | EffectKind::Scheduled(_) => continue,
        };
        if rule.query != NEXT_LOSS || effect.controller != Some(player) {
            continue;
        }
        let source = match effect.source {
            SemanticCostSource::Object(source) => source,
            SemanticCostSource::Ability(_)
            | SemanticCostSource::Rule(_)
            | SemanticCostSource::Format(_) => return false,
        };
        let [TypedValue::AbilityDefinition(id)] = effect.captured.as_slice() else {
            return false;
        };
        if rule.kind != RuleQueryKind::Requirement
            || rule.predicate.is_some()
            || rule.priority != 0
            || !matches!(effect.duration, Duration::UntilEndOfTurn(_))
            || pack.is_some_and(|pack| {
                !pack.catalog().ability(*id).is_some_and(|ability| {
                    creates(pack.catalog(), ability)
                        && ability.programs.resolution == Some(effect.program)
                })
            })
        {
            return false;
        }
        *alternatives.entry((source, *id)).or_insert(0_usize) += 1;
    }
    for row in &order.queued {
        let (source, body) = match row {
            SemanticQueuedTrigger::Card {
                source,
                announcement,
            } => (*source, announcement),
            SemanticQueuedTrigger::Inherent(_) => return false,
        };
        if body.is_copy
            || body.owner != player
            || body.controller != player
            || body.cardpack_hash != graph.cardpack_hash
            || !body.color_words.is_empty()
            || body.captures.as_slice() != [SemanticTriggerCapture::Player(player)]
        {
            return false;
        }
        let Some(count) = alternatives.get_mut(&(source, body.definition)) else {
            return false;
        };
        if *count == 0 {
            return false;
        }
        *count -= 1;
    }
    alternatives.values().all(|count| *count == 0)
}
