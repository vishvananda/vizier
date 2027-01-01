//! The body that runs in place of a replaced event, such as "If you would
//! lose the game, instead exile this creature" (rule 614.1a).
//!
//! The step that performs the event queues one record in the same batch. The
//! record is a pending trigger whose program is the event body of its ability,
//! so it takes the stack, the codecs and the independent roots of triggered
//! abilities. It differs in three ways: no state-based action is checked and
//! no other ability takes the stack while a record waits, and the engine
//! resolves it without priority.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, DefinitionCatalog, ProgramId, StaticRestriction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability, Operation, Program};

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    EffectKind, EffectState, MagicEventKind, MagicState, NEXT_DRAW_BODY_CLASS, ObjectReference,
    ObjectRole, PendingTrigger, PendingTriggerOrigin, RegionPlacement, StackAbilityKind, TargetRef,
    TriggerId, TriggerPlacement, TypedValue, ZoneChangeRequest, ZoneKind,
};

/// A rule of one permanent that replaces an event of its controller.
pub(super) struct BodyRule {
    ability: AbilityDefId,
    program: ProgramId,
    source: ObjectReference,
    controller: PlayerId,
}

impl BodyRule {
    /// The permanent that states the rule, while it is where it was.
    pub(super) fn source_id(&self) -> Option<ObjectId> {
        if let ObjectReference::Live(source) = self.source {
            Some(source)
        } else {
            None
        }
    }

    /// The body of an effect that `ability` created. The source may have left
    /// its zone, as a spell that has resolved has.
    pub(super) fn created(
        query: RulesQuery<'_>,
        ability: AbilityDefId,
        mut source: ObjectReference,
        controller: PlayerId,
    ) -> Result<Self, EngineFault> {
        let program = query
            .pack
            .catalog()
            .ability(ability)
            .and_then(|definition| definition.programs.event_body)
            .ok_or(EngineFault::ProgramEvaluation)?;
        query
            .resume_information_reference(&mut source)
            .ok_or(EngineFault::ProgramEvaluation)?;
        Ok(Self {
            ability,
            program,
            source,
            controller,
        })
    }
}

/// The last value of the record of a created effect, when the body names a
/// target. A record without the slot has only the values of the event.
fn target_slot<'a>(
    program: &vizier_rules::Program,
    captured: &'a [TypedValue],
) -> Option<&'a TypedValue> {
    let names_one = program
        .parameters
        .iter()
        .any(|parameter| parameter.value_type == vizier_rules::ValueType::Target);
    match captured {
        [_, .., last] if names_one => Some(last),
        _ => None,
    }
}

/// The target that a prevention stored for its event body. A target that was
/// gone when the effect started leaves no target.
pub(super) fn target(
    query: RulesQuery<'_>,
    definition: &vizier_content_magic::AbilityDefinition,
    program: &vizier_rules::Program,
    captured: &[TypedValue],
) -> Option<TargetRef> {
    let body = definition.programs.event_body?;
    if query.pack.catalog().program(body) != Some(program) {
        return None;
    }
    match target_slot(program, captured)? {
        TypedValue::Player(player) => Some(TargetRef::Player(*player)),
        TypedValue::Object(object) => Some(TargetRef::Object(query.reference_object(object)?.id)),
        TypedValue::Bool(_)
        | TypedValue::Integer(_)
        | TypedValue::Component(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::Color(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::Rule(_) => None,
    }
}

pub(super) fn is_body(
    catalog: &DefinitionCatalog,
    ability: AbilityDefId,
    program: ProgramId,
) -> bool {
    catalog
        .ability(ability)
        .is_some_and(|definition| definition.programs.event_body == Some(program))
}

pub(super) fn is_body_trigger(catalog: &DefinitionCatalog, trigger: &PendingTrigger) -> bool {
    match &trigger.origin {
        PendingTriggerOrigin::Card {
            ability, program, ..
        } => is_body(catalog, *ability, *program),
        PendingTriggerOrigin::Inherent(_) => false,
    }
}

/// The number of instructions of `operations` that make events. An
/// instruction in a block counts twice, because a loop repeats it.
fn effects(operations: &[Operation]) -> usize {
    operations
        .iter()
        .map(|operation| {
            let own = usize::from(matches!(
                operation,
                Operation::ProposeEvent { .. }
                    | Operation::ProposeEventWithResult { .. }
                    | Operation::ProposeZoneMoveThen { .. }
                    | Operation::ApplyAction { .. }
            ));
            let within = vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .map(effects)
                .sum::<usize>();
            own + within * 2
        })
        .sum()
}

/// Whether the instruction cursor has to run `program`: a static rule of a
/// permanent or a created effect has an event body, and an instruction can
/// follow the event that the body replaces. A body in place of a draw matters
/// only to a program that can draw. An ability that would create such an
/// effect has not done so yet. Linear in the permanents, the effects and the
/// program.
pub(super) fn needs_cursor(query: RulesQuery<'_>, program: &Program) -> bool {
    if !query.pack.has_event_bodies() || effects(&program.operations) < 2 {
        return false;
    }
    let draws = draws(query, program);
    if query.effects().any(|(_, effect)| {
        super::prevention::described::has_body(effect)
            || draws && draws_a_body(effect)
            || super::loss_replacement::is_rule(effect)
                && program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::LoseGame))
    }) {
        return true;
    }
    let battlefield = query.location(ZoneKind::Battlefield, None);
    query
        .battlefield_ability_sources(battlefield)
        .iter()
        .any(|source| {
            query
                .current_characteristics_shared(*source)
                .is_ok_and(|characteristics| {
                    characteristics.abilities.iter().any(|ability| {
                        query
                            .pack
                            .catalog()
                            .ability(*ability)
                            .is_some_and(|ability| {
                                ability.kind == AbilityKind::Static
                                    && ability.programs.event_body.is_some()
                                    && (draws || !replaces_draws(query, ability))
                            })
                    })
                })
        })
}

/// Whether an instruction of `program` can make a player draw. A gain of life
/// draws while a rule replaces it with draws.
fn draws(query: RulesQuery<'_>, program: &Program) -> bool {
    let capabilities = &program.required_capabilities;
    capabilities.contains(&Capability::DrawProposal)
        || [
            ActionKind::BoundedPlayerDraws,
            ActionKind::Connive,
            ActionKind::DrawRevealDiscardUnlessCardTypes,
            ActionKind::DrawThenDiscardChosen,
            ActionKind::EachPlayerResourceSequence,
            ActionKind::LibraryTopChoiceAfterDraw,
            ActionKind::MayDrawCards,
            ActionKind::ObjectSetZoneChange,
            ActionKind::RandomHandProcedure,
            ActionKind::Recruit,
            ActionKind::RevealedDraw,
            ActionKind::ThisTurnDrawnCardsLifeSettlement,
        ]
        .into_iter()
        .any(|kind| capabilities.contains(&Capability::CoreAction(kind)))
        || capabilities.contains(&Capability::LifeChangeProposal)
            && query
                .players_in_apnap_order()
                .into_iter()
                .any(|player| super::life_replacement::draws_instead(query, player).unwrap_or(true))
}

/// Whether the event body of a static `ability` runs in place of a draw.
fn replaces_draws(query: RulesQuery<'_>, ability: &AbilityDefinition) -> bool {
    query
        .pack
        .ability_static_restrictions(ability)
        .any(|(_, restriction)| matches!(restriction, StaticRestriction::DrawRule(_)))
}

/// Whether the effect replaces a draw with a body.
fn draws_a_body(effect: &EffectState) -> bool {
    matches!(
        &effect.kind,
        EffectKind::Replacement(replacement) if replacement.priority == NEXT_DRAW_BODY_CLASS
    )
}

/// The body ability on the top of the stack. It resolves before anything else
/// happens.
pub(super) fn on_stack(query: RulesQuery<'_>) -> Option<ObjectId> {
    if !query.pack.has_event_bodies() {
        return None;
    }
    let stack = query.location(ZoneKind::Stack, None);
    let top = *query.objects_in(stack).last()?;
    let ObjectRole::StackAbility(ability) = &query.object(top)?.role else {
        return None;
    };
    let triggered = match ability.kind {
        StackAbilityKind::Triggered { .. } => true,
        StackAbilityKind::ReflexiveTriggered { .. } | StackAbilityKind::Activated => false,
    };
    (triggered && is_body(query.pack.catalog(), ability.definition, ability.program)).then_some(top)
}

/// Whether `object` is the resolution of a record.
pub(super) fn resolves(query: RulesQuery<'_>, object: ObjectId) -> bool {
    let Some(ObjectRole::StackAbility(ability)) = query.object(object).map(|row| &row.role) else {
        return false;
    };
    is_body(query.pack.catalog(), ability.definition, ability.program)
}

/// The number of records that wait to take the stack. The work is linear in
/// the waiting triggers.
pub(super) fn waiting_count(query: RulesQuery<'_>) -> usize {
    if !query.pack.has_event_bodies() {
        return 0;
    }
    query
        .active_flow()
        .pending_triggers
        .iter()
        .filter(|trigger| is_body_trigger(query.pack.catalog(), trigger))
        .count()
}

/// Whether a record waits to take the stack.
pub(super) fn waiting(query: RulesQuery<'_>) -> bool {
    if !query.pack.has_event_bodies() {
        return false;
    }
    query
        .active_flow()
        .pending_triggers
        .front()
        .is_some_and(|trigger| is_body_trigger(query.pack.catalog(), trigger))
}

/// Whether a record still waits or resolves.
pub(super) fn pending(query: RulesQuery<'_>) -> bool {
    waiting(query) || on_stack(query).is_some()
}

/// The rules of permanents of `player` that replace the event that
/// `expected` names with their event body.
pub(super) fn rules(
    query: RulesQuery<'_>,
    player: PlayerId,
    expected: &StaticRestriction,
) -> Result<Vec<BodyRule>, EngineFault> {
    if !query.pack.has_event_bodies() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let characteristics = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        if characteristics.controller != Some(player) {
            continue;
        }
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
        {
            if let Some(program) = ability.programs.event_body
                && query
                    .pack
                    .ability_static_restrictions(ability)
                    .any(|(_, restriction)| restriction == expected)
                && query.static_guard_holds(*source, ability.programs.condition)?
            {
                found.push(BodyRule {
                    ability: ability.id,
                    program,
                    source: ObjectReference::Live(*source),
                    controller: player,
                });
            }
        }
    }
    Ok(found)
}

/// The ability of `source` that states the rule `program` with an event body.
pub(super) fn rule_of(
    query: RulesQuery<'_>,
    source: ObjectId,
    program: ProgramId,
) -> Result<Option<BodyRule>, EngineFault> {
    let characteristics = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(controller) = characteristics.controller else {
        return Ok(None);
    };
    Ok(characteristics
        .abilities
        .iter()
        .filter_map(|ability| query.pack.catalog().ability(*ability))
        .find(|ability| ability.programs.continuous.contains(&program))
        .and_then(|ability| {
            Some(BodyRule {
                ability: ability.id,
                program: ability.programs.event_body?,
                source: ObjectReference::Live(source),
                controller,
            })
        }))
}

/// Queue one record for each rule, ahead of the triggered abilities that
/// wait. `values` are the values of the replaced event.
///
/// The queue change joins one that `mutations` already holds, so the batch
/// states the queue once.
pub(super) fn record(
    query: RulesQuery<'_>,
    mutations: &mut Vec<MagicEventKind>,
    rules: Vec<BodyRule>,
    values: &[TypedValue],
) -> Result<(), EngineFault> {
    if rules.is_empty() {
        return Ok(());
    }
    let game = query.address().game;
    let flow = query.address().flow;
    let index = mutations.iter().position(|mutation| {
        matches!(
            mutation,
            MagicEventKind::PendingTriggersChanged { game: other, flow: of, .. }
                if *other == game && *of == flow
        )
    });
    let index = index.unwrap_or_else(|| {
        let queue = &query.active_flow().pending_triggers;
        mutations.push(MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before: queue.clone(),
            after: queue.clone(),
        });
        mutations.len() - 1
    });
    let Some(MagicEventKind::PendingTriggersChanged { after, .. }) = mutations.get_mut(index)
    else {
        return Err(EngineFault::EventApply);
    };
    if after.len().saturating_add(rules.len()) > super::MAXIMUM_LIVE_ARENA_ENTRIES {
        return Err(EngineFault::Arena);
    }
    let mut next = after
        .iter()
        .map(|trigger| trigger.id.0.saturating_add(1))
        .fold(query.next_trigger().0, u64::max);
    let position = after
        .iter()
        .take_while(|trigger| is_body_trigger(query.pack.catalog(), trigger))
        .count();
    for (position, rule) in (position..).zip(rules) {
        let id = TriggerId(next);
        next = next.checked_add(1).ok_or(EngineFault::Arena)?;
        after.insert(
            position,
            PendingTrigger {
                origin: PendingTriggerOrigin::Card {
                    ability: rule.ability,
                    program: rule.program,
                    source: rule.source,
                },
                id,
                placement: TriggerPlacement::Waiting,
                controller: rule.controller,
                caused_by: query.next_event(),
                captured: values.to_vec(),
            },
        );
    }
    Ok(())
}

/// Queue the body of each static exile that rewrote a move of `requests`.
/// The record joins the batch before the move, so the move rebinds its source
/// (rule 400.7). Linear in the requests.
pub(super) fn exiles(
    query: RulesQuery<'_>,
    mutations: &mut Vec<MagicEventKind>,
    requests: &[ZoneChangeRequest],
) -> Result<(), EngineFault> {
    let mut rules = Vec::new();
    for body in requests.iter().filter_map(|request| request.exile_body) {
        let (source, ability) = match body {
            crate::state::ExileBody::Static(source, ability) => (source, ability),
            crate::state::ExileBody::DelayedReturn(_) => continue,
        };
        let controller = query
            .current_controller(source)
            .map_err(|_| EngineFault::Characteristics)?
            .ok_or(EngineFault::ProgramEvaluation)?;
        rules.push(BodyRule::created(
            query,
            ability,
            ObjectReference::Live(source),
            controller,
        )?);
    }
    record(query, mutations, rules, &[])
}

/// As [`exiles`], for a batch that already holds its moves. A record names
/// objects as they are before the batch, so the queue changes first.
pub(super) fn exiles_first(
    query: RulesQuery<'_>,
    mut mutations: Vec<MagicEventKind>,
    requests: &[ZoneChangeRequest],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    exiles(query, &mut mutations, requests)?;
    if let Some(index) = mutations
        .iter()
        .position(|mutation| matches!(mutation, MagicEventKind::PendingTriggersChanged { .. }))
    {
        let queue = mutations.remove(index);
        mutations.insert(0, queue);
    }
    Ok(mutations)
}

/// The rules that already changed the event in whose place the resolving body
/// happens. A draw of the body is not changed by them again (rule 614.5).
pub(super) fn applied_rules(query: RulesQuery<'_>) -> Vec<ObjectId> {
    let Some(ability) = query
        .active_flow()
        .stack
        .live_resolving()
        .and_then(|object| query.object(object))
    else {
        return Vec::new();
    };
    let ObjectRole::StackAbility(ability) = &ability.role else {
        return Vec::new();
    };
    if !is_body(query.pack.catalog(), ability.definition, ability.program) {
        return Vec::new();
    }
    ability
        .captured
        .iter()
        // The first value is of the replaced event itself: an amount, or the
        // object that would act.
        .skip(1)
        .filter_map(|value| {
            if let TypedValue::Object(ObjectReference::Live(source)) = value {
                Some(*source)
            } else {
                None
            }
        })
        .collect()
}

/// Ready the records of the first player in turn order. Their controller
/// orders them, and the records of the next player follow after them. Equal
/// records can happen in only one way, so they are readied one at a time.
pub(super) fn begin_pass(query: RulesQuery<'_>) -> Option<MagicEventKind> {
    let catalog = query.pack.catalog();
    let ring = &query.active_game().player_ring;
    let active = query.active_flow().turn.player.id();
    let start = ring
        .iter()
        .position(|player| *player == active)
        .unwrap_or(0);
    let rank = |player: PlayerId| {
        ring.iter()
            .position(|candidate| *candidate == player)
            .map_or(usize::MAX, |index| {
                (index + ring.len() - start) % ring.len()
            })
    };
    let before = &query.active_flow().pending_triggers;
    let first = before
        .iter()
        .filter(|trigger| is_body_trigger(catalog, trigger))
        .map(|trigger| trigger.controller)
        .min_by_key(|player| rank(*player))?;
    let (chosen, others): (Vec<_>, Vec<_>) = before
        .iter()
        .cloned()
        .partition(|trigger| trigger.controller == first && is_body_trigger(catalog, trigger));
    let ready = if chosen.windows(2).all(|pair| equal(&pair[0], &pair[1]))
        && chosen
            .first()
            .is_some_and(|trigger| !replaces_loss(query, trigger))
    {
        1
    } else {
        chosen.len()
    };
    let after = chosen
        .into_iter()
        .enumerate()
        .map(|(index, mut trigger)| {
            if index < ready {
                trigger.placement = TriggerPlacement::Ready;
            }
            trigger
        })
        .chain(others)
        .collect();
    Some(MagicEventKind::PendingTriggersChanged {
        game: query.address().game,
        flow: query.address().flow,
        before: before.clone(),
        after,
    })
}

fn replaces_loss(query: RulesQuery<'_>, trigger: &PendingTrigger) -> bool {
    match &trigger.origin {
        PendingTriggerOrigin::Card { ability, .. } => query
            .pack
            .catalog()
            .ability(*ability)
            .is_some_and(|definition| {
                super::loss_replacement::creates(query.pack.catalog(), definition)
                    || query
                        .pack
                        .ability_static_restrictions(definition)
                        .any(|(_, rule)| *rule == StaticRestriction::ReplaceGameLossWithBody)
            }),
        PendingTriggerOrigin::Inherent(_) => false,
    }
}

/// Whether two records run the same body with the same values.
fn equal(left: &PendingTrigger, right: &PendingTrigger) -> bool {
    left.origin == right.origin && left.captured == right.captured
}

/// Whether two records replace the same event, so that only the one that
/// resolves first applies (rule 616.1).
fn same_event(query: RulesQuery<'_>, left: &PendingTrigger, right: &PendingTrigger) -> bool {
    left.captured == right.captured && replaces_loss(query, left) && replaces_loss(query, right)
}

/// Put the ordered records of one player on the stack.
pub(super) fn place(
    state: &MagicState,
    query: RulesQuery<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let catalog = query.pack.catalog();
    let queue = &query.active_flow().pending_triggers;
    let Some(first) = queue.front() else {
        return Ok(Vec::new());
    };
    let group = queue
        .iter()
        .take_while(|trigger| {
            trigger.placement == first.placement
                && trigger.controller == first.controller
                && is_body_trigger(catalog, trigger)
        })
        .collect::<Vec<_>>();
    // The last record on the stack resolves first.
    let applied = group
        .iter()
        .enumerate()
        .filter(|(index, trigger)| {
            !group[index + 1..]
                .iter()
                .any(|later| same_event(query, trigger, later))
        })
        .map(|(_, trigger)| *trigger)
        .collect::<Vec<_>>();
    let ids = state
        .objects()
        .next_ids_with_limit(applied.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let mut events = vec![MagicEventKind::PendingTriggersChanged {
        game: query.address().game,
        flow: query.address().flow,
        before: queue.clone(),
        after: queue.iter().skip(group.len()).cloned().collect(),
    }];
    for (id, trigger) in ids.into_iter().zip(applied) {
        super::loss_replacement::consume(query, trigger, &mut events)?;
        events.push(MagicEventKind::ObjectCreated {
            object: Box::new(super::triggers::trigger_object(state, query, id, trigger)),
            placement: RegionPlacement::Top,
        });
    }
    Ok(events)
}

/// The mutations that put the next waiting record on the stack while the
/// resolution that caused it waits, with the object that they create. The
/// first player in turn order goes first.
///
/// `None` if no record waits. Also `None` if that player has to order two or
/// more records: the order is then asked after the resolution ends.
pub(super) fn take_next(
    state: &MagicState,
    query: RulesQuery<'_>,
) -> Result<Option<(ObjectId, Vec<MagicEventKind>)>, EngineFault> {
    let catalog = query.pack.catalog();
    let queue = &query.active_flow().pending_triggers;
    if !queue
        .front()
        .is_some_and(|trigger| is_body_trigger(catalog, trigger))
    {
        return Ok(None);
    }
    let Some(MagicEventKind::PendingTriggersChanged { after, .. }) = begin_pass(query) else {
        return Ok(None);
    };
    let Some(player) = after.front().map(|trigger| trigger.controller) else {
        return Ok(None);
    };
    let belongs = |trigger: &PendingTrigger| {
        trigger.controller == player && is_body_trigger(catalog, trigger)
    };
    let group = after
        .iter()
        .take_while(|trigger| belongs(trigger) && trigger.placement == TriggerPlacement::Ready)
        .collect::<Vec<_>>();
    // The affected player orders competing replacements. Only place()
    // has that answer, so it alone may collapse competing records.
    let [record] = group.as_slice() else {
        return Ok(None);
    };
    let id = state
        .objects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .next()
        .ok_or(EngineFault::Arena)?;
    let mut events = vec![
        MagicEventKind::PendingTriggersChanged {
            game: query.address().game,
            flow: query.address().flow,
            before: queue.clone(),
            after: after.iter().skip(group.len()).cloned().collect(),
        },
        MagicEventKind::ObjectCreated {
            object: Box::new(super::triggers::trigger_object(state, query, id, record)),
            placement: RegionPlacement::Top,
        },
    ];
    super::loss_replacement::consume(query, record, &mut events)?;
    Ok(Some((id, events)))
}

/// The most batches that one command commits while records resolve. A body
/// that does not end its own condition would run again and again (rule
/// 104.4b).
pub(super) const MAXIMUM_BATCHES_PER_COMMAND: usize = 512;

#[cfg(test)]
mod tests {
    use vizier_core::PlayerId;
    use vizier_rules::{Program, ProgramKind, Register, ValueType};

    use super::target_slot;
    use crate::state::{ObjectReference, TypedValue};

    fn body(parameters: &[ValueType]) -> Program {
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: (0..)
                .zip(parameters)
                .map(|(index, value_type)| Register::new(index, *value_type))
                .collect(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations: Vec::new(),
        }
    }

    #[test]
    fn only_a_body_with_a_target_reads_the_last_value_of_the_record() {
        let amount = TypedValue::Integer(crate::state::GameInt::new(2));
        let source = TypedValue::Object(ObjectReference::Live(vizier_core::ObjectId::from_parts(
            1, 1,
        )));
        let player = TypedValue::Player(PlayerId(2));
        let gone = TypedValue::Integer(crate::state::GameInt::new(-1));
        let named = body(&[ValueType::Int, ValueType::Target]);
        let plain = body(&[ValueType::Int]);
        let full = [amount.clone(), source.clone(), player.clone()];
        assert_eq!(target_slot(&named, &full), Some(&player));
        // The target is gone: the slot holds no operand, not the source.
        let lost = [amount.clone(), source.clone(), gone.clone()];
        assert_eq!(target_slot(&named, &lost), Some(&gone));
        // A body with no target takes nothing from the record.
        assert_eq!(target_slot(&plain, &[amount.clone(), source]), None);
        assert_eq!(target_slot(&plain, std::slice::from_ref(&amount)), None);
    }
}
