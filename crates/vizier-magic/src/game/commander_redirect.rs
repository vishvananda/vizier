//! CR 903.9b. A commander that a resolving object would put into its owner's
//! hand or library may go to the command zone instead. The owner answers
//! before anything of the finished plan is committed. The answers are object
//! group selections of the cursor, and the resolution is replayed with them.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use super::command::InitialPlan;
use super::in_flight::ObjectGroupSelection;
use super::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec,
    resume_resolution_object_group, suspend_object_group_choice,
};
use super::{
    EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{
    CardSubstrate, ComponentArrangement, ObjectReference, ObjectRole, ObjectState, RegionPlacement,
    ResolutionMutation, RulesSource, ZoneChangeRequest, ZoneDestination, ZoneKind,
    commander::is_commander,
};

pub(super) enum Redirect {
    Complete,
    Ask {
        subject: InFlightSubject,
        player: PlayerId,
        spec: ObjectGroupChoiceSpec,
    },
}

/// Whether a commander in the zone of this object gives a question. Without
/// `hidden`, the card must come from a public zone. Rule 903.9b reads "from
/// anywhere", but for a card that is in the command zone already, the answer
/// would leave the card where it is, so it gives no question.
fn asks_from_zone(engine: &MagicEngine, object: &ObjectState, hidden: bool) -> bool {
    engine
        .state
        .instances
        .get(object.game)
        .and_then(|instance| instance.regions.get(object.location.region))
        .is_some_and(|region| match region.kind {
            ZoneKind::Battlefield | ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Stack => true,
            ZoneKind::Library | ZoneKind::Hand | ZoneKind::Ante => hidden,
            ZoneKind::Command => false,
        })
}

/// Whether a question or an answer about these commanders names a card in a
/// hidden zone. Then only the owner sees it, because the move shows the card
/// to no other player (rule 400.2).
pub(super) fn names_hidden_card(engine: &MagicEngine, commanders: &[ObjectId]) -> bool {
    commanders.iter().any(|&commander| {
        !engine
            .state
            .objects()
            .get(commander)
            .is_some_and(|object| asks_from_zone(engine, object, false))
    })
}

/// The commander that this request would put into a hand or a library, if its
/// owner gets a question about it.
fn redirected(engine: &MagicEngine, request: &ZoneChangeRequest, hidden: bool) -> Option<ObjectId> {
    let ZoneDestination::Move { location, game, .. } = request.destination else {
        return None;
    };
    let kind = engine
        .state
        .instances
        .get(game)?
        .regions
        .get(location.region)?
        .kind;
    if !matches!(kind, ZoneKind::Hand | ZoneKind::Library) {
        return None;
    }
    let object = engine.state.objects().get(request.object)?;
    (asks_from_zone(engine, object, hidden)
        && object.location.region != location.region
        && is_commander(&engine.state, object)
        && single_card(object))
    .then_some(request.object)
}

/// Rule 903.9c sends the other components of a merged or melded commander to
/// the zone that the effect named. The plan moves such an object as one, so it
/// gets no question.
fn single_card(object: &ObjectState) -> bool {
    object.representation.card_like().is_some_and(|card| {
        if let CardSubstrate::Components { arrangement, .. } = &card.substrate {
            matches!(arrangement, ComponentArrangement::Single { .. })
        } else {
            false
        }
    })
}

/// What the owners of the commanders in one plan have said.
struct Answers {
    /// The next owner who has not answered, in turn order (rule 101.4).
    ask: Option<(PlayerId, ObjectGroupChoiceSpec)>,
    /// The commanders that go to the command zone instead.
    accepted: Vec<ObjectId>,
}

/// Whether an owner has answered about each of these commanders. The ones that
/// they accepted can be gone from the plan already.
fn answers_for(selection: &ObjectGroupSelection, candidates: &[ObjectId]) -> bool {
    selection.choice.kind == ObjectGroupChoiceKind::CommanderReturn
        && candidates
            .iter()
            .all(|candidate| selection.choice.candidates.contains(candidate))
}

/// One pass over the move requests of the plan. A plan that moves no
/// commander into a hand or a library gives no answers.
fn answers(
    engine: &MagicEngine,
    mutations: &[ResolutionMutation],
    hidden: bool,
) -> Result<Option<Answers>, EngineFault> {
    let mut owners = BTreeMap::<PlayerId, Vec<ObjectId>>::new();
    for mutation in mutations {
        let ResolutionMutation::ZoneChanges(requests) = mutation else {
            continue;
        };
        for request in requests {
            if let Some(object) = redirected(engine, request, hidden)
                && let Some(owner) = engine.rules_query().owner(object)
            {
                let objects = owners.entry(owner).or_default();
                if !objects.contains(&object) {
                    objects.push(object);
                }
            }
        }
    }
    if owners.is_empty() {
        return Ok(None);
    }
    let mut accepted = Vec::new();
    for player in engine.rules_query().players_in_apnap_order_iter() {
        let Some(candidates) = owners.remove(&player) else {
            continue;
        };
        let spec = ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::CommanderReturn,
            minimum: 0,
            maximum: u32::try_from(candidates.len())
                .map_err(|_| EngineFault::InvalidResolutionEffect)?,
            ordered: false,
            candidates,
        };
        let answer = engine
            .in_flight
            .as_ref()
            .into_iter()
            .flat_map(|cursor| &cursor.object_group_selections)
            .find(|selection| answers_for(selection, &spec.candidates));
        let Some(answer) = answer else {
            return Ok(Some(Answers {
                ask: Some((player, spec)),
                accepted,
            }));
        };
        accepted.extend_from_slice(&answer.objects);
    }
    Ok(Some(Answers {
        ask: None,
        accepted,
    }))
}

/// Move the accepted commanders to the command zone instead (rule 903.9b).
fn redirect(
    engine: &MagicEngine,
    mutations: &mut [ResolutionMutation],
    accepted: &[ObjectId],
) -> Result<(), EngineFault> {
    if accepted.is_empty() {
        return Ok(());
    }
    let context = engine
        .state
        .active_flow_context()
        .map_err(|_| EngineFault::InvalidResolutionEffect)?;
    let command = context
        .location(ZoneKind::Command, None)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let game = engine.state.active_game_id();
    for mutation in mutations {
        let ResolutionMutation::ZoneChanges(requests) = mutation else {
            continue;
        };
        for request in requests {
            if accepted.contains(&request.object) {
                let mut moved = ZoneChangeRequest::move_to(
                    request.object,
                    game,
                    command,
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                );
                moved.reason = request.reason;
                *request = moved;
            }
        }
    }
    Ok(())
}

/// The next question before one step of a resolution moves its cards.
pub(super) fn unanswered(
    engine: &MagicEngine,
    mutations: &[ResolutionMutation],
) -> Result<Option<(PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    Ok(answers(engine, mutations, true)?.and_then(|answers| answers.ask))
}

/// Give the step of a resolution the moves that its answers say.
pub(super) fn redirect_answered(
    engine: &MagicEngine,
    mutations: &mut [ResolutionMutation],
) -> Result<(), EngineFault> {
    if engine
        .in_flight
        .as_ref()
        .is_some_and(super::resolution_evaluation::commander::active)
        && let Some(answers) = answers(engine, mutations, true)?
    {
        redirect(engine, mutations, &answers.accepted)?;
    }
    Ok(())
}

/// Ask the next owner who has not answered, or rewrite the accepted moves.
/// One pass over the move requests of the plan.
pub(super) fn plan(
    engine: &MagicEngine,
    source: &RulesSource,
    initial: &mut InitialPlan,
) -> Result<Redirect, EngineFault> {
    let &RulesSource::Object(ObjectReference::Live(resolving)) = source else {
        return Ok(Redirect::Complete);
    };
    let subject = match engine
        .state
        .objects()
        .get(resolving)
        .map(|object| &object.role)
    {
        Some(ObjectRole::Spell(_)) => InFlightSubject::ResolutionSpell(resolving),
        Some(ObjectRole::StackAbility(_)) => InFlightSubject::ResolutionAbility(resolving),
        Some(
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. },
        )
        | None => return Ok(Redirect::Complete),
    };
    // A resolution by instructions asks before each move that it reaches. A
    // plan that is made at once can name a hidden card that an answer of this
    // resolution chose, as a search does. That answer is not kept here, so
    // there is no question about a card in a hidden zone.
    Ok(match answers(engine, &initial.mutations, false)? {
        Some(Answers {
            ask: Some((player, spec)),
            ..
        }) => Redirect::Ask {
            subject,
            player,
            spec,
        },
        Some(Answers {
            ask: None,
            accepted,
        }) => {
            redirect(engine, &mut initial.mutations, &accepted)?;
            Redirect::Complete
        }
        None => Redirect::Complete,
    })
}

/// The work that a resolution may do before it yields. The replay after an
/// owner's answer runs at once: the answers stay on the cursor, and a yield
/// ends it. That work was done once before the question. A question before one
/// instruction does not replay the resolution.
pub(super) fn evaluation_credit(engine: &MagicEngine) -> u64 {
    if pending_choice(engine).is_some()
        && engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.evaluation.is_none())
    {
        u64::MAX
    } else {
        u64::from(engine.work_budget)
    }
}

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    suspend_object_group_choice(engine, meta, player, subject, spec)
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    pending_choice(engine)?;
    engine.in_flight.take()
}

/// The resolving object whose question a departure interrupts, with the
/// command that resolves it.
pub(super) fn interrupted(engine: &MagicEngine) -> Option<Interrupted> {
    pending_choice(engine)?;
    let cursor = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.evaluation.is_none())?;
    Some(Interrupted {
        meta: cursor.meta,
        object: cursor.subject.object(),
        paid: None,
    })
}

/// A resolving object whose question a departure interrupts.
pub(super) struct Interrupted {
    pub(super) meta: MagicCommandMeta,
    pub(super) object: ObjectId,
    /// The payment that was chosen before the question.
    pub(super) paid: Option<ObjectGroupSelection>,
}

/// Nothing of the plan is committed, so the object resolves again after the
/// departure, unless it left with the player.
pub(super) fn resolve_again(
    engine: &mut MagicEngine,
    Interrupted {
        mut meta,
        object,
        paid,
    }: Interrupted,
    departure: MagicOutcome,
) -> MagicOutcome {
    if engine
        .rules_query()
        .resolution_reference(object)
        .is_none_or(|reference| reference != ObjectReference::Live(object))
    {
        return departure;
    }
    let original = meta;
    meta.base_revision = engine.state.revision;
    // What was accepted or paid before the question is not asked again.
    let outcome = super::life_replacement::answered_again(engine, meta, object, paid)
        .unwrap_or_else(|| engine.resolve_top(meta, object));
    if let Some(stored) = engine
        .idempotency
        .get_mut(&(original.actor, original.command_id))
    {
        stored.outcome = outcome.clone();
        stored.meta.base_revision = meta.base_revision;
    }
    if outcome.refused() {
        return outcome;
    }
    departure
}

/// The owners who have answered, one for each earlier selection.
pub(super) fn answered_players(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<Vec<PlayerId>> {
    cursor
        .object_group_selections
        .iter()
        .map(|selection| {
            engine
                .rules_query()
                .owner(*selection.choice.candidates.first()?)
        })
        .collect()
}

/// The waiting question of a resolving object.
pub(super) fn pending_choice(engine: &MagicEngine) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return None;
    };
    if *kind != ObjectGroupChoiceKind::CommanderReturn
        || !matches!(
            cursor.subject,
            InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
        )
        || !candidates.iter().all(|&object| {
            engine
                .state
                .objects()
                .get(object)
                .is_some_and(|object| is_commander(&engine.state, object))
                && engine.rules_query().owner(object) == Some(cursor.decision_player)
        })
    {
        return None;
    }
    Some((
        cursor.decision_player,
        ObjectGroupChoiceSpec {
            source: *source,
            kind: *kind,
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.clone(),
        },
    ))
}

fn current_choice(
    engine: &MagicEngine,
    _object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    pending_choice(engine)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    resume_resolution_object_group(engine, meta, command, current_choice)
}
