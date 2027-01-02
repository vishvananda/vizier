//! Triggers whose subject is each permanent that a filter describes. An event
//! collector names the permanents that it observed. This module tests each of
//! them once for each subscribed ability.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_content_magic::{
    AbilityDefinition, AttackGroupDefenders, TargetObjectDomain, TargetPredicate,
    TargetPredicateInput, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};
use vizier_rules::ObjectPredicate;

use super::created_watchers::CreatedWatcher;
use super::evaluator::RuntimeQueries as _;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use super::{EngineFault, MagicEngine};
use crate::state::{
    AttackerAssignment, BlockStatus, CombatState, DefenderRef, ObjectReference, ObjectRole,
    TextWordSubstitution, TypedValue, ZoneKind,
};

/// One ability of one source that observes described permanents.
pub(super) struct Watcher<'a> {
    query: RulesQuery<'a>,
    source: ObjectReference,
    controller: PlayerId,
    ability: &'a AbilityDefinition,
    predicate: &'a ObjectPredicate,
    inputs: &'a [TargetPredicateInput],
    substitutions: Vec<TextWordSubstitution>,
    /// The one permanent that the creation of a created ability recorded.
    recorded: Option<&'a ObjectReference>,
}

impl<'a> Watcher<'a> {
    /// `None` when the subject of the ability is a fixed role, such as its
    /// source.
    pub(super) fn of(
        query: RulesQuery<'a>,
        source: ObjectId,
        controller: PlayerId,
        ability: &'a AbilityDefinition,
    ) -> Option<Self> {
        let (predicate, inputs) = ability.trigger.as_ref()?.described_subject()?;
        Some(Self::bind(
            query,
            ObjectReference::Live(source),
            controller,
            ability,
            predicate,
            inputs,
        ))
    }

    /// `Some` when one trigger stands for every permanent of the event
    /// ("one or more", rule 603.2c).
    pub(super) fn of_group(
        query: RulesQuery<'a>,
        source: ObjectId,
        controller: PlayerId,
        ability: &'a AbilityDefinition,
    ) -> Option<Self> {
        let (predicate, inputs) = grouped_subject(ability)?;
        Some(Self::bind(
            query,
            ObjectReference::Live(source),
            controller,
            ability,
            predicate,
            inputs,
        ))
    }

    /// The described or grouped subject of a created ability, which has the
    /// source that its creation recorded (rule 603.7d).
    pub(super) fn of_created(query: RulesQuery<'a>, created: &CreatedWatcher<'a>) -> Option<Self> {
        let (predicate, inputs) = created
            .ability
            .trigger
            .as_ref()?
            .described_subject()
            .or_else(|| grouped_subject(created.ability))?;
        let recorded = match created.state.captured.first() {
            Some(TypedValue::Object(object)) => Some(object),
            _ => None,
        };
        Some(Self {
            recorded,
            ..Self::bind(
                query,
                created.source.clone(),
                created.controller,
                created.ability,
                predicate,
                inputs,
            )
        })
    }

    /// Whether one trigger stands for every described permanent of an event.
    fn grouped(&self) -> bool {
        grouped_subject(self.ability).is_some()
    }

    fn bind(
        query: RulesQuery<'a>,
        source: ObjectReference,
        controller: PlayerId,
        ability: &'a AbilityDefinition,
        predicate: &'a ObjectPredicate,
        inputs: &'a [TargetPredicateInput],
    ) -> Self {
        let substitutions = super::text_words::ability_substitutions(query, &source, ability.id);
        Self {
            query,
            source,
            controller,
            ability,
            predicate,
            inputs,
            substitutions,
            recorded: None,
        }
    }

    /// Test the settled characteristics and control of the permanent
    /// (rule 603.10).
    pub(super) fn describes(&self, object: ObjectId) -> bool {
        // A new object is not the recorded one (rule 400.7).
        if self
            .recorded
            .is_some_and(|recorded| *recorded != ObjectReference::Live(object))
        {
            return false;
        }
        super::query::bound_predicate_holds(
            self.query,
            self.controller,
            Some(&self.source),
            &ObjectReference::Live(object),
            (self.predicate, self.inputs),
            &self.substitutions,
        )
    }

    /// The members that a trigger keeps: every one, or none.
    fn members(&self, objects: &[ObjectId]) -> Result<Vec<TypedValue>, EngineFault> {
        if !super::event_members::keeps(self.ability) {
            return Ok(Vec::new());
        }
        super::event_members::capture(objects.iter().copied().map(ObjectReference::Live))
    }

    /// One trigger when the filter describes at least one observed
    /// permanent. The work is linear in the permanents.
    fn observe_group(
        &self,
        objects: &[ObjectId],
        caused_by: EventSeq,
        output: &mut Vec<ObservedTrigger>,
    ) -> Result<(), EngineFault> {
        let described = objects
            .iter()
            .copied()
            .filter(|object| self.describes(*object))
            .collect::<Vec<_>>();
        if !described.is_empty() {
            output.push(ObservedTrigger {
                address: self.query.address(),
                ability: self.ability.clone(),
                source: self.source.clone(),
                controller: self.controller,
                caused_by,
                captured: self.members(&described)?,
            });
        }
        Ok(())
    }

    /// The source, or with `host` the permanent that it is attached to.
    fn named_attacker(&self, host: bool) -> Option<ObjectId> {
        let ObjectReference::Live(source) = &self.source else {
            return None;
        };
        if host {
            self.query.attached_object(*source)
        } else {
            Some(*source)
        }
    }

    /// One trigger for a declaration of attackers with enough described
    /// creatures, the source among them when the trigger asks for it (rules
    /// 508.1m and 603.2c). The characteristics are those after the
    /// declaration. The work is linear in the attackers.
    pub(super) fn observe_declaration(
        &self,
        attackers: &[ObjectId],
        caused_by: EventSeq,
        output: &mut Vec<ObservedTrigger>,
    ) -> Result<(), EngineFault> {
        let condition = self
            .ability
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.observation_condition.as_ref());
        // The creature that has to attack beside the described ones.
        let mut beside = None;
        let (minimum, with_source) = if let Some(TriggerObservationCondition::DeclaredAttackers {
            minimum,
            with_source,
        }) = condition
        {
            (usize::from(*minimum), *with_source)
        } else if let Some(TriggerObservationCondition::DeclaredAttackersBeside { others, host }) =
            condition
        {
            let Some(named) = self
                .named_attacker(*host)
                .filter(|named| attackers.contains(named))
            else {
                return Ok(());
            };
            beside = Some(named);
            (usize::from(*others), false)
        } else {
            (1, false)
        };
        let described = attackers
            .iter()
            .copied()
            .filter(|attacker| Some(*attacker) != beside && self.describes(*attacker))
            .collect::<Vec<_>>();
        let source_described = matches!(
            &self.source,
            ObjectReference::Live(source) if described.contains(source)
        );
        if described.len() >= minimum && (!with_source || source_described) {
            // Admission allows the members or the attacking player, who
            // controls every declared attacker (rule 508.1).
            let captured = if self
                .ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.captures == [TriggerCapture::AttackingPlayer])
            {
                let player = attackers
                    .first()
                    .and_then(|attacker| self.query.controller(*attacker))
                    .ok_or(EngineFault::TriggerPlayer)?;
                vec![TypedValue::Player(player)]
            } else {
                self.members(&described)?
            };
            output.push(ObservedTrigger {
                address: self.query.address(),
                ability: self.ability.clone(),
                source: self.source.clone(),
                controller: self.controller,
                caused_by,
                captured,
            });
        }
        Ok(())
    }

    /// One trigger for each attacked player or planeswalker of one
    /// declaration that enough described creatures attack (rules 508.1m and
    /// 603.2c). False for an ability that does not group this way. The work
    /// is linear in the attackers, with one ordered lookup for each.
    pub(super) fn observe_attack_groups(
        &self,
        (attackers, default_defender, assignments): (&[ObjectId], PlayerId, &[AttackerAssignment]),
        caused_by: EventSeq,
        output: &mut Vec<ObservedTrigger>,
    ) -> Result<bool, EngineFault> {
        let Some(trigger) = self.ability.trigger.as_ref() else {
            return Ok(false);
        };
        let Some(TriggerObservationCondition::AttackGroup {
            minimum,
            planeswalkers,
            defenders,
        }) = trigger.observation_condition
        else {
            return Ok(false);
        };
        let keeps = super::event_members::keeps(self.ability);
        let declared = assignments
            .iter()
            .map(|assignment| (assignment.attacker, assignment))
            .collect::<BTreeMap<_, _>>();
        // Groups keep the order of the first creature that attacks each one.
        let mut groups: Vec<(DefenderRef, PlayerId, Vec<ObjectId>)> = Vec::new();
        for attacker in attackers {
            let (defender, player) = declared.get(attacker).map_or_else(
                || (DefenderRef::Player(default_defender), default_defender),
                |assignment| {
                    (
                        // A creature can attack another player than the one
                        // of its declaration (rule 506.4c).
                        assignment
                            .current_defender
                            .as_ref()
                            .unwrap_or(&assignment.declared_defender)
                            .clone(),
                        assignment.defending_player,
                    )
                },
            );
            let watched = match &defender {
                DefenderRef::Player(_) => !matches!(
                    defenders,
                    AttackGroupDefenders::ControllersPlaneswalkers
                        | AttackGroupDefenders::ControllersPlaneswalkersTogether
                ),
                DefenderRef::Planeswalker(_) => planeswalkers,
                DefenderRef::Battle(_) => false,
            } && match defenders {
                AttackGroupDefenders::Each => true,
                AttackGroupDefenders::PlayersWithLessLife => self
                    .query
                    .controller(*attacker)
                    .and_then(|attacking| self.query.player_life_total(attacking))
                    .zip(self.query.player_life_total(player))
                    .is_some_and(|(attacking, attacked)| attacked < attacking),
                AttackGroupDefenders::Opponents | AttackGroupDefenders::OpponentsTogether => {
                    self.query.players_are_opponents(self.controller, player)
                }
                // The defending player of an attacked planeswalker is its
                // controller (rule 508.5).
                AttackGroupDefenders::Controller
                | AttackGroupDefenders::ControllerTogether
                | AttackGroupDefenders::ControllersPlaneswalkers
                | AttackGroupDefenders::ControllersPlaneswalkersTogether => {
                    self.controller == player
                }
                AttackGroupDefenders::Enchanted => matches!(&self.source,
                    ObjectReference::Live(aura)
                        if self.query.attached_player(*aura) == Some(player)),
                AttackGroupDefenders::Initiative => {
                    crate::state::initiative::holder_in_game(self.query.active_game())
                        .is_ok_and(|holder| holder == Some(player))
                }
            };
            if !watched || !self.describes(*attacker) {
                continue;
            }
            // A group of every such defender together is one group (rule
            // 603.2c).
            let together = matches!(
                defenders,
                AttackGroupDefenders::OpponentsTogether
                    | AttackGroupDefenders::ControllersPlaneswalkersTogether
                    | AttackGroupDefenders::ControllerTogether
            );
            match groups
                .iter_mut()
                .find(|group| together || group.0 == defender)
            {
                Some(group) => group.2.push(*attacker),
                None => groups.push((defender, player, vec![*attacker])),
            }
        }
        for (_, player, members) in groups
            .into_iter()
            .filter(|group| group.2.len() >= usize::from(minimum))
        {
            // Admission allows no capture, the members, or the one player
            // that the group names.
            let captured = if keeps {
                self.members(&members)?
            } else if trigger.captures.is_empty() {
                Vec::new()
            } else if trigger.captures == [TriggerCapture::DefendingPlayer] {
                vec![TypedValue::Player(player)]
            } else {
                let Some(attacking) = attackers
                    .first()
                    .and_then(|attacker| self.query.controller(*attacker))
                else {
                    continue;
                };
                vec![TypedValue::Player(attacking)]
            };
            output.push(ObservedTrigger {
                address: self.query.address(),
                ability: self.ability.clone(),
                source: self.source.clone(),
                controller: self.controller,
                caused_by,
                captured,
            });
        }
        Ok(true)
    }

    /// One trigger for each observed permanent that the filter describes.
    /// The trigger keeps that permanent for "it".
    pub(super) fn observe(
        &self,
        objects: &[ObjectId],
        caused_by: EventSeq,
        output: &mut Vec<ObservedTrigger>,
    ) {
        for object in objects.iter().filter(|object| self.describes(**object)) {
            output.push(ObservedTrigger {
                address: self.query.address(),
                ability: self.ability.clone(),
                source: self.source.clone(),
                controller: self.controller,
                caused_by,
                captured: vec![TypedValue::Object(ObjectReference::Live(*object))],
            });
        }
    }
}

/// The attackers that one declaration of blockers leaves unblocked (rule
/// 509.3g), for the permanents that describe the attackers they watch. The
/// attacker itself and the objects attached to it have their own observers.
/// The work is linear in the permanents, and for each watcher in the
/// unblocked attackers.
pub(super) fn observe_unblocked(
    engine: &MagicEngine,
    combat: &CombatState,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let unblocked = combat
        .attackers
        .iter()
        .filter(|attacker| attacker.block_status == BlockStatus::Unblocked)
        .collect::<Vec<_>>();
    let Some(first) = unblocked.first() else {
        return Ok(());
    };
    let attackers = unblocked
        .iter()
        .map(|attacker| attacker.attacker)
        .collect::<Vec<_>>();
    let declaration = (
        attackers.as_slice(),
        first.defending_player,
        combat.attackers.as_slice(),
    );
    let query = engine.rules_query();
    let face_up = super::triggers::step_sources::face_up_cards(query);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    for source in query
        .battlefield_ability_sources(battlefield)
        .iter()
        .copied()
        .chain(face_up)
    {
        let phased = query.object(source).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
        });
        let Some(controller) = engine.controller(source).filter(|_| !phased) else {
            continue;
        };
        for ability in super::combat_partition_unblocked_triggers::definitions(engine, source)? {
            if let Some(group) = Watcher::of_group(query, source, controller, ability) {
                group.observe_attack_groups(declaration, caused_by, output)?;
            } else {
                let each = Watcher::of(query, source, controller, ability);
                observe_attack(each, declaration, caused_by, output);
            }
        }
    }
    Ok(())
}

/// The filter of a trigger that observes one or more described permanents.
fn grouped_subject(
    ability: &AbilityDefinition,
) -> Option<(&ObjectPredicate, &[TargetPredicateInput])> {
    let trigger = ability.trigger.as_ref()?;
    if trigger.subject != TriggerSubject::SimultaneousMatching {
        return None;
    }
    let Some(TargetPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate,
        inputs,
    }) = &trigger.object_filter
    else {
        return None;
    };
    Some((predicate, inputs.as_slice()))
}

/// The created abilities that observe one declaration of attackers (rules
/// 508.1m and 603.7). The work is linear in the effects, and for each watcher
/// in the attackers.
pub(super) fn observe_created_attack(
    query: RulesQuery<'_>,
    (attackers, default_defender, assignments): (&[ObjectId], PlayerId, &[AttackerAssignment]),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for created in super::created_watchers::watching(query, TriggerEventKind::AttackersDeclared)? {
        let first = output.len();
        let watcher = Watcher::of_created(query, &created);
        if watcher.as_ref().is_some_and(Watcher::grouped) {
            if let Some(group) = watcher
                && !group.observe_attack_groups(
                    (attackers, default_defender, assignments),
                    caused_by,
                    output,
                )?
            {
                group.observe_declaration(attackers, caused_by, output)?;
            }
        } else if !observe_attack(
            watcher,
            (attackers, default_defender, assignments),
            caused_by,
            output,
        ) {
            observe_created_declaration(
                query,
                &created,
                (attackers, default_defender, assignments),
                caused_by,
                output,
            )?;
        }
        super::created_watchers::give_kept(&created.state.captured, &mut output[first..]);
    }
    Ok(())
}

/// A created ability that observes a whole declaration ("whenever you
/// attack") or each attacker of its controller's side ("attacks you or a
/// planeswalker you control").
fn observe_created_declaration(
    query: RulesQuery<'_>,
    created: &super::created_watchers::CreatedWatcher<'_>,
    declaration: (&[ObjectId], PlayerId, &[AttackerAssignment]),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let trigger = created
        .ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if trigger.observation_condition.is_some() || trigger.object_filter.is_some() {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    if trigger.subject == TriggerSubject::AttackerAgainstController
        && trigger.controller_scope == TriggerControllerScope::Any
    {
        output.extend(super::combat_partition::attacked_controller::observe(
            query.address(),
            created.ability,
            created.source,
            created.controller,
            caused_by,
            declaration,
        )?);
        return Ok(());
    }
    let attackers = declaration.0;
    let attacked = match (trigger.subject, trigger.controller_scope) {
        (TriggerSubject::Any, TriggerControllerScope::Any) => !attackers.is_empty(),
        (TriggerSubject::Any, TriggerControllerScope::SourceController) => attackers
            .iter()
            .any(|attacker| query.controller(*attacker) == Some(created.controller)),
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    if !trigger.captures.is_empty() {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    if attacked {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: created.ability.clone(),
            source: created.source.clone(),
            controller: created.controller,
            caused_by,
            captured: Vec::new(),
        });
    }
    Ok(())
}

/// Observe a declaration of attackers (rule 508.1m). Returns false for an
/// ability with a fixed subject, which the caller observes.
pub(super) fn observe_attack(
    watcher: Option<Watcher<'_>>,
    (attackers, default_defender, assignments): (&[ObjectId], PlayerId, &[AttackerAssignment]),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> bool {
    let Some(watcher) = watcher else {
        return false;
    };
    let alone = watcher
        .ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.subject == TriggerSubject::LoneAttacker);
    // A creature attacks alone when it is the only declared attacker,
    // whoever controls the ability (rule 506.5).
    if !alone || attackers.len() == 1 {
        let from = output.len();
        watcher.observe(attackers, caused_by, output);
        keep_defenders(
            &watcher,
            (default_defender, assignments),
            &mut output[from..],
        );
    }
    true
}

/// Add the defending player of each observed attacker, for a trigger that
/// keeps it (rule 508.5). One pass over the assignments and the triggers.
fn keep_defenders(
    watcher: &Watcher<'_>,
    (default_defender, assignments): (PlayerId, &[AttackerAssignment]),
    observed: &mut [ObservedTrigger],
) {
    let keeps = watcher
        .ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.captures == [TriggerCapture::DefendingPlayer]);
    if !keeps || observed.is_empty() {
        return;
    }
    let defenders = assignments
        .iter()
        .map(|assignment| (assignment.attacker, assignment.defending_player))
        .collect::<BTreeMap<_, _>>();
    for trigger in observed {
        let attacker = trigger.captured.iter().find_map(|value| {
            if let TypedValue::Object(ObjectReference::Live(attacker)) = value {
                Some(*attacker)
            } else {
                None
            }
        });
        let defender = attacker
            .and_then(|attacker| defenders.get(&attacker).copied())
            .unwrap_or(default_defender);
        trigger.captured.push(TypedValue::Player(defender));
    }
}

/// Observe one block declaration, or one effect that changes blocks (rules
/// 509.3a and 509.3c). `blockers` are the creatures that started to block.
/// `combat` names the attackers that became blocked by this event. One scan
/// of the battlefield serves the two events.
pub(super) fn observe_blocks(
    engine: &MagicEngine,
    combat: &CombatState,
    blockers: &[ObjectId],
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let blocked = combat
        .attackers
        .iter()
        .filter(|attack| attack.block_status == BlockStatus::BecameBlocked { event: caused_by })
        .map(|attack| attack.attacker)
        .collect::<Vec<_>>();
    if blockers.is_empty() && blocked.is_empty() {
        return Ok(());
    }
    let events = [
        (TriggerEventKind::BecomesBlocking, blockers),
        (TriggerEventKind::BecomesBlocked, blocked.as_slice()),
    ];
    let query = engine.rules_query();
    let battlefield = engine.location(ZoneKind::Battlefield, None);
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
        for (event, objects) in events {
            if objects.is_empty() {
                continue;
            }
            let abilities =
                super::combat_trigger_definitions::definitions_with_query(query, *source, event)?;
            if abilities.is_empty() {
                continue;
            }
            let controller = query
                .current_characteristics_shared(*source)
                .map_err(|_| EngineFault::Characteristics)?
                .controller
                .ok_or(EngineFault::TriggerPlayer)?;
            for ability in abilities {
                if let Some(watcher) = Watcher::of(query, *source, controller, ability) {
                    watcher.observe(objects, caused_by, output);
                } else if let Some(watcher) = Watcher::of_group(query, *source, controller, ability)
                {
                    watcher.observe_group(objects, caused_by, output)?;
                }
            }
        }
    }
    for (event, objects) in events {
        if objects.is_empty() {
            continue;
        }
        for created in super::created_watchers::watching(query, event)? {
            let first = output.len();
            let watcher = Watcher::of_created(query, &created)
                .ok_or(EngineFault::TriggerConditionProgramUnhandled)?;
            if watcher.grouped() {
                watcher.observe_group(objects, caused_by, output)?;
            } else {
                watcher.observe(objects, caused_by, output);
            }
            super::created_watchers::give_kept(&created.state.captured, &mut output[first..]);
        }
    }
    Ok(())
}
