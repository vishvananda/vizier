//! Activated announcements derive programs/captures from pinned production
//! metadata. This component does not import trigger histories or private cursors.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{SemanticObjectReference, SemanticReferenceTarget, SimulationError};
use crate::game::activation_announcement::{resolution_captures, resolution_program};
use crate::state::{
    AbilityInstanceId, LockedCost, ObjectReference, PaymentRecord, StackAbilityKind,
    StackAbilityState, StackChoices, TypedValue,
};
use crate::{MagicEngine, ViewerProjection};
use vizier_content_magic::{AbilityDefId, AbilityDefinition};
use vizier_core::{EventSeq, Hash256, PlayerId};

/// Native instance IDs encode an exact stack incarnation, not an ability
/// definition. Resolve that occurrence before the ordinary recipient reference
/// closure validates its source, pinned payload and announcement visibility.
pub(super) fn instance_reference(
    engine: &MagicEngine,
    instance: AbilityInstanceId,
) -> Result<ObjectReference, SimulationError> {
    let object = vizier_core::ObjectId::try_from_parts(
        u32::try_from(instance.0 & u64::from(u32::MAX))
            .map_err(|_| SimulationError::IncompleteKnowledge)?,
        u32::try_from(instance.0 >> 32).map_err(|_| SimulationError::IncompleteKnowledge)?,
    )
    .map_err(|_| SimulationError::IncompleteKnowledge)?;
    let query = engine.rules_query();
    let mut reference = ObjectReference::Live(object);
    query
        .resume_information_reference(&mut reference)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let occurrence = match reference {
        ObjectReference::Live(object) => query.object(object),
        ObjectReference::LastKnown(id) => query.last_known(id).map(|row| &row.object),
    }
    .ok_or(SimulationError::IncompleteKnowledge)?;
    if occurrence.game != engine.state.active_game_id()
        || !matches!(&occurrence.role, crate::state::ObjectRole::StackAbility(ability)
            if ability.instance == instance
                && crate::game::activation::ability_instance(occurrence.id) == instance)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(reference)
}

/// A standalone content pin and public announcement identity. Resolution captures
/// must be derivable from the graph's source/choices; opaque values are not copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticActivatedAnnouncement {
    pub is_copy: bool,
    pub cardpack_hash: Hash256,
    pub definition: AbilityDefId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub ninjutsu: Option<(SemanticReferenceTarget, PlayerId)>,
    /// Exact origin of a linked exiler or a grant whose resolution reads its origin.
    pub link_origin: Option<SemanticObjectReference>,
    /// Public tap history retained by a pending source-bound duration.
    pub source_tap_epoch: Option<super::SemanticTimestamp>,
    /// Color words of the stack ability after substitutions at activation:
    /// at most four, without repeats, in the order white, blue, black, red,
    /// green.
    pub color_words: Vec<crate::state::Color>,
}

/// Already-mapped local facts supplied by an independent construction owner.
/// They are not a recipient wire payload or permission to copy a live checkpoint.
pub struct LocalActivatedAnnouncement {
    pub source: ObjectReference,
    pub choices: StackChoices,
    pub cost: LockedCost,
    pub payment: PaymentRecord,
    pub instance: AbilityInstanceId,
    pub created_by: EventSeq,
    pub ninjutsu: Option<(crate::state::TargetRef, PlayerId)>,
    pub link_origin: Option<ObjectReference>,
    pub source_tap_epoch: Option<crate::state::Timestamp>,
}

pub(super) fn export(
    engine: &MagicEngine,
    viewer: PlayerId,
    ability: &StackAbilityState,
    history: &mut super::semantic_history::History,
    mut reference: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticActivatedAnnouncement, SimulationError> {
    if ability.kind != StackAbilityKind::Activated {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let definition = definition(engine, ability.definition)?;
    let permitted = if ability.controller == viewer {
        super::semantic_announcement_visibility::random_discard_selection(
            engine,
            definition,
            ability.owner,
            &ability.choices,
            ability.activation_cost.as_ref(),
        )
        .unwrap_or(true)
    } else {
        super::semantic_announcement_visibility::public_activation_selection(
            engine,
            Some(viewer),
            ability,
        )
    };
    check_choices(definition, &ability.choices, permitted)?;
    if ability.captured.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(SimulationError::WorkBudget);
    }
    let mut source = ability.source.clone();
    resume(engine, &mut source)?;
    // An emblem has no characteristics to show; its public identity stands
    // for it (rule 114.4).
    if engine
        .stack_ability_source(viewer, &source, &mut ViewerProjection::new(viewer, 1))
        .is_none()
        && engine.public_emblem_source(viewer, &source).is_none()
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    if resolution_program(definition, &ability.choices) != Some(ability.program) {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let expected = resolution_captures(definition, &source, &ability.choices)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let link_origin = if requires_origin(engine, definition) {
        let Some(TypedValue::Object(origin)) = ability.captured.last() else {
            return Err(SimulationError::InvalidObservation);
        };
        Some(reference(origin)?)
    } else {
        None
    };
    let captures = if link_origin.is_some() {
        &ability.captured[..ability.captured.len() - 1]
    } else if crate::game::ninjutsu::is_ability(definition) {
        ability
            .captured
            .get(
                ..ability
                    .captured
                    .len()
                    .checked_sub(2)
                    .ok_or(SimulationError::IncompleteKnowledge)?,
            )
            .ok_or(SimulationError::IncompleteKnowledge)?
    } else {
        &ability.captured
    };
    let tail_index = captures.len();
    let catalog = engine.pack.catalog();
    let (captures, words) =
        crate::game::activation_announcement::split_color_words(catalog, definition, captures);
    let color_words: Vec<_> = words.iter().filter_map(color_word).collect();
    if let Some(printed) = crate::game::activation_announcement::color_words(catalog, definition)
        && !crate::game::activation_announcement::valid_color_words(&color_words, printed)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    if expected.len() != captures.len() {
        return Err(SimulationError::IncompleteKnowledge);
    }
    for (expected, actual) in expected.iter().zip(captures) {
        let (TypedValue::Object(expected), TypedValue::Object(actual)) = (expected, actual) else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        let (mut expected, mut actual) = (expected.clone(), actual.clone());
        resume(engine, &mut expected)?;
        resume(engine, &mut actual)?;
        if expected != actual {
            return Err(SimulationError::IncompleteKnowledge);
        }
    }
    let ninjutsu = if crate::game::ninjutsu::is_ability(definition) {
        let [defender, TypedValue::Player(player)] = &ability.captured[tail_index..] else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        let player = *player;
        let defender = match defender {
            TypedValue::Player(defender) => SemanticReferenceTarget::Player(*defender),
            TypedValue::Object(defender) => SemanticReferenceTarget::Object(reference(defender)?),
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
            | TypedValue::Rule(_) => return Err(SimulationError::IncompleteKnowledge),
        };
        if engine.rules_query().player(player).is_none() {
            return Err(SimulationError::InvalidObservation);
        }
        Some((defender, player))
    } else {
        None
    };
    Ok(SemanticActivatedAnnouncement {
        is_copy: ability.is_copy,
        cardpack_hash: engine.pack.canonical_hash(),
        definition: ability.definition,
        owner: ability.owner,
        controller: ability.controller,
        ninjutsu,
        link_origin,
        color_words,
        source_tap_epoch: ability
            .source_tap_epoch
            .map(|epoch| history.timestamp(epoch))
            .transpose()?,
    })
}

impl SemanticActivatedAnnouncement {
    /// Reconstruct a local payload using production program/capture selection.
    /// All objects and historical snapshots must already exist in the independent
    /// engine. Targets retain their incarnations even when their information is
    /// captured for later queries. No costs, entry effects or triggers are replayed.
    /// The caller owns temporal/instance binding and staged state/content validation.
    ///
    /// # Errors
    /// Rejects wrong content, unsupported metadata, invalid choices, missing local
    /// references and impossible player/event bindings. This is not root admission.
    pub fn reconstruct(
        &self,
        engine: &MagicEngine,
        mut local: LocalActivatedAnnouncement,
    ) -> Result<StackAbilityState, SimulationError> {
        if self.cardpack_hash != engine.pack.canonical_hash()
            || engine.rules_query().player(self.owner).is_none()
            || engine.rules_query().player(self.controller).is_none()
            || local.created_by > engine.state.next_event
        {
            return Err(SimulationError::InvalidObservation);
        }
        let definition = definition(engine, self.definition)?;
        // Rebuilding accepts what the export was permitted to hand over: the
        // graph was already filtered for its recipient.
        check_choices(definition, &local.choices, true)?;
        if super::semantic_announcement_visibility::random_discard_selection(
            engine,
            definition,
            self.owner,
            &local.choices,
            Some(&local.cost),
        ) == Some(false)
        {
            return Err(SimulationError::InvalidObservation);
        }
        super::semantic_costs::validate(Some(&local.cost), &local.payment)?;
        resume(engine, &mut local.source)?;
        let program = resolution_program(definition, &local.choices)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let mut captured = resolution_captures(definition, &local.source, &local.choices)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        for value in &mut captured {
            let TypedValue::Object(reference) = value else {
                return Err(SimulationError::IncompleteKnowledge);
            };
            resume(engine, reference)?;
        }
        let words_match =
            crate::game::activation_announcement::color_words(engine.pack.catalog(), definition)
                .map_or(self.color_words.is_empty(), |printed| {
                    crate::game::activation_announcement::valid_color_words(
                        &self.color_words,
                        printed,
                    )
                });
        if !words_match {
            return Err(SimulationError::InvalidObservation);
        }
        captured.extend(self.color_words.iter().copied().map(TypedValue::Color));
        match (&self.link_origin, local.link_origin) {
            (Some(_), Some(mut origin)) if requires_origin(engine, definition) => {
                resume(engine, &mut origin)?;
                captured.push(TypedValue::Object(origin));
            }
            (None, None) if !requires_origin(engine, definition) => {}
            (Some(_) | None, Some(_) | None) => {
                return Err(SimulationError::InvalidObservation);
            }
        }
        match (&self.ninjutsu, local.ninjutsu) {
            (Some((semantic, player)), Some((defender, local_player)))
                if crate::game::ninjutsu::is_ability(definition)
                    && *player == local_player
                    && engine.rules_query().player(local_player).is_some() =>
            {
                let value = match defender {
                    crate::state::TargetRef::Player(actual)
                        if *semantic == SemanticReferenceTarget::Player(actual)
                            && actual == local_player =>
                    {
                        TypedValue::Player(actual)
                    }
                    crate::state::TargetRef::Object(actual)
                        if matches!(semantic, SemanticReferenceTarget::Object(_)) =>
                    {
                        let mut reference = ObjectReference::Live(actual);
                        resume(engine, &mut reference)?;
                        TypedValue::Object(reference)
                    }
                    crate::state::TargetRef::Player(_)
                    | crate::state::TargetRef::Object(_)
                    | crate::state::TargetRef::Team(_) => {
                        return Err(SimulationError::InvalidObservation);
                    }
                };
                captured.extend([value, TypedValue::Player(local_player)]);
            }
            (None, None) if !crate::game::ninjutsu::is_ability(definition) => {}
            (Some(_) | None, Some(_) | None) => {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let query = engine.rules_query();
        if self.source_tap_epoch.is_some() != local.source_tap_epoch.is_some()
            || local.source_tap_epoch.is_some()
                != crate::game::program_action::records_source_tap(
                    engine.pack.catalog(),
                    self.definition,
                    program,
                )
            || local.source_tap_epoch.is_some_and(|epoch| {
                epoch > engine.state.next_timestamp
                    || !query.reference_object(&local.source).is_some_and(|object| {
                        matches!(&object.role, crate::state::ObjectRole::Permanent(permanent)
                            if epoch <= permanent.tap_state_epoch)
                    })
            })
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(StackAbilityState {
            is_copy: self.is_copy,
            instance: local.instance,
            owner: self.owner,
            controller: self.controller,
            kind: StackAbilityKind::Activated,
            definition: self.definition,
            source: local.source,
            captured,
            program,
            choices: local.choices,
            activation_cost: Some(local.cost),
            source_tap_epoch: local.source_tap_epoch,
            source_control_epoch: None,
            payment: local.payment,
            created_by: local.created_by,
        })
    }
}

fn definition(
    engine: &MagicEngine,
    id: AbilityDefId,
) -> Result<&AbilityDefinition, SimulationError> {
    engine
        .pack
        .catalog()
        .ability(id)
        .filter(|definition| {
            definition
                .activation
                .as_ref()
                .is_some_and(|activation| !activation.is_mana_ability)
        })
        .ok_or(SimulationError::IncompleteKnowledge)
}

fn check_choices(
    definition: &AbilityDefinition,
    choices: &StackChoices,
    announced: bool,
) -> Result<(), SimulationError> {
    super::semantic_announcements::validate(choices, announced)?;
    if definition.resolution_objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(SimulationError::WorkBudget);
    }
    if !crate::game::decision_modes::valid_choice(
        definition.announcement_mode_choice(),
        &choices.modes,
    ) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

fn resume(engine: &MagicEngine, reference: &mut ObjectReference) -> Result<(), SimulationError> {
    engine
        .rules_query()
        .resume_information_reference(reference)
        .ok_or(SimulationError::IncompleteKnowledge)
}

/// The color of a captured word. The other captures name no word.
pub(super) fn color_word(value: &TypedValue) -> Option<crate::state::Color> {
    match value {
        TypedValue::Color(color) => Some(*color),
        TypedValue::Bool(_)
        | TypedValue::Integer(_)
        | TypedValue::Player(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::Rule(_) => None,
    }
}

fn requires_origin(engine: &MagicEngine, definition: &AbilityDefinition) -> bool {
    crate::game::imprint::is_exiler(definition)
        || crate::game::activation::needs_grant_origin(engine, definition)
}
