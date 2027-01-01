//! Permitted historical inputs to ordinary triggered programs. This component
//! does not import linked effects, reflexive histories or a complete root.
#![forbid(clippy::wildcard_enum_match_arm)]
#[path = "semantic_public_face_down_trigger.rs"]
mod face_down_source;
#[path = "semantic_trigger_groups.rs"]
mod groups;
#[path = "semantic_unused_trigger_capture.rs"]
mod unused;

use super::{SemanticObjectReference, SimulationError};
use crate::state::{
    AbilityInstanceId, GameInt, LockedCost, ObjectReference, PaymentRecord, PendingTrigger,
    RuleTag, StackAbilityKind, StackAbilityState, StackChoices, TriggerId, TriggerPlacement,
    TypedValue,
};
use crate::{MagicEngine, ViewerProjection};
use vizier_content_magic::AbilityDefId;
use vizier_core::{EventSeq, Hash256, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticTriggerCapture {
    Object(SemanticObjectReference),
    /// The pinned source-only program cannot observe this native object slot.
    /// Independent roots supply an irrelevant local source witness, not history.
    UnusedObject,
    Player(PlayerId),
    Integer(GameInt),
    /// A native producer's typed public continuation marker, never an ordinal.
    Rule(RuleTag),
    /// A pinned public basic-land-type decision retained by a delayed producer.
    BasicLandType(vizier_content_magic::BasicLandType),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticTriggeredAnnouncement {
    pub is_copy: bool,
    pub cardpack_hash: Hash256,
    pub definition: AbilityDefId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub captures: Vec<SemanticTriggerCapture>,
    /// The color words the ability stored as it was put on the stack, which
    /// a queued trigger does not have yet.
    pub color_words: Vec<crate::state::Color>,
}

/// Explicitly local bindings owned by the independent construction caller.
pub struct LocalTriggeredAnnouncement {
    pub source: ObjectReference,
    pub choices: StackChoices,
    pub cost: Option<LockedCost>,
    pub payment: PaymentRecord,
    pub instance: AbilityInstanceId,
    pub trigger: TriggerId,
    pub created_by: EventSeq,
    /// A queued or stacked trigger may still wait for its mode choice.
    pub allow_unselected_modes: bool,
}

/// Proposed local queue bindings. The reducer, not this value, allocates the ID.
pub struct LocalPendingTrigger {
    pub source: ObjectReference,
    pub trigger: TriggerId,
    pub caused_by: EventSeq,
    pub placement: TriggerPlacement,
}

pub(super) fn export(
    engine: &MagicEngine,
    viewer: PlayerId,
    ability: &StackAbilityState,
    map: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticTriggeredAnnouncement, SimulationError> {
    match ability.kind {
        StackAbilityKind::Triggered { .. } => {}
        StackAbilityKind::Activated | StackAbilityKind::ReflexiveTriggered { .. } => {
            return Err(SimulationError::IncompleteKnowledge);
        }
    }
    // A modal trigger is on the stack before its mode is chosen, and several
    // can wait there together (rules 603.3b, 603.3c). Choices that are still
    // empty are a fact of the position, whichever of them is asked first.
    export_checked(engine, viewer, ability, true, map)
}

/// A queued trigger has no announcement selections yet. Its source must be
/// visible to this recipient before its definition or captures can travel.
pub(super) fn export_pending(
    engine: &MagicEngine,
    viewer: PlayerId,
    trigger: &PendingTrigger,
    map: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticTriggeredAnnouncement, SimulationError> {
    let (definition, source, program) = match &trigger.origin {
        crate::state::PendingTriggerOrigin::Card {
            ability,
            source,
            program,
        } => (ability, source, program),
        crate::state::PendingTriggerOrigin::Inherent(_) => {
            return Err(SimulationError::InvalidObservation);
        }
    };
    let ability = StackAbilityState {
        is_copy: false,
        instance: AbilityInstanceId(0),
        owner: trigger.controller,
        controller: trigger.controller,
        kind: StackAbilityKind::Triggered {
            trigger: trigger.id,
        },
        definition: *definition,
        source: source.clone(),
        captured: trigger.captured.clone(),
        program: *program,
        choices: StackChoices::default(),
        activation_cost: None,
        source_tap_epoch: None,
        source_control_epoch: None,
        payment: PaymentRecord {
            payments: Vec::new(),
        },
        created_by: trigger.caused_by,
    };
    export_checked(engine, viewer, &ability, true, map)
}

fn export_checked(
    engine: &MagicEngine,
    viewer: PlayerId,
    ability: &StackAbilityState,
    allow_unselected_modes: bool,
    mut map: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticTriggeredAnnouncement, SimulationError> {
    check(
        engine,
        ability,
        ability.controller == viewer
            || library_order_visible(engine, ability, viewer)
            || super::semantic_announcement_visibility::public_trigger_selection(engine, ability),
        allow_unselected_modes,
    )?;
    let mut source = ability.source.clone();
    resume(engine, &mut source)?;
    if engine
        .stack_ability_source(viewer, &source, &mut ViewerProjection::new(viewer, 1))
        .is_none()
        && engine.public_emblem_source(viewer, &source).is_none()
        && !face_down_source::public_source(engine, viewer, ability)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let catalog = engine.pack.catalog();
    let (captured, words) = crate::game::activation_announcement::split_color_words(
        catalog,
        catalog
            .ability(ability.definition)
            .ok_or(SimulationError::IncompleteKnowledge)?,
        &ability.captured,
    );
    let values = captured
        .iter()
        .map(|value| match value {
            TypedValue::Object(reference) => {
                if captured.len() == 1 && unused::permitted(engine, ability.definition) {
                    // Validate the native reference without disclosing its identity.
                    let mut checked = reference.clone();
                    resume(engine, &mut checked)?;
                    Ok(SemanticTriggerCapture::UnusedObject)
                } else {
                    map(reference).map(SemanticTriggerCapture::Object)
                }
            }
            TypedValue::Player(player) if engine.rules_query().player(*player).is_some() => {
                Ok(SemanticTriggerCapture::Player(*player))
            }
            TypedValue::Integer(value) => Ok(SemanticTriggerCapture::Integer(*value)),
            TypedValue::Rule(rule) => Ok(SemanticTriggerCapture::Rule(*rule)),
            TypedValue::BasicLandType(value) => Ok(SemanticTriggerCapture::BasicLandType(*value)),
            TypedValue::Player(_)
            | TypedValue::Bool(_)
            | TypedValue::Component(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::CardName(_)
            | TypedValue::Color(_)
            | TypedValue::KeywordAbility(_) => Err(SimulationError::IncompleteKnowledge),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SemanticTriggeredAnnouncement {
        is_copy: ability.is_copy,
        cardpack_hash: engine.pack.canonical_hash(),
        definition: ability.definition,
        owner: ability.owner,
        controller: ability.controller,
        captures: values,
        color_words: words
            .iter()
            .filter_map(super::semantic_activation::color_word)
            .collect(),
    })
}

fn library_order_visible(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    viewer: PlayerId,
) -> bool {
    engine.decision_authority(ability.controller) == Some(viewer)
        && engine
            .active_flow()
            .stack
            .live_resolving()
            .is_some_and(|object| {
                engine
                    .stack_ability(object)
                    .is_some_and(|source| source.instance == ability.instance)
                    && crate::game::resolution_object_set_choice::pending_library_order(
                        engine, object,
                    )
            })
}

impl SemanticTriggeredAnnouncement {
    // Only the pinned registered-turn payload's second capture is a clock
    // identity; other trigger Integer captures remain ordinary scalar values.
    pub(super) fn export_registered_timestamp(
        &mut self,
        engine: &MagicEngine,
        history: &mut super::semantic_history::History,
    ) -> Result<(), SimulationError> {
        if !crate::game::schedule::registered_turn::is_ability(
            engine.pack.catalog(),
            self.definition,
        ) {
            return Ok(());
        }
        let start = self.registered_timestamp()?;
        let semantic = history.timestamp(crate::state::Timestamp(start))?;
        self.set_registered_timestamp(semantic.0)
    }

    pub(super) fn rebind_registered_timestamp<'a>(
        &'a self,
        engine: &MagicEngine,
        binder: &mut impl super::SemanticEffectBinder,
    ) -> Result<std::borrow::Cow<'a, Self>, SimulationError> {
        use std::borrow::Cow;
        if !crate::game::schedule::registered_turn::is_ability(
            engine.pack.catalog(),
            self.definition,
        ) {
            return Ok(Cow::Borrowed(self));
        }
        let start = binder.timestamp(super::semantic_history::SemanticTimestamp(
            self.registered_timestamp()?,
        ))?;
        let mut local = self.clone();
        local.set_registered_timestamp(start.0)?;
        Ok(Cow::Owned(local))
    }

    fn registered_timestamp(&self) -> Result<u64, SimulationError> {
        let Some(SemanticTriggerCapture::Integer(value)) = self.captures.get(1) else {
            return Err(SimulationError::InvalidObservation);
        };
        u64::try_from(value.get()).map_err(|_| SimulationError::InvalidObservation)
    }

    fn set_registered_timestamp(&mut self, start: u64) -> Result<(), SimulationError> {
        let start = i64::try_from(start).map_err(|_| SimulationError::WorkBudget)?;
        self.captures[1] = SemanticTriggerCapture::Integer(start.into());
        Ok(())
    }

    /// Rebind permitted facts and derive the program from pinned content. The
    /// caller owns local occurrence/time placement and full state validation.
    /// No triggering event, payment or current-state matching is replayed.
    ///
    /// # Errors
    /// Rejects wrong content, unsupported captures, invalid choices and bindings.
    pub fn reconstruct(
        &self,
        engine: &MagicEngine,
        local: LocalTriggeredAnnouncement,
        map: impl FnMut(&SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
    ) -> Result<StackAbilityState, SimulationError> {
        if (self.is_copy && local.trigger != engine.state.next_trigger)
            || (!self.is_copy && local.trigger.0 >= engine.state.next_trigger.0)
        {
            return Err(SimulationError::InvalidObservation);
        }
        self.build(engine, local, map)
    }

    /// The announcement of this trigger before it was put on the stack. It
    /// takes its color words there (rule 603.3a), so a queued trigger has none.
    pub(super) fn before_placement(&self) -> Self {
        Self {
            color_words: Vec::new(),
            ..self.clone()
        }
    }

    /// Rebuild a pending occurrence for atomic initialization. Proposed IDs may
    /// form a contiguous batch starting at the local next-trigger cursor; staging
    /// `PendingTriggersChanged` performs the actual allocation and validation.
    /// This must not replace a stacked announcement with already-chosen targets.
    ///
    /// # Errors
    /// Rejects retired IDs, incompatible ownership, invalid facts and bindings.
    pub fn reconstruct_pending(
        &self,
        engine: &MagicEngine,
        local: LocalPendingTrigger,
        map: impl FnMut(&SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
    ) -> Result<PendingTrigger, SimulationError> {
        if self.is_copy
            || !self.color_words.is_empty()
            || local.trigger.0 < engine.state.next_trigger.0
            || self.owner != self.controller
        {
            return Err(SimulationError::InvalidObservation);
        }
        let occurrence = self.build(
            engine,
            LocalTriggeredAnnouncement {
                source: local.source,
                choices: StackChoices::default(),
                cost: None,
                payment: PaymentRecord {
                    payments: Vec::new(),
                },
                // This transient validation payload is never installed as an object.
                // Ordinary trigger placement allocates the actual ability instance.
                instance: AbilityInstanceId(0),
                trigger: local.trigger,
                created_by: local.caused_by,
                allow_unselected_modes: true,
            },
            map,
        )?;
        Ok(PendingTrigger {
            origin: crate::state::PendingTriggerOrigin::Card {
                ability: occurrence.definition,
                program: occurrence.program,
                source: occurrence.source,
            },
            id: local.trigger,

            placement: local.placement,

            controller: occurrence.controller,
            caused_by: occurrence.created_by,
            captured: occurrence.captured,
        })
    }

    fn build(
        &self,
        engine: &MagicEngine,
        mut local: LocalTriggeredAnnouncement,
        mut map: impl FnMut(&SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
    ) -> Result<StackAbilityState, SimulationError> {
        groups::recipient(
            engine.pack.catalog(),
            self.definition,
            &self.captures,
            &self.color_words,
        )?;
        if self.cardpack_hash != engine.pack.canonical_hash()
            || engine.rules_query().player(self.owner).is_none()
            || engine.rules_query().player(self.controller).is_none()
            || local.created_by > engine.state.next_event
            || local.trigger.0 == 0
        {
            return Err(SimulationError::InvalidObservation);
        }
        let definition = engine
            .pack
            .catalog()
            .ability(self.definition)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        resume(engine, &mut local.source)?;
        if !self.color_words.is_empty()
            && !crate::game::activation_announcement::color_words(engine.pack.catalog(), definition)
                .is_some_and(|printed| {
                    crate::game::activation_announcement::valid_color_words(
                        &self.color_words,
                        printed,
                    )
                })
        {
            return Err(SimulationError::InvalidObservation);
        }
        let mut captured = self
            .captures
            .iter()
            .enumerate()
            .map(|(index, value)| match value {
                SemanticTriggerCapture::Object(reference) => {
                    let mut reference = map(reference)?;
                    resume(engine, &mut reference)?;
                    Ok(TypedValue::Object(reference))
                }
                SemanticTriggerCapture::UnusedObject => {
                    unused::validate(engine, self.definition, index, self.captures.len())?;
                    Ok(TypedValue::Object(local.source.clone()))
                }
                SemanticTriggerCapture::Player(player)
                    if engine.rules_query().player(*player).is_some() =>
                {
                    Ok(TypedValue::Player(*player))
                }
                SemanticTriggerCapture::Integer(value) => Ok(TypedValue::Integer(*value)),
                SemanticTriggerCapture::Rule(rule) => Ok(TypedValue::Rule(*rule)),
                SemanticTriggerCapture::BasicLandType(value) => {
                    Ok(TypedValue::BasicLandType(*value))
                }
                SemanticTriggerCapture::Player(_) => Err(SimulationError::InvalidObservation),
            })
            .collect::<Result<Vec<_>, _>>()?;
        captured.extend(self.color_words.iter().copied().map(TypedValue::Color));
        let ability = StackAbilityState {
            is_copy: self.is_copy,
            instance: local.instance,
            owner: self.owner,
            controller: self.controller,
            kind: StackAbilityKind::Triggered {
                trigger: local.trigger,
            },
            definition: self.definition,
            source: local.source,
            captured,
            program: stacked_program(definition),
            choices: local.choices,
            activation_cost: local.cost,
            source_tap_epoch: None,
            source_control_epoch: None,
            payment: local.payment,
            created_by: local.created_by,
        };
        // Rebuilding accepts what the export was permitted to hand over.
        check(engine, &ability, true, local.allow_unselected_modes)?;
        Ok(ability)
    }
}

/// The program that a triggered stack entry of the ability runs. The event
/// body of an ability that does not trigger is its own entry, also when the
/// ability has a resolution program: a spell that created the replacement.
fn stacked_program(
    definition: &vizier_content_magic::AbilityDefinition,
) -> vizier_content_magic::ProgramId {
    let body = definition
        .programs
        .event_body
        .filter(|_| definition.kind != vizier_content_magic::AbilityKind::Triggered);
    body.unwrap_or_else(|| super::super::triggers::resolution_program(definition))
}

/// A spell observer that retains both the actor and the spell must name
/// one announcement. The Aura's host and the contents of a graveyard may
/// already have changed. Neither is a witness for the actor at this point.
fn check_spell_actor(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &vizier_content_magic::AbilityDefinition,
    captured: &[TypedValue],
) -> Result<(), SimulationError> {
    use crate::state::{CastMethod, ObjectRole};
    use vizier_content_magic::{
        TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    };

    let Some(trigger) = &definition.trigger else {
        return Ok(());
    };
    let observes_spell = trigger.observes(TriggerEventKind::SpellCast)
        || trigger.observes(TriggerEventKind::SpellCopied);
    let compares_names = trigger.observation_condition
        == Some(TriggerObservationCondition::SpellNameInCasterGraveyard);
    if !observes_spell
        || (!compares_names
            && trigger.controller_scope != TriggerControllerScope::AttachedController)
        || !super::super::trigger_event_values::requests_event_player(
            engine.pack.catalog(),
            definition,
            trigger.event,
        )
    {
        return Ok(());
    }
    let [TypedValue::Player(actor), TypedValue::Object(reference)] = captured else {
        return Err(SimulationError::InvalidObservation);
    };
    let query = engine.rules_query();
    let reference = query
        .as_it_last_was(reference)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let object = query
        .reference_object(&reference)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return Err(SimulationError::InvalidObservation),
    };
    let event = match spell.cast_via {
        CastMethod::Copy => TriggerEventKind::SpellCopied,
        CastMethod::Normal | CastMethod::Alternative(_) => TriggerEventKind::SpellCast,
    };
    let in_scope = match trigger.controller_scope {
        TriggerControllerScope::OpponentOfSourceController => {
            query.players_are_opponents(ability.owner, *actor)
        }
        TriggerControllerScope::SourceController => ability.owner == *actor,
        TriggerControllerScope::Any
        | TriggerControllerScope::AttachedController
        | TriggerControllerScope::ChosenPlayer => true,
    };
    if spell.controller != *actor || !trigger.observes(event) || (!ability.is_copy && !in_scope) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

fn check(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    announced: bool,
    allow_unselected_modes: bool,
) -> Result<(), SimulationError> {
    groups::native(engine.pack.catalog(), ability.definition, &ability.captured)?;
    if engine.rules_query().player(ability.owner).is_none()
        || engine.rules_query().player(ability.controller).is_none()
    {
        return Err(SimulationError::InvalidObservation);
    }
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let (captured, _) = crate::game::activation_announcement::split_color_words(
        engine.pack.catalog(),
        definition,
        &ability.captured,
    );
    // This trigger is created only on the beneficiary's turn. A trigger
    // on the stack cannot cross the turn boundary (rules 500.2 and 514).
    if crate::game::play_grant_use::static_source(engine.pack.catalog(), definition).is_some()
        && !matches!(captured, [TypedValue::Player(player)] if engine.active_player() == Some(*player))
    {
        return Err(SimulationError::InvalidObservation);
    }
    if !super::super::commander_modes::valid_paid_modes(
        definition.mode_choice.as_deref(),
        captured,
        &ability.choices.modes,
    ) {
        return Err(SimulationError::InvalidObservation);
    }
    if !crate::game::schedule::predecessor::valid_trigger(engine.rules_query(), definition, ability)
    {
        return Err(SimulationError::InvalidObservation);
    }
    if !super::super::trigger_capture_schema::valid(definition, engine.pack.catalog(), captured)
        || ability.program != stacked_program(definition)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    check_spell_actor(engine, ability, definition, captured)?;
    if crate::game::loss_replacement::creates(engine.pack.catalog(), definition)
        && !matches!(captured, [TypedValue::Player(player)] if *player == ability.controller)
    {
        return Err(SimulationError::InvalidObservation);
    }
    // The original trigger belongs to its controller at observation. A
    // subsequent change of control of the source cannot change that fact.
    if !ability.is_copy
        && definition.trigger.as_ref().is_some_and(|trigger| {
            trigger.subject == vizier_content_magic::TriggerSubject::OtherPlayerStep
        })
        && !matches!(captured, [TypedValue::Player(player), ..] if *player != ability.owner && engine.active_player() == Some(*player))
    {
        return Err(SimulationError::InvalidObservation);
    }
    if let Some(trigger) = definition
        .trigger
        .as_ref()
        .filter(|trigger| vizier_content_magic::event_members::manifest_dread(trigger))
    {
        // The payload names public arrivals in one participant's graveyard.
        // A departed member must still point to its record *there*, even
        // when the same physical card has since returned (rule 400.7).
        let [TypedValue::Player(player), members @ ..] = captured else {
            return Err(SimulationError::InvalidObservation);
        };
        if !ability.is_copy
            && trigger.controller_scope
                == vizier_content_magic::TriggerControllerScope::SourceController
            && *player != ability.owner
        {
            return Err(SimulationError::InvalidObservation);
        }
        let query = engine.rules_query();
        let graveyard = query
            .optional_location(crate::state::ZoneKind::Graveyard, Some(*player))
            .ok_or(SimulationError::InvalidObservation)?;
        for member in members {
            let TypedValue::Object(reference) = member else {
                return Err(SimulationError::InvalidObservation);
            };
            let object = query
                .reference_object(reference)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            if object.location != graveyard
                || !matches!(object.role, crate::state::ObjectRole::ZoneCard)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
    }
    if super::super::finished_vote::observes(definition)
        && !super::super::finished_vote::coherent(
            engine.pack.catalog(),
            definition,
            ability.controller,
            captured,
        )
    {
        return Err(SimulationError::InvalidObservation);
    }
    // The cause has left the stack. A player slot alone is insufficient:
    // the witnessed discard must have been caused by an opponent.
    if definition
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.captures_discard_cause())
        && !matches!(captured, [TypedValue::Player(cause)]
            if engine.rules_query().players_are_opponents(ability.controller, *cause))
    {
        return Err(SimulationError::InvalidObservation);
    }
    let trigger_emblem = match definition.owner {
        vizier_content_magic::AbilityOwner::Face(face) => engine
            .pack
            .catalog()
            .face(face)
            .and_then(|face| engine.pack.catalog().card(face.card))
            .filter(|card| card.layout == vizier_content_magic::Layout::Emblem)
            .map(|card| card.id),
        vizier_content_magic::AbilityOwner::Token(_) => None,
    };
    let source_emblem = engine
        .rules_query()
        .reference_object(&ability.source)
        .and_then(|source| crate::state::emblem::object_template(&engine.pack, source));
    // An ability of an emblem card that functions outside the command zone is
    // one that the emblem grants, so its source is the object that has it.
    let granted = source_emblem.is_none()
        && !definition
            .active_zones
            .zones
            .contains(&vizier_content_magic::AbilityZone::Command);
    if trigger_emblem != source_emblem && !granted {
        return Err(SimulationError::InvalidObservation);
    }
    face_down_source::validate_source(engine, ability)?;
    if ability.choices.empty_modes_selected
        && (definition.chooses_modes_on_resolution()
            || definition
                .mode_choice
                .as_ref()
                .is_none_or(|choice| choice.minimum != 0))
    {
        return Err(SimulationError::InvalidObservation);
    }
    super::semantic_announcements::validate(&ability.choices, announced)?;
    super::semantic_costs::validate(ability.activation_cost.as_ref(), &ability.payment)?;
    let unselected_modal = allow_unselected_modes
        && definition.mode_choice.is_some()
        && ability.choices == StackChoices::default();
    if !unselected_modal
        && !super::super::decision_modes::valid_choice(
            definition.mode_choice.as_deref(),
            &ability.choices.modes,
        )
    {
        return Err(SimulationError::InvalidObservation);
    }
    if !crate::game::schedule::arrivals::attack_copy_members(
        engine.rules_query(),
        definition,
        &ability.source,
        captured,
        None,
    ) {
        return Err(SimulationError::InvalidObservation);
    }
    if vizier_content_magic::created_departure::producer(engine.pack.catalog(), definition)
        .is_some()
        && !crate::game::schedule::arrivals::created_members(
            engine.rules_query(),
            &ability.source,
            captured,
        )
    {
        return Err(SimulationError::InvalidObservation);
    }
    if vizier_content_magic::captured_set_sacrifice::is_ability(engine.pack.catalog(), definition) {
        let query = engine.rules_query();
        let source = query
            .reference_object(&ability.source)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let mut members = std::collections::BTreeSet::new();
        let battlefield = query.location(crate::state::ZoneKind::Battlefield, None);
        for value in &ability.captured {
            let TypedValue::Object(reference) = value else {
                return Err(SimulationError::InvalidObservation);
            };
            let object = query
                .reference_object(reference)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            if object.location != battlefield
                || object.id == source.id
                || !members.insert(object.id)
                || object
                    .representation
                    .card_like()
                    .is_some_and(crate::state::CardLikeRepresentation::is_token)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
    } else if definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == vizier_content_magic::TriggerEventKind::StateTrigger
            || (trigger.event == vizier_content_magic::TriggerEventKind::SpellCast
                && trigger.subject == vizier_content_magic::TriggerSubject::Source
                && trigger.captures.is_empty()
                && definition
                    .link
                    .is_some_and(|link| link.role == vizier_content_magic::GRANTED_SPELL_LINK_ROLE))
    }) {
        let [TypedValue::Object(reference)] = &ability.captured[..] else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        let (mut captured, mut source) = (reference.clone(), ability.source.clone());
        resume(engine, &mut captured)?;
        resume(engine, &mut source)?;
        if captured != source {
            return Err(SimulationError::IncompleteKnowledge);
        }
    }
    Ok(())
}

fn resume(engine: &MagicEngine, reference: &mut ObjectReference) -> Result<(), SimulationError> {
    engine
        .rules_query()
        .resume_information_reference(reference)
        .ok_or(SimulationError::IncompleteKnowledge)
}
