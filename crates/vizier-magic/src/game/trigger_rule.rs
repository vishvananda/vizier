//! Rules about how often an ability triggers (rules 603.2 and 603.2d).
//!
//! A rule applies as the ability triggers: it adds an instance, or the ability
//! does not trigger. Each instance is an ordinary pending trigger, which makes
//! its own choices and is ordered with the others (rule 603.3b). Each place
//! that turns an event into triggers asks this module.
//!
//! The work is one pass over the battlefield for each event that made a
//! trigger, only in a catalog with such a rule, and then one pass over the
//! live rules for each trigger and each object of its event.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, TriggerCauseEvent, TriggerEventKind,
    TriggerRuleDefinition, TriggerRuleEffect, TriggerRuleFilter,
};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::{RulesQuery, bound_predicate_holds};
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::state::{
    FlowAddress, MagicEventKind, MagicState, ObjectReference, ObjectRole, ZoneChangeBatch, ZoneKind,
};

/// What one object did in the event that abilities observe.
#[derive(Debug, Clone, Default)]
pub(super) struct Cause {
    /// The permanent as it exists after it entered (rule 603.6a).
    entered: Option<ObjectReference>,
    /// The permanent as it last existed before it left (rule 603.10a).
    left: Option<ObjectReference>,
    died: bool,
    attacked: Option<ObjectReference>,
    /// The spell that was cast or copied.
    spell: Option<ObjectReference>,
    turned_face_up: Option<ObjectReference>,
    drew: bool,
    gained_life: Option<PlayerId>,
}

impl Cause {
    pub(super) fn zone_change(
        from: Option<AbilityZone>,
        to: Option<AbilityZone>,
        before: Option<ObjectReference>,
        after: &ObjectReference,
    ) -> Self {
        let battlefield = Some(AbilityZone::Battlefield);
        let entered =
            (to == battlefield && from != battlefield && matches!(after, ObjectReference::Live(_)))
                .then(|| after.clone());
        let left = if from == battlefield { before } else { None };
        Self {
            entered,
            died: left.is_some() && to == Some(AbilityZone::Graveyard),
            left,
            ..Self::default()
        }
    }

    pub(super) fn attack(attacker: ObjectId) -> Self {
        Self {
            attacked: Some(ObjectReference::Live(attacker)),
            ..Self::default()
        }
    }

    pub(super) fn cast_or_copy(spell: ObjectReference) -> Self {
        Self {
            spell: Some(spell),
            ..Self::default()
        }
    }

    /// What an event other than a zone change did.
    pub(super) fn of_event(kind: &MagicEventKind) -> Option<Self> {
        if let MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        } = kind
        {
            return (before.face_down.is_some() && after.face_down.is_none()).then(|| Self {
                turned_face_up: Some(ObjectReference::Live(*object)),
                ..Self::default()
            });
        }
        if let MagicEventKind::CardsDrawn { .. } = kind {
            return Some(Self {
                drew: true,
                ..Self::default()
            });
        }
        if let MagicEventKind::LifeChanged {
            player,
            before,
            after,
            ..
        } = kind
            && after > before
        {
            return Some(Self {
                gained_life: Some(*player),
                ..Self::default()
            });
        }
        None
    }

    /// Whether this is an event that `event` names for a rule of `controller`,
    /// and `matches` accepts its object. An event of a player has no object.
    fn is_named(
        &self,
        event: TriggerCauseEvent,
        controller: PlayerId,
        matches: impl FnOnce(Option<&ObjectReference>) -> bool,
    ) -> bool {
        match event {
            TriggerCauseEvent::Draws => self.drew && matches(None),
            TriggerCauseEvent::ControllerGainsLife => {
                self.gained_life == Some(controller) && matches(None)
            }
            TriggerCauseEvent::CastsOrCopies
            | TriggerCauseEvent::TurnsFaceUp
            | TriggerCauseEvent::Enters
            | TriggerCauseEvent::Dies
            | TriggerCauseEvent::LeavesBattlefield
            | TriggerCauseEvent::Attacks => self
                .object(event)
                .is_some_and(|object| matches(Some(object))),
        }
    }

    fn object(&self, event: TriggerCauseEvent) -> Option<&ObjectReference> {
        match event {
            TriggerCauseEvent::Enters => self.entered.as_ref(),
            TriggerCauseEvent::Dies => self.left.as_ref().filter(|_| self.died),
            TriggerCauseEvent::LeavesBattlefield => self.left.as_ref(),
            TriggerCauseEvent::Attacks => self.attacked.as_ref(),
            TriggerCauseEvent::CastsOrCopies => self.spell.as_ref(),
            TriggerCauseEvent::TurnsFaceUp => self.turned_face_up.as_ref(),
            TriggerCauseEvent::Draws | TriggerCauseEvent::ControllerGainsLife => None,
        }
    }
}

/// One rule of a static ability that works now.
#[derive(Debug, Clone)]
struct ActiveRule {
    /// The permanent with the static ability.
    source: ObjectReference,
    controller: PlayerId,
    ability: AbilityDefId,
    instances: usize,
}

/// The rules that apply to the triggers of one event in one flow.
#[derive(Debug, Default)]
pub(super) struct Rules {
    current: Vec<ActiveRule>,
    /// The rules as they were before permanents left. An ability that looks
    /// back at the event reads these (rule 603.10a).
    before: Option<Vec<ActiveRule>>,
}

/// The rules as they were before a zone change took permanents from the
/// battlefield.
#[derive(Debug)]
pub(super) struct Departing {
    address: FlowAddress,
    rules: Vec<ActiveRule>,
}

impl Departing {
    /// Read the rules before the batch is applied. A rule source that leaves
    /// is named as it last existed.
    pub(super) fn snapshot(
        state: &MagicState,
        queries: RulesEnvironment<'_>,
        batch: &ZoneChangeBatch,
    ) -> Result<Option<Self>, EngineFault> {
        if !queries.pack.has_trigger_rules() {
            return Ok(None);
        }
        let Some(context) = state.active_or_enclosing_flow(batch.game) else {
            return Ok(None);
        };
        let query = queries
            .for_flow(state, context.address())
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let Some(battlefield) = query.optional_location(ZoneKind::Battlefield, None) else {
            return Ok(None);
        };
        if !batch
            .transitions
            .iter()
            .any(|change| change.from.location == battlefield)
        {
            return Ok(None);
        }
        let departed = batch
            .transitions
            .iter()
            .map(|change| (change.old_object, change.last_known.id))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut rules = live(query)?;
        for rule in &mut rules {
            if let ObjectReference::Live(object) = rule.source
                && let Some(last_known) = departed.get(&object)
            {
                rule.source = ObjectReference::LastKnown(*last_known);
            }
        }
        Ok(Some(Self {
            address: query.address(),
            rules,
        }))
    }
}

/// The rules of the permanents on the battlefield.
fn live(query: RulesQuery<'_>) -> Result<Vec<ActiveRule>, EngineFault> {
    let mut rules = Vec::new();
    if !query.pack.has_trigger_rules() {
        return Ok(rules);
    }
    if !crate::state::verifying_memos() && query.has_static_free_battlefield() {
        return Ok(rules);
    }
    let Some(battlefield) = query.optional_location(ZoneKind::Battlefield, None) else {
        return Ok(rules);
    };
    for &object in query.battlefield_ability_sources(battlefield) {
        let Some(ObjectRole::Permanent(permanent)) = query.object(object).map(|value| &value.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        let mut counted = BTreeSet::new();
        for ability in current
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
            .filter(|ability| ability.trigger_rule.is_some())
        {
            if !counted.insert(ability.id)
                || !query.static_guard_holds(object, ability.programs.condition)?
            {
                continue;
            }
            rules.push(ActiveRule {
                source: ObjectReference::Live(object),
                controller: current.controller.ok_or(EngineFault::CreatureOwner)?,
                ability: ability.id,
                instances: query
                    .ability_instance_count(object, ability.id, &current.abilities)
                    .map_err(|_| EngineFault::Characteristics)?,
            });
        }
    }
    Ok(rules)
}

/// Apply the rules to the new triggers from `from`, which no object of a zone
/// change or an attack declaration caused.
pub(super) fn apply_uncaused(
    query: RulesQuery<'_>,
    triggers: &mut Vec<ObservedTrigger>,
    from: usize,
) -> Result<(), EngineFault> {
    apply_caused(query, triggers, from, &[])
}

/// Apply the rules to the new triggers from `from`, which `causes` made.
pub(super) fn apply_caused(
    query: RulesQuery<'_>,
    triggers: &mut Vec<ObservedTrigger>,
    from: usize,
    causes: &[Cause],
) -> Result<(), EngineFault> {
    if !query.pack.has_trigger_rules() || triggers.len() <= from {
        return Ok(());
    }
    Rules::current(query)?.apply(query, triggers, from, causes);
    Ok(())
}

impl Rules {
    pub(super) fn current(query: RulesQuery<'_>) -> Result<Self, EngineFault> {
        Ok(Self {
            current: live(query)?,
            before: None,
        })
    }

    /// The rules for the triggers of a zone change.
    pub(super) fn zone_change(
        query: RulesQuery<'_>,
        departing: Option<&Departing>,
    ) -> Result<Self, EngineFault> {
        Ok(Self {
            current: live(query)?,
            before: departing
                .filter(|departing| departing.address == query.address())
                .map(|departing| departing.rules.clone()),
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.current.is_empty() && self.before.as_ref().is_none_or(Vec::is_empty)
    }

    /// Give each trigger from `from` its number of instances.
    pub(super) fn apply(
        &self,
        query: RulesQuery<'_>,
        triggers: &mut Vec<ObservedTrigger>,
        from: usize,
        causes: &[Cause],
    ) {
        if self.is_empty() || triggers.len() <= from {
            return;
        }
        for trigger in triggers.split_off(from) {
            if trigger.address != query.address() {
                triggers.push(trigger);
                continue;
            }
            let count = self.instances(query, &trigger.source, &trigger.ability, causes);
            triggers.extend(std::iter::repeat_n(trigger, count));
        }
    }

    /// The pending triggers that one triggering of `ability` makes: none if a
    /// rule prohibits it, else one and one more for each time a rule adds.
    ///
    /// `causes` are the objects of the event for which the ability triggers.
    /// It does not trigger if a prohibition covers every one of them, and a
    /// rule adds a time if one of the others is the rule's cause.
    pub(super) fn instances(
        &self,
        query: RulesQuery<'_>,
        source: &ObjectReference,
        ability: &AbilityDefinition,
        causes: &[Cause],
    ) -> usize {
        // Leaving the battlefield looks back (rule 603.10a).
        let looks_back = ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.from_zone == Some(AbilityZone::Battlefield));
        let rules = self
            .before
            .as_ref()
            .filter(|_| looks_back)
            .unwrap_or(&self.current);
        let applicable = rules
            .iter()
            .filter_map(|rule| {
                let definition = query
                    .pack
                    .catalog()
                    .ability(rule.ability)?
                    .trigger_rule
                    .as_deref()?;
                covers(query, rule, definition, source, ability).then_some((rule, definition))
            })
            .collect::<Vec<_>>();
        if applicable.is_empty() {
            return 1;
        }
        let prohibits = |cause: Option<&Cause>| {
            applicable.iter().any(|(rule, definition)| {
                definition.effect == TriggerRuleEffect::DoesNotTrigger
                    && caused(query, rule, definition, cause)
            })
        };
        let allowed = causes
            .iter()
            .filter(|cause| !prohibits(Some(cause)))
            .collect::<Vec<_>>();
        let prohibited = if causes.is_empty() {
            prohibits(None)
        } else {
            allowed.is_empty()
        };
        if prohibited {
            return 0;
        }
        let additional = applicable
            .iter()
            .filter(|(rule, definition)| {
                definition.effect == TriggerRuleEffect::AdditionalTime
                    && if allowed.is_empty() {
                        caused(query, rule, definition, None)
                    } else {
                        allowed
                            .iter()
                            .any(|cause| caused(query, rule, definition, Some(cause)))
                    }
            })
            .map(|(rule, _)| rule.instances)
            .sum::<usize>();
        // The rule adds a time only to an ability that the object has, not to
        // a delayed or reflexive one (rule 603.2d), and no time beyond a use
        // limit that the observer spends. The queue counts the other limits.
        if additional == 0
            || super::trigger_once_each_turn::uses_limit(ability)
                && !ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.event.admits_limit_when_queued())
            || !has_ability(query, source, ability.id)
        {
            1
        } else {
            1 + additional
        }
    }
}

/// Whether the event is the one that the rule names.
fn caused(
    query: RulesQuery<'_>,
    rule: &ActiveRule,
    definition: &TriggerRuleDefinition,
    cause: Option<&Cause>,
) -> bool {
    let Some(named) = &definition.cause else {
        return true;
    };
    cause.is_some_and(|cause| {
        cause.is_named(named.event, rule.controller, |object| {
            named.object.as_ref().is_none_or(|filter| {
                object.is_some_and(|object| matches_filter(query, rule, filter, object))
            })
        })
    })
}

/// Whether the rule speaks of this ability: of every ability, or of an ability
/// that a described permanent has.
fn covers(
    query: RulesQuery<'_>,
    rule: &ActiveRule,
    definition: &TriggerRuleDefinition,
    source: &ObjectReference,
    ability: &AbilityDefinition,
) -> bool {
    if definition.own_rooms {
        return ability.trigger.as_ref().is_some_and(|trigger| {
            matches!(trigger.event, TriggerEventKind::DungeonRoomEntered(_))
        }) && matches!(source, ObjectReference::Live(dungeon)
            if query.owner(*dungeon) == Some(rule.controller));
    }
    let Some(filter) = &definition.abilities else {
        return true;
    };
    let permanent = match source {
        ObjectReference::Live(object) => query
            .object(*object)
            .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_))),
        ObjectReference::LastKnown(last_known) => query
            .last_known(*last_known)
            .is_some_and(|snapshot| matches!(snapshot.object.role, ObjectRole::Permanent(_))),
    };
    permanent
        && has_ability(query, source, ability.id)
        && matches_filter(query, rule, filter, source)
}

fn has_ability(query: RulesQuery<'_>, source: &ObjectReference, ability: AbilityDefId) -> bool {
    match source {
        ObjectReference::Live(object) => query
            .current_characteristics_shared(*object)
            .is_ok_and(|current| current.abilities.contains(&ability)),
        ObjectReference::LastKnown(last_known) => query
            .last_known(*last_known)
            .is_some_and(|snapshot| snapshot.characteristics.abilities.contains(&ability)),
    }
}

fn matches_filter(
    query: RulesQuery<'_>,
    rule: &ActiveRule,
    filter: &TriggerRuleFilter,
    object: &ObjectReference,
) -> bool {
    bound_predicate_holds(
        query,
        rule.controller,
        Some(&rule.source),
        object,
        (&filter.predicate, &filter.inputs),
        &super::text_words::ability_substitutions(query, &rule.source, rule.ability),
    )
}
