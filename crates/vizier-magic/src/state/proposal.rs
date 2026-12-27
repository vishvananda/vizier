use std::collections::BTreeSet;
use std::fmt;

use vizier_core::ObjectId;
use vizier_rules::ProposalKind;

use super::{
    CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT, CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE, CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    COMBAT_DAMAGE_PREVENTION_PREDICATE, CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE,
    CardSubstrate, DAMAGE_CANT_BE_PREVENTED, DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE,
    DESTRUCTION_REMOVE_DAMAGE_CLASS, DESTRUCTION_REMOVE_DAMAGE_PREDICATE, DamageEvent,
    DamageRecipient, EffectId, EffectKind, FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE,
    LOCKED_DAMAGE_PREVENTION_PREDICATE, MagicEventKind, MagicState,
    OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE, OBJECT_DAMAGE_PREVENTION_PREDICATE,
    REGENERATION_DESTROY_PREDICATE, REGENERATION_REPLACEMENT_CLASS, Representation,
    SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE, SOURCE_DAMAGE_CANT_BE_PREVENTED,
    TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE, TypedValue, UNTAP_NEXT_CONTROLLER_PREDICATE,
    UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE, UNTAP_STEP_RESTRICTION_PREDICATE,
    UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE, duration_active,
};

#[path = "proposal_attached_damage_redirection.rs"]
mod attached_damage_redirection;
#[path = "proposal_chosen_source_target.rs"]
mod chosen_source_target;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProposalInterceptionKind {
    Replacement,
    Prevention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProposalInterception {
    pub effect: EffectId,
    pub proposal: ProposalKind,
    pub kind: ProposalInterceptionKind,
    pub priority: super::ReplacementClassId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalError {
    Unhandled {
        proposals: Vec<ProposalKind>,
        effects: Vec<ProposalInterception>,
    },
    IndexMismatch {
        proposal: ProposalKind,
        indexed: Vec<ProposalInterception>,
        complete: Vec<ProposalInterception>,
    },
}

impl ProposalError {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Unhandled { .. } => "proposal_interception_unhandled",
            Self::IndexMismatch { .. } => "proposal_interception_index_mismatch",
        }
    }
}

impl fmt::Display for ProposalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unhandled { proposals, effects } => write!(
                formatter,
                "{proposals:?} proposal families have {} unresolved interception effect(s)",
                effects.len()
            ),
            Self::IndexMismatch {
                proposal,
                indexed,
                complete,
            } => write!(
                formatter,
                "{proposal:?} proposal index returned {} candidate(s), complete scan returned {}",
                indexed.len(),
                complete.len()
            ),
        }
    }
}

impl std::error::Error for ProposalError {}

/// Rejects a replaceable event when an active effect has not been evaluated.
///
/// Replay applies already-final events and intentionally does not call this
/// function. Production command execution calls it before publishing an event,
/// so adding an effect cannot silently bypass replacement or prevention.
///
/// # Errors
///
/// Returns the ordered active interception candidates that still require the
/// rules evaluator or a player decision.
pub fn ensure_event_proposal_resolved(
    state: &MagicState,
    event: &MagicEventKind,
    consumed: &BTreeSet<EffectId>,
) -> Result<(), ProposalError> {
    if state.effects().is_empty() {
        return Ok(());
    }
    let proposals = event_proposal_kinds(event);
    if proposals.is_empty() {
        return Ok(());
    }
    let mut consumed = consumed.clone();
    if let MagicEventKind::DamageDealt(damage) = event {
        consumed.extend(
            damage
                .prevention
                .iter()
                .filter_map(crate::state::DamagePrevention::shield)
                .map(|result| result.effect),
        );
    }
    #[cfg(any(test, feature = "runtime-profiling"))]
    super::profile::record_proposal_consumed_clone(consumed.len());
    ensure_proposal_families_resolved(state, event, proposals, &consumed, false)
}

pub(crate) fn ensure_event_proposal_resolved_checked(
    state: &MagicState,
    event: &MagicEventKind,
    consumed: &BTreeSet<EffectId>,
) -> Result<(), ProposalError> {
    let proposals = event_proposal_kinds(event);
    if proposals.is_empty() {
        return Ok(());
    }
    let mut consumed = consumed.clone();
    if let MagicEventKind::DamageDealt(damage) = event {
        consumed.extend(
            damage
                .prevention
                .iter()
                .filter_map(crate::state::DamagePrevention::shield)
                .map(|result| result.effect),
        );
    }
    #[cfg(any(test, feature = "runtime-profiling"))]
    super::profile::record_proposal_consumed_clone(consumed.len());
    ensure_proposal_families_resolved(state, event, proposals, &consumed, true)
}

fn ensure_proposal_families_resolved(
    state: &MagicState,
    event: &MagicEventKind,
    proposals: Vec<ProposalKind>,
    consumed: &BTreeSet<EffectId>,
    validate_index: bool,
) -> Result<(), ProposalError> {
    let effects = ordered_interceptions(state, event, &proposals, consumed, validate_index)?;
    if effects.is_empty() {
        Ok(())
    } else {
        Err(ProposalError::Unhandled { proposals, effects })
    }
}

fn ordered_interceptions(
    state: &MagicState,
    event: &MagicEventKind,
    proposals: &[ProposalKind],
    consumed: &BTreeSet<EffectId>,
    validate_index: bool,
) -> Result<Vec<ProposalInterception>, ProposalError> {
    let mut effects = Vec::new();
    for proposal in proposals {
        let candidates = proposal_interceptions(state, event, *proposal, consumed);
        if validate_index {
            let complete = proposal_interceptions_complete_scan(state, event, *proposal, consumed);
            #[cfg(any(test, feature = "runtime-profiling"))]
            super::profile::record_proposal_reference_scan(proposal_effects(state, event).count());
            if candidates != complete {
                return Err(ProposalError::IndexMismatch {
                    proposal: *proposal,
                    indexed: candidates,
                    complete,
                });
            }
        }
        effects.extend(candidates);
    }
    effects.sort_by_key(|value| (value.priority, value.effect, value.proposal));
    Ok(effects)
}

#[must_use]
pub fn proposal_interceptions(
    state: &MagicState,
    event: &MagicEventKind,
    proposal: ProposalKind,
    consumed: &BTreeSet<EffectId>,
) -> Vec<ProposalInterception> {
    let mut games = proposal_games(state, event);
    let mut candidates = games
        .next()
        .map(|game| state.proposal_effect_candidates(game, proposal))
        .unwrap_or_default();
    for game in games {
        candidates.extend(state.proposal_effect_candidates(game, proposal));
    }
    // A prevention effect prevents nothing while no damage can be prevented,
    // so the event need not have applied it (rule 615.12).
    let unpreventable = !candidates.is_empty() && proposal == ProposalKind::Damage && {
        proposal_games(state, event).any(|game| damage_prevention_forbidden(state, game, event))
    };
    let mut effects = candidates
        .iter()
        .filter_map(|id| {
            let effect = state.effects().get(*id)?;
            if consumed.contains(id)
                || !proposal_affects_game(state, event, effect.game)
                || !duration_active(state, &effect.duration)
            {
                return None;
            }
            match &effect.kind {
                EffectKind::Replacement(value)
                    if value.proposal_kind == proposal
                        && !is_specialized_zone_replacement(value)
                        && !damage_interception_restricted(state, effect, event)
                        && replacement_applies(effect, value, event) =>
                {
                    Some(ProposalInterception {
                        effect: *id,
                        proposal,
                        kind: ProposalInterceptionKind::Replacement,
                        priority: value.priority,
                    })
                }
                EffectKind::Prevention(value)
                    if value.proposal_kind == proposal
                        && !unpreventable
                        && !damage_interception_restricted(state, effect, event)
                        && prevention_applies(state, effect, value, event) =>
                {
                    Some(ProposalInterception {
                        effect: *id,
                        proposal,
                        kind: ProposalInterceptionKind::Prevention,
                        priority: value.priority,
                    })
                }
                EffectKind::Continuous(_)
                | EffectKind::Replacement(_)
                | EffectKind::Prevention(_)
                | EffectKind::Query(_)
                | EffectKind::DelayedTrigger(_)
                | EffectKind::Scheduled(_) => None,
            }
        })
        .collect::<Vec<_>>();
    effects.sort_by_key(|value| (value.priority, value.effect));
    #[cfg(any(test, feature = "runtime-profiling"))]
    super::profile::record_proposal_query(
        proposal,
        0,
        candidates.len(),
        effects.len(),
        candidates.len(),
    );
    effects
}

fn proposal_interceptions_complete_scan(
    state: &MagicState,
    event: &MagicEventKind,
    proposal: ProposalKind,
    consumed: &BTreeSet<EffectId>,
) -> Vec<ProposalInterception> {
    let unpreventable = proposal == ProposalKind::Damage
        && proposal_games(state, event).any(|game| damage_prevention_forbidden(state, game, event));
    let mut effects = proposal_effects(state, event)
        .filter(|(id, effect)| {
            !consumed.contains(id)
                && proposal_affects_game(state, event, effect.game)
                && duration_active(state, &effect.duration)
        })
        .filter_map(|(id, effect)| match &effect.kind {
            EffectKind::Replacement(value)
                if value.proposal_kind == proposal
                    && !is_specialized_zone_replacement(value)
                    && !damage_interception_restricted(state, effect, event)
                    && replacement_applies(effect, value, event) =>
            {
                Some(ProposalInterception {
                    effect: id,
                    proposal,
                    kind: ProposalInterceptionKind::Replacement,
                    priority: value.priority,
                })
            }
            EffectKind::Prevention(value)
                if value.proposal_kind == proposal
                    && !unpreventable
                    && !damage_interception_restricted(state, effect, event)
                    && prevention_applies(state, effect, value, event) =>
            {
                Some(ProposalInterception {
                    effect: id,
                    proposal,
                    kind: ProposalInterceptionKind::Prevention,
                    priority: value.priority,
                })
            }
            EffectKind::Continuous(_)
            | EffectKind::Replacement(_)
            | EffectKind::Prevention(_)
            | EffectKind::Query(_)
            | EffectKind::DelayedTrigger(_)
            | EffectKind::Scheduled(_) => None,
        })
        .collect::<Vec<_>>();
    effects.sort_by_key(|value| (value.priority, value.effect));
    effects
}

fn proposal_affects_game(
    state: &MagicState,
    event: &MagicEventKind,
    game: super::GameInstanceId,
) -> bool {
    match event {
        MagicEventKind::LifeChanged { game: affected, .. }
        | MagicEventKind::RoomFullyUnlocked { game: affected, .. }
        | MagicEventKind::RoomDoorsUnlocked { game: affected, .. }
        | MagicEventKind::EvidenceCollected { game: affected, .. }
        | MagicEventKind::CardsLookedAt { game: affected, .. }
        | MagicEventKind::Surveilled { game: affected, .. }
        | MagicEventKind::KeywordActionPerformed { game: affected, .. }
        | MagicEventKind::CardsDrawn { game: affected, .. }
        | MagicEventKind::PlayerCounterChanged { game: affected, .. }
        | MagicEventKind::TeamCounterChanged { game: affected, .. } => *affected == game,
        MagicEventKind::ObjectCounterChanged { object, .. }
        | MagicEventKind::PermanentChanged { object, .. } => state
            .objects()
            .get(*object)
            .is_some_and(|object| object.game == game),
        MagicEventKind::ObjectCreated { object, .. } => object.game == game,
        MagicEventKind::ZoneChanged(batch) => batch.transitions.iter().any(|transition| {
            transition.last_known.object.game == game
                || transition
                    .successors
                    .iter()
                    .any(|successor| successor.object.game == game)
        }),
        MagicEventKind::DamageDealt(damage) => damage.assignments.iter().any(|assignment| {
            assignment
                .recipients
                .iter()
                .any(|recipient| match recipient {
                    DamageRecipient::Player { game: affected, .. } => *affected == game,
                    DamageRecipient::Object { object, .. } => state
                        .objects()
                        .get(*object)
                        .is_some_and(|object| object.game == game),
                })
        }),
        _ => false,
    }
}

fn proposal_games<'a>(
    state: &'a MagicState,
    event: &'a MagicEventKind,
) -> impl Iterator<Item = super::GameInstanceId> + use<'a> {
    state
        .instances
        .iter()
        .filter_map(move |(game, _)| proposal_affects_game(state, event, game).then_some(game))
}

fn proposal_effects<'a>(
    state: &'a MagicState,
    event: &'a MagicEventKind,
) -> impl Iterator<Item = (EffectId, &'a super::EffectState)> + use<'a> {
    proposal_games(state, event).flat_map(|game| state.effects().in_game(game))
}

fn replacement_applies(
    effect: &super::EffectState,
    replacement: &super::ReplacementEffect,
    event: &MagicEventKind,
) -> bool {
    if replacement.proposal_kind == ProposalKind::Draw
        && replacement.predicate.is_none()
        && matches!(
            replacement.priority,
            super::OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS
                | super::LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS
                | super::NEXT_DRAW_BODY_CLASS
        )
    {
        return matches!(event, MagicEventKind::CardsDrawn { player, .. }
            if effect.controller == Some(*player));
    }
    match replacement.predicate {
        Some(super::ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE) => {
            let MagicEventKind::DamageDealt(damage) = event else {
                return false;
            };
            attached_damage_redirection::matches(damage, &effect.captured)
        }
        Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE) => {
            let MagicEventKind::DamageDealt(damage) = event else {
                return false;
            };
            damage_matches_chosen_source_and_recipient(damage, &effect.captured)
        }
        Some(CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE) => {
            let MagicEventKind::DamageDealt(damage) = event else {
                return false;
            };
            damage_matches_chosen_source(damage, &effect.captured)
        }
        Some(DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE) => {
            let MagicEventKind::DamageDealt(damage) = event else {
                return false;
            };
            damage_matches_recipient(damage, &effect.captured)
        }
        // Dedicated planners evaluate these predicates. Permanent redirection
        // reads current characteristics. The untap restriction only applies
        // during the untap step.
        Some(
            CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE
            | TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE
            | super::UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE
            | CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE
            | UNTAP_NEXT_CONTROLLER_PREDICATE
            | UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE
            | UNTAP_STEP_RESTRICTION_PREDICATE
            | UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE,
        ) => false,
        _ => true,
    }
}

/// Whether an effect of this game says that no damage of this event can be
/// prevented: all damage, or that of each source that deals it (rule 615.12).
/// One pass over the effects of the game for each assignment.
fn damage_prevention_forbidden(
    state: &MagicState,
    game: super::GameInstanceId,
    event: &MagicEventKind,
) -> bool {
    let forbidden = |tag: super::RuleTag, source: Option<&super::ObjectReference>| {
        state.effects().in_game(game).any(|(_, effect)| {
            matches!(&effect.kind, EffectKind::Query(query)
                if query.kind == super::RuleQueryKind::Restriction && query.query == tag)
                && source.is_none_or(|source| {
                    matches!(&effect.source, super::RulesSource::Object(made) if made == source)
                })
                && duration_active(state, &effect.duration)
        })
    };
    if forbidden(DAMAGE_CANT_BE_PREVENTED, None) {
        return true;
    }
    let MagicEventKind::DamageDealt(damage) = event else {
        return false;
    };
    !damage.assignments.is_empty()
        && damage
            .assignments
            .iter()
            .all(|assignment| forbidden(SOURCE_DAMAGE_CANT_BE_PREVENTED, Some(&assignment.source)))
}

fn damage_interception_restricted(
    state: &MagicState,
    effect: &super::EffectState,
    event: &MagicEventKind,
) -> bool {
    let MagicEventKind::DamageDealt(damage) = event else {
        return false;
    };
    let restricted = |object| {
        state.active_effects().any(|(_, effect)| {
            duration_active(state, &effect.duration)
                && matches!(&effect.kind, EffectKind::Query(query)
                    if query.kind == super::RuleQueryKind::Restriction
                        && query.query == CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT)
                && effect.captured.as_slice()
                    == [TypedValue::Object(super::ObjectReference::Live(object))]
        })
    };
    if let Some(TypedValue::Object(super::ObjectReference::Live(target))) = effect.captured.first()
        && restricted(*target)
        && damage.assignments.iter().any(|assignment| {
            assignment.recipients.iter().any(|recipient| {
                matches!(recipient, DamageRecipient::Object { object, amount, .. }
                    if object == target && *amount > super::GameInt::ZERO)
            })
        })
    {
        return true;
    }
    let mut has_damage = false;
    for recipient in damage
        .assignments
        .iter()
        .flat_map(|assignment| &assignment.recipients)
    {
        if !matches!(recipient, DamageRecipient::Object { amount, .. } if *amount > super::GameInt::ZERO)
        {
            return false;
        }
        let DamageRecipient::Object { object, .. } = recipient else {
            unreachable!("player damage returned above");
        };
        has_damage = true;
        if !restricted(*object) {
            return false;
        }
    }
    has_damage
}

/// Reports whether the captured permanent is prohibited from untapping as
/// part of its controller's normal untap-step processing.
///
/// When `validate_index` is set, the proposal index is checked against a full
/// effects-arena scan before returning the result.
pub(crate) fn untap_step_restricted(
    state: &MagicState,
    object: ObjectId,
    controller: vizier_core::PlayerId,
    validate_index: bool,
) -> Result<bool, ProposalError> {
    let Some(game) = state.objects().get(object).map(|object| object.game) else {
        return Ok(false);
    };
    let candidates = state.proposal_effect_candidates(game, ProposalKind::TapState);
    let indexed =
        untap_step_restriction_candidates(state, object, controller, candidates.iter().copied());
    #[cfg(any(test, feature = "runtime-profiling"))]
    super::profile::record_proposal_query(
        ProposalKind::TapState,
        0,
        candidates.len(),
        indexed.len(),
        0,
    );
    if validate_index {
        let complete = untap_step_restriction_candidates(
            state,
            object,
            controller,
            state.effects().in_game(game).map(|(id, _)| id),
        );
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::profile::record_proposal_reference_scan(state.effects().in_game(game).count());
        if indexed != complete {
            return Err(ProposalError::IndexMismatch {
                proposal: ProposalKind::TapState,
                indexed,
                complete,
            });
        }
    }
    Ok(!indexed.is_empty())
}

fn untap_step_restriction_candidates(
    state: &MagicState,
    object: ObjectId,
    controller: vizier_core::PlayerId,
    candidates: impl Iterator<Item = super::EffectId>,
) -> Vec<ProposalInterception> {
    let mut effects = candidates
        .filter_map(|id| {
            let effect = state.effects().get(id)?;
            if state
                .objects()
                .get(object)
                .is_none_or(|object| object.game != effect.game)
                || !duration_active(state, &effect.duration)
                // A deadline for "your next untap" does not follow a stolen
                // permanent into the new controller's untap step.
                || matches!(&effect.duration, super::Duration::UntilNextStep { player, step: super::StepKind::Upkeep, .. } if *player != controller)
            {
                return None;
            }
            let EffectKind::Replacement(replacement) = &effect.kind else {
                return None;
            };
            if replacement.proposal_kind != ProposalKind::TapState
                || (replacement.predicate == Some(UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE)
                    && effect.controller != Some(controller))
                || !untap_restriction_captures_match(
                    state,
                    object,
                    replacement.predicate,
                    &effect.captured,
                )
            {
                return None;
            }
            Some(ProposalInterception {
                effect: id,
                proposal: ProposalKind::TapState,
                kind: ProposalInterceptionKind::Replacement,
                priority: replacement.priority,
            })
        })
        .collect::<Vec<_>>();
    effects.sort_by_key(|value| (value.priority, value.effect));
    effects
}

fn untap_restriction_captures_match(
    state: &MagicState,
    object: ObjectId,
    predicate: Option<super::PredicateId>,
    captured: &[super::TypedValue],
) -> bool {
    match predicate {
        Some(
            UNTAP_STEP_RESTRICTION_PREDICATE
            | UNTAP_NEXT_CONTROLLER_PREDICATE
            | UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE,
        ) => matches!(
            captured,
            [super::TypedValue::Object(super::ObjectReference::Live(target))]
                if *target == object
        ),
        Some(UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE) => {
            let [
                super::TypedValue::Object(super::ObjectReference::Live(target)),
                super::TypedValue::Integer(counter),
            ] = captured
            else {
                return false;
            };
            *target == object
                && state.objects().get(object).is_some_and(|value| {
                    crate::game::counter_kind_from_runtime_tag(counter.get()).is_some_and(|kind| {
                        value
                            .counters
                            .get(&kind)
                            .is_some_and(|count| *count > super::GameInt::ZERO)
                    })
                })
        }
        _ => false,
    }
}

fn damage_matches_recipient(damage: &DamageEvent, captured: &[super::TypedValue]) -> bool {
    let [
        super::TypedValue::Player(_),
        super::TypedValue::Object(super::ObjectReference::Live(target)),
    ] = captured
    else {
        return false;
    };
    damage.assignments.iter().any(|assignment| {
        assignment.recipients.iter().any(|recipient| {
            matches!(recipient, DamageRecipient::Object { object, amount } if object == target && *amount > super::GameInt::ZERO)
        })
    })
}

fn damage_matches_chosen_source_and_recipient(
    damage: &DamageEvent,
    captured: &[super::TypedValue],
) -> bool {
    let [
        super::TypedValue::Player(_),
        super::TypedValue::Object(source),
        super::TypedValue::Object(super::ObjectReference::Live(target)),
    ] = captured
    else {
        return false;
    };
    damage.assignments.iter().any(|assignment| {
        &assignment.source == source
            && assignment.recipients.iter().any(|recipient| {
                matches!(recipient, DamageRecipient::Object { object, amount } if object == target && *amount > super::GameInt::ZERO)
            })
    })
}

fn prevention_applies(
    state: &MagicState,
    effect: &super::EffectState,
    prevention: &super::PreventionEffect,
    event: &MagicEventKind,
) -> bool {
    let MagicEventKind::DamageDealt(damage) = event else {
        return false;
    };
    match prevention.predicate {
        Some(LOCKED_DAMAGE_PREVENTION_PREDICATE) => {
            damage_matches_locked_recipient(damage, effect.captured.first())
        }
        Some(
            CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
            | super::CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
            | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE,
        ) => damage_matches_chosen_source(damage, &effect.captured),
        Some(CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE) => {
            chosen_source_target::matches(damage, &effect.captured)
        }
        Some(
            predicate @ (CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE
            | CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE),
        ) => {
            let flow = state
                .active_or_enclosing_flow(effect.game)
                .map(|context| context.flow());
            !matches!(
                super::partial_damage_prevention::affected_player(
                    damage,
                    predicate,
                    &effect.captured,
                    flow
                ),
                Ok(None)
            )
        }
        Some(COMBAT_DAMAGE_PREVENTION_PREDICATE) => damage
            .assignments
            .iter()
            .any(|assignment| assignment.combat),
        Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE) => {
            let Some(super::TypedValue::Object(target)) = effect.captured.first() else {
                return false;
            };
            damage
                .assignments
                .iter()
                .any(|assignment| assignment.combat && &assignment.source == target)
        }
        // These predicates depend on source characteristics. RulesQuery resolves them
        // because the state-only proposal preflight has no definition catalog.
        Some(
            FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE
            | super::ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE
            | super::FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
            | super::CREATED_DAMAGE_EFFECT_PREDICATE,
        ) => false,
        Some(OBJECT_DAMAGE_PREVENTION_PREDICATE) => {
            let Some(super::TypedValue::Object(target)) = effect.captured.first() else {
                return false;
            };
            damage
                .assignments
                .iter()
                .any(|assignment| &assignment.source == target)
        }
        Some(OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE) => {
            let Some(super::TypedValue::Object(target)) = effect.captured.first() else {
                return false;
            };
            damage.assignments.iter().any(|assignment| {
                assignment.combat
                    && (&assignment.source == target
                        || assignment.recipients.iter().any(|recipient| {
                            matches!(recipient, DamageRecipient::Object { object, amount }
                                if target == &super::ObjectReference::Live(*object)
                                    && *amount > super::GameInt::ZERO)
                        }))
            })
        }
        _ => true,
    }
}

fn damage_matches_chosen_source(damage: &DamageEvent, captured: &[super::TypedValue]) -> bool {
    let (Some(super::TypedValue::Player(player)), Some(super::TypedValue::Object(source))) =
        (captured.first(), captured.get(1))
    else {
        return false;
    };
    damage.assignments.iter().any(|assignment| {
        &assignment.source == source
            && assignment
                .recipients
                .iter()
                .any(|recipient| match (captured.get(2), recipient) {
                    (
                        Some(super::TypedValue::Object(super::ObjectReference::Live(target))),
                        DamageRecipient::Object { object, .. },
                    ) => target == object,
                    (Some(super::TypedValue::Object(_)), DamageRecipient::Player { .. })
                    | (_, DamageRecipient::Object { .. }) => false,
                    (
                        _,
                        DamageRecipient::Player {
                            player: recipient, ..
                        },
                    ) => recipient == player,
                })
    })
}

fn damage_matches_locked_recipient(
    damage: &DamageEvent,
    recipient: Option<&super::TypedValue>,
) -> bool {
    damage.assignments.iter().any(|assignment| {
        assignment
            .recipients
            .iter()
            .any(|candidate| match (recipient, candidate) {
                (
                    Some(super::TypedValue::Player(expected)),
                    DamageRecipient::Player { player, .. },
                ) => expected == player,
                (
                    Some(super::TypedValue::Object(super::ObjectReference::Live(expected))),
                    DamageRecipient::Object { object, .. },
                ) => expected == object,
                _ => false,
            })
    })
}

fn is_specialized_zone_replacement(value: &super::ReplacementEffect) -> bool {
    value.proposal_kind == ProposalKind::ZoneMove
        && matches!(
            (value.predicate, value.priority),
            (
                Some(REGENERATION_DESTROY_PREDICATE),
                REGENERATION_REPLACEMENT_CLASS
            ) | (
                Some(DESTRUCTION_REMOVE_DAMAGE_PREDICATE),
                DESTRUCTION_REMOVE_DAMAGE_CLASS
            ) | (
                Some(super::LEAVES_BATTLEFIELD_EXILE_PREDICATE),
                super::LEAVES_BATTLEFIELD_EXILE_CLASS
            ) | (
                Some(super::DAMAGED_CREATURE_DIES_EXILE_PREDICATE),
                super::DIES_EXILE_REPLACEMENT_CLASS
            )
        )
}

fn event_proposal_kinds(event: &MagicEventKind) -> Vec<ProposalKind> {
    match event {
        MagicEventKind::DamageDealt(_) => vec![ProposalKind::Damage],
        MagicEventKind::CardsDrawn { .. } => vec![ProposalKind::Draw],
        MagicEventKind::ZoneChanged(batch) => zone_change_proposal_kinds(
            batch
                .transitions
                .iter()
                .map(|transition| &transition.reason),
        ),
        MagicEventKind::LifeChanged { .. } => vec![ProposalKind::LifeChange],
        MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. } => vec![ProposalKind::CounterChange],
        MagicEventKind::PermanentChanged { before, after, .. } if before.tapped != after.tapped => {
            vec![ProposalKind::TapState]
        }
        MagicEventKind::ObjectCreated { object, .. }
            if matches!(
                &object.representation,
                Representation::CardLike(card)
                    if matches!(&card.substrate, CardSubstrate::Token { .. })
            ) =>
        {
            vec![ProposalKind::CreateToken]
        }
        MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_) => Vec::new(),
    }
}

fn zone_change_proposal_kinds<'a>(
    reasons: impl IntoIterator<Item = &'a super::ZoneMoveReason>,
) -> Vec<ProposalKind> {
    let mut proposals = vec![ProposalKind::ZoneMove];
    if reasons
        .into_iter()
        .any(|reason| matches!(reason, super::ZoneMoveReason::Discard(_)))
    {
        proposals.push(ProposalKind::Discard);
    }
    proposals
}

#[cfg(test)]
pub(crate) fn assert_targeted_damage_interception() {
    attached_damage_redirection::tests::preflight_matches_damage_to_the_attached_object_for_either_target_kind();
    chosen_source_target::tests::preflight_matches_only_damage_from_the_chosen_source_to_the_target(
    );
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vizier_content_magic::ProgramId;
    use vizier_core::{DeterministicRng, EventSeq, MatchId, PlayerId};

    use super::*;
    use crate::state::{
        CauseRef, CommittedEvent, DamageState, DiscardCause, Duration, EffectState,
        EventProvenance, GameInt, ObjectReference, PermanentState, ReplacementClassId,
        ReplacementEffect, RuleTag, RulesSource, Timestamp, TypedValue, VisibilityScope,
        ZoneMoveReason, apply_committed_batch,
    };

    #[test]
    fn active_interceptions_are_typed_ordered_and_fail_closed() {
        let match_id = MatchId([7; 16]);
        let rng = DeterministicRng::new(match_id, [8; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        let game = state.root_game;
        for priority in [3, 1] {
            state
                .effects_mut()
                .insert_with(|id| EffectState {
                    id,
                    game,
                    flow: None,
                    source: RulesSource::Rule(RuleTag(1)),
                    controller: None,
                    created_at: Timestamp(1),
                    duration: Duration::Permanent,
                    program: ProgramId::from_index(1),
                    kind: EffectKind::Replacement(ReplacementEffect {
                        proposal_kind: ProposalKind::LifeChange,
                        predicate: None,
                        priority: ReplacementClassId(priority),
                        remaining: Some(GameInt::new(1)),
                    }),
                    captured: Vec::new(),
                })
                .expect("effect");
        }
        state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(1)),
                controller: None,
                created_at: Timestamp(1),
                duration: Duration::UntilEvent(EventSeq(0)),
                program: ProgramId::from_index(1),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::LifeChange,
                    predicate: None,
                    priority: ReplacementClassId(0),
                    remaining: Some(GameInt::new(1)),
                }),
                captured: Vec::new(),
            })
            .expect("expired effect");
        let event = MagicEventKind::LifeChanged {
            game,
            player: PlayerId(1),
            before: GameInt::new(20),
            after: GameInt::new(21),
        };

        let error = ensure_event_proposal_resolved(&state, &event, &BTreeSet::new())
            .expect_err("interception");
        let ProposalError::Unhandled { proposals, effects } = error else {
            panic!("expected unresolved interception");
        };
        assert_eq!(proposals, vec![ProposalKind::LifeChange]);
        assert_eq!(effects.len(), 2);
        assert_eq!(effects[0].priority, ReplacementClassId(1));

        let checked = ensure_event_proposal_resolved_checked(&state, &event, &BTreeSet::new())
            .expect_err("checked interception");
        assert!(matches!(checked, ProposalError::Unhandled { effects, .. } if effects.len() == 2));

        let consumed = effects.iter().map(|value| value.effect).collect();
        ensure_event_proposal_resolved(&state, &event, &consumed).expect("all consumed");
    }

    #[test]
    fn discard_and_tap_state_families_intercept_in_one_ordered_pipeline() {
        let (mut state, target) = state_with_permanent();
        let game = state.root_game;
        for (proposal, priority) in [
            (ProposalKind::ZoneMove, 3),
            (ProposalKind::Discard, 1),
            (ProposalKind::TapState, 2),
        ] {
            state
                .effects_mut()
                .insert_with(|id| EffectState {
                    id,
                    game,
                    flow: None,
                    source: RulesSource::Rule(RuleTag(2)),
                    controller: None,
                    created_at: Timestamp(1),
                    duration: Duration::Permanent,
                    program: ProgramId::from_index(1),
                    kind: EffectKind::Replacement(ReplacementEffect {
                        proposal_kind: proposal,
                        predicate: None,
                        priority: ReplacementClassId(priority),
                        remaining: Some(GameInt::new(1)),
                    }),
                    captured: Vec::new(),
                })
                .expect("effect");
        }

        let event = MagicEventKind::LifeChanged {
            game,
            player: PlayerId(1),
            before: GameInt::new(20),
            after: GameInt::new(19),
        };
        let error = ensure_proposal_families_resolved(
            &state,
            &event,
            vec![ProposalKind::ZoneMove, ProposalKind::Discard],
            &BTreeSet::new(),
            false,
        )
        .expect_err("discard interception");
        let ProposalError::Unhandled { proposals, effects } = error else {
            panic!("expected unresolved interception");
        };
        assert_eq!(
            proposals,
            vec![ProposalKind::ZoneMove, ProposalKind::Discard]
        );
        assert_eq!(
            effects
                .iter()
                .map(|value| value.proposal)
                .collect::<Vec<_>>(),
            vec![ProposalKind::Discard, ProposalKind::ZoneMove]
        );

        let before = PermanentState {
            base_controller: PlayerId(1),
            controlled_since: Timestamp(1),
            tapped: false,
            tap_state_epoch: Timestamp(1),
            phased_out: false,
            damage: DamageState {
                marked: GameInt::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: Timestamp(1),
            last_declared_attacker_turn: None,
        };
        let mut after = before.clone();
        after.set_tapped(true, Timestamp(2));
        let tap = MagicEventKind::PermanentChanged {
            object: target,
            before,
            after,
            tapped_by: None,
        };
        let error = ensure_event_proposal_resolved(&state, &tap, &BTreeSet::new())
            .expect_err("tap interception");
        let ProposalError::Unhandled { proposals, effects } = error else {
            panic!("expected unresolved interception");
        };
        assert_eq!(proposals, vec![ProposalKind::TapState]);
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0].proposal, ProposalKind::TapState);

        assert_eq!(
            zone_change_proposal_kinds(&[ZoneMoveReason::Discard(DiscardCause::Effect)]),
            vec![ProposalKind::ZoneMove, ProposalKind::Discard]
        );
    }

    #[test]
    fn effect_events_maintain_the_index_and_restore_rebuilds_it() {
        let match_id = MatchId([43; 16]);
        let rng = DeterministicRng::new(match_id, [44; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        let game = state.root_game;
        assert!(
            state
                .proposal_effect_candidates(game, ProposalKind::LifeChange)
                .is_empty()
        );
        let id = state.effects().next_ids(1).expect("next effect id")[0];
        let life = replacement_effect(id, game, ProposalKind::LifeChange);
        commit_effect_event(
            &mut state,
            MagicEventKind::EffectCreated(Box::new(life.clone())),
        );
        assert_eq!(
            state
                .proposal_effect_candidates(game, ProposalKind::LifeChange)
                .as_slice(),
            [id]
        );

        let tap = replacement_effect(id, game, ProposalKind::TapState);
        commit_effect_event(
            &mut state,
            MagicEventKind::EffectChanged {
                effect: id,
                before: Box::new(life),
                after: Box::new(tap.clone()),
            },
        );
        assert!(
            state
                .proposal_effect_candidates(game, ProposalKind::LifeChange)
                .is_empty()
        );
        assert_eq!(
            state
                .proposal_effect_candidates(game, ProposalKind::TapState)
                .as_slice(),
            [id]
        );

        crate::state::profile::begin_transition_counts();
        let restored = MagicState::from_serialization_record(state.serialization_record());
        assert_eq!(
            restored
                .proposal_effect_candidates(game, ProposalKind::TapState)
                .as_slice(),
            [id]
        );
        let restore_counts = crate::state::profile::finish_transition_counts();
        assert_eq!(restore_counts.proposal_index_builds, 1);
        assert_eq!(restore_counts.proposal_index_effects_scanned, 1);

        commit_effect_event(
            &mut state,
            MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(tap),
            },
        );
        assert!(
            state
                .proposal_effect_candidates(game, ProposalKind::TapState)
                .is_empty()
        );
    }

    #[test]
    fn untap_step_restriction_uses_index_but_does_not_intercept_explicit_untap() {
        let (mut state, target) = state_with_permanent();
        let game = state.root_game;
        state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(45)),
                controller: Some(PlayerId(1)),
                created_at: Timestamp(1),
                duration: Duration::Permanent,
                program: ProgramId::from_index(1),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::TapState,
                    predicate: Some(UNTAP_STEP_RESTRICTION_PREDICATE),
                    priority: super::super::UNTAP_STEP_RESTRICTION_CLASS,
                    remaining: None,
                }),
                captured: vec![TypedValue::Object(ObjectReference::Live(target))],
            })
            .expect("effect");

        assert!(untap_step_restricted(&state, target, PlayerId(1), true).expect("checked index"));
        assert!(
            !untap_step_restricted(&state, ObjectId::from_parts(5, 1), PlayerId(1), true)
                .expect("different target")
        );

        let before = PermanentState {
            base_controller: PlayerId(1),
            controlled_since: Timestamp(1),
            tapped: true,
            tap_state_epoch: Timestamp(1),
            phased_out: false,
            damage: DamageState {
                marked: GameInt::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: Timestamp(1),
            last_declared_attacker_turn: None,
        };
        let mut after = before.clone();
        after.set_tapped(false, Timestamp(2));
        let explicit_untap = MagicEventKind::PermanentChanged {
            object: target,
            before,
            after,
            tapped_by: None,
        };
        ensure_event_proposal_resolved_checked(&state, &explicit_untap, &BTreeSet::new())
            .expect("explicit untap is not intercepted");
    }

    fn state_with_permanent() -> (MagicState, ObjectId) {
        let pack = crate::CardPack::from_json_lines(
            r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)"}"#,
        ).expect("land definition");
        let land = pack
            .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
            .unwrap();
        let mut engine = crate::MagicEngine::new_with_opening_hands(
            MatchId([45; 16]),
            [46; 32],
            pack,
            [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
            1,
        )
        .expect("engine");
        let card = engine
            .state()
            .objects()
            .iter()
            .find_map(|(id, _)| (engine.object_owner(id) == Some(PlayerId(1))).then_some(id))
            .expect("land in hand");
        let outcome = engine.submit(
            crate::MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: vizier_core::ClientCommandId(1),
                actor: vizier_core::ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state().revision(),
                origin: crate::CommandOrigin::Player,
            },
            crate::MagicCommand::PlayLand { object: card },
        );
        assert!(
            matches!(outcome, crate::MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        let state = engine.serialization_record().state;
        let target = state
            .objects()
            .iter()
            .find_map(|(id, object)| {
                matches!(object.role, super::super::ObjectRole::Permanent(_)).then_some(id)
            })
            .expect("played land");
        (state, target)
    }

    fn replacement_effect(
        id: EffectId,
        game: super::super::GameInstanceId,
        proposal_kind: ProposalKind,
    ) -> EffectState {
        EffectState {
            id,
            game,
            flow: None,
            source: RulesSource::Rule(RuleTag(43)),
            controller: None,
            created_at: Timestamp(1),
            duration: Duration::Permanent,
            program: ProgramId::from_index(0),
            kind: EffectKind::Replacement(ReplacementEffect {
                proposal_kind,
                predicate: None,
                priority: ReplacementClassId(1),
                remaining: Some(GameInt::new(1)),
            }),
            captured: Vec::new(),
        }
    }

    fn commit_effect_event(state: &mut MagicState, kind: MagicEventKind) {
        let event = CommittedEvent {
            sequence: state.next_event,
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(43)),
                cause: CauseRef::Rule(RuleTag(43)),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind,
        };
        apply_committed_batch(state, &[event]).expect("effect event");
    }
}
