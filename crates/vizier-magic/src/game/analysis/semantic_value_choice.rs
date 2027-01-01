//! Chooser-visible scalar decision with a recoverable production prefix.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, SemanticHiddenCardSlot, SemanticObjectReference, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::resolution_each_player_ante;
use crate::game::resolution_evaluation::ResolutionRecord;
use crate::state::{
    DamageOutcome, DamageRecipientOutcome, DecisionValue, EvaluationRequest, EvaluationValue,
    LastKnownId, ObjectReference, ObjectRole, TargetRef, TeamId, ZoneKind,
};
use crate::{CommandOrigin, MagicEngine};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingValueChoice {
    pub subject: SemanticValueChoiceSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub candidates: Vec<DecisionValue>,
    pub prior: Vec<DecisionValue>,
    /// Earlier life/counter/tap proposals are already committed in this graph.
    /// Rebuild their evaluator values without staging the proposals again.
    pub committed_prefix: bool,
    /// Earlier public query results whose current-state answers have changed.
    pub historical_queries: Vec<SemanticScalarQueryObservation>,
    /// Current iteration in a proven independent public-player loop. Earlier
    /// library selections and committed proposals are never replayed.
    pub player_iteration: Option<SemanticScalarPlayerIteration>,
    pub time_travel: Option<SemanticTimeTravelProgress>,
    pub counter_adjustments: Option<SemanticCounterAdjustmentProgress>,
    /// Settled wins for the chooser's current heads-or-tails offer.
    /// Replay requires the matching independently admitted history receipt.
    pub called_coin_wins: Option<u64>,
    /// The pair that a choice of counters asks for, and its earlier numbers.
    pub counter_choice: Option<SemanticCounterChoiceProgress>,
}

/// Where a resolution waits, and the earlier answers and objects that it
/// still needs. Each answer of one value was public when its player made it
/// (rule 608.2d).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticResolutionProgress {
    /// The number of the waiting instruction in
    /// [`vizier_rules::choice_prefix::waiting_positions`].
    pub wait: u32,
    /// The place in turn order of the player whose visit waits, if a loop
    /// over players holds the instruction.
    pub visit: Option<u32>,
    pub answers: Vec<DecisionValue>,
    /// The objects of each earlier object choice. An object that the viewer
    /// may not see is only counted.
    pub selections: Vec<Vec<Option<SemanticObjectReference>>>,
    /// The values that the state after the earlier effects no longer gives,
    /// in the order that the verified program names them. The viewer may see
    /// every object in them.
    pub values: Vec<SemanticRecordedValue<SemanticObjectReference>>,
}

/// One value of a register or capture that the record of a pause keeps. Its
/// objects are exact references of the type `R`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticRecordedValue<R> {
    /// A capture that no completed instruction wrote.
    Absent,
    Bool(bool),
    Integer(i64),
    Player(PlayerId),
    Players(Vec<PlayerId>),
    Object(R),
    Objects(Vec<R>),
    /// A target that an instruction validated or read (rule 608.2b).
    Target(SemanticRecordedTarget<R>),
    Targets(Vec<SemanticRecordedTarget<R>>),
    /// What a completed damage instruction dealt (rules 120.9 and 120.10).
    Damage(SemanticRecordedDamage<R>),
}

/// The identity of the object that a retained record is about.
pub(in crate::game) type Retained<'a> = dyn Fn(LastKnownId) -> Option<ObjectId> + 'a;

/// A target that a resolution holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticRecordedTarget<R> {
    Object(R),
    Player(PlayerId),
    Team(TeamId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRecordedDamage<R> {
    pub total: i64,
    pub recipients: Vec<SemanticRecordedRecipient<R>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRecordedRecipient<R> {
    pub target: SemanticRecordedTarget<R>,
    pub amount: i64,
    pub bound: i64,
    pub excess: i64,
}

impl<R> SemanticRecordedTarget<R> {
    fn try_map<S, E>(
        &self,
        object: &mut impl FnMut(&R) -> Result<S, E>,
    ) -> Result<SemanticRecordedTarget<S>, E> {
        Ok(match self {
            Self::Object(value) => SemanticRecordedTarget::Object(object(value)?),
            Self::Player(player) => SemanticRecordedTarget::Player(*player),
            Self::Team(team) => SemanticRecordedTarget::Team(*team),
        })
    }
}

impl SemanticRecordedTarget<ObjectReference> {
    fn from_target(target: &TargetRef) -> Self {
        match target {
            TargetRef::Object(object) => Self::Object(ObjectReference::Live(*object)),
            TargetRef::Player(player) => Self::Player(*player),
            TargetRef::Team(team) => Self::Team(*team),
        }
    }

    /// A target keeps the identity that it was read with. A rebuild from a
    /// graph names an object that left by its retained information, which
    /// `retained` turns back into that identity.
    fn into_target(self, retained: &Retained<'_>) -> Option<TargetRef> {
        match self {
            Self::Object(ObjectReference::Live(object)) => Some(TargetRef::Object(object)),
            Self::Object(ObjectReference::LastKnown(id)) => retained(id).map(TargetRef::Object),
            Self::Player(player) => Some(TargetRef::Player(player)),
            Self::Team(team) => Some(TargetRef::Team(team)),
        }
    }
}

impl<R> SemanticRecordedValue<R> {
    /// The same value with each object mapped.
    fn try_map<S, E>(
        &self,
        mut object: impl FnMut(&R) -> Result<S, E>,
    ) -> Result<SemanticRecordedValue<S>, E> {
        Ok(match self {
            Self::Absent => SemanticRecordedValue::Absent,
            Self::Bool(value) => SemanticRecordedValue::Bool(*value),
            Self::Integer(value) => SemanticRecordedValue::Integer(*value),
            Self::Player(player) => SemanticRecordedValue::Player(*player),
            Self::Players(players) => SemanticRecordedValue::Players(players.clone()),
            Self::Object(value) => SemanticRecordedValue::Object(object(value)?),
            Self::Objects(values) => {
                SemanticRecordedValue::Objects(values.iter().map(object).collect::<Result<_, E>>()?)
            }
            Self::Target(target) => SemanticRecordedValue::Target(target.try_map(&mut object)?),
            Self::Targets(targets) => SemanticRecordedValue::Targets(
                targets
                    .iter()
                    .map(|target| target.try_map(&mut object))
                    .collect::<Result<_, E>>()?,
            ),
            Self::Damage(damage) => SemanticRecordedValue::Damage(SemanticRecordedDamage {
                total: damage.total,
                recipients: damage
                    .recipients
                    .iter()
                    .map(|recipient| {
                        Ok(SemanticRecordedRecipient {
                            target: recipient.target.try_map(&mut object)?,
                            amount: recipient.amount,
                            bound: recipient.bound,
                            excess: recipient.excess,
                        })
                    })
                    .collect::<Result<_, E>>()?,
            }),
        })
    }
}

impl SemanticRecordedValue<ObjectReference> {
    /// The record of an evaluated value. The result is `None` for a value
    /// that the shared rule never keeps.
    pub(in crate::game) fn from_evaluation(value: &EvaluationValue) -> Option<Self> {
        match value {
            EvaluationValue::Bool(value) => Some(Self::Bool(*value)),
            EvaluationValue::Int(value) => Some(Self::Integer(*value)),
            EvaluationValue::Player(player) => Some(Self::Player(*player)),
            EvaluationValue::PlayerSet(players) => Some(Self::Players(players.clone())),
            EvaluationValue::Object(object) => Some(Self::Object(object.clone())),
            EvaluationValue::ObjectSet(objects) => (objects.len()
                <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            .then(|| Self::Objects(objects.clone())),
            EvaluationValue::Target(target) => Some(Self::Target(
                SemanticRecordedTarget::from_target(target),
            )),
            EvaluationValue::TargetSet(targets) => (targets.len()
                <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            .then(|| {
                Self::Targets(
                    targets
                        .iter()
                        .map(SemanticRecordedTarget::from_target)
                        .collect(),
                )
            }),
            EvaluationValue::ResolvedDamage(damage) => (damage.recipients.len()
                <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            .then(|| {
                Self::Damage(SemanticRecordedDamage {
                    total: damage.total,
                    recipients: damage
                        .recipients
                        .iter()
                        .map(|recipient| SemanticRecordedRecipient {
                            target: SemanticRecordedTarget::from_target(&recipient.target),
                            amount: recipient.amount,
                            bound: recipient.bound,
                            excess: recipient.excess,
                        })
                        .collect(),
                })
            }),
            EvaluationValue::CardName(_)
            | EvaluationValue::Color(_)
            | EvaluationValue::BasicLandType(_)
            | EvaluationValue::DecisionOptions(_)
            | EvaluationValue::CounterKindOptions(_)
            | EvaluationValue::CounterKind(_)
            | EvaluationValue::PendingChoice(_)
            | EvaluationValue::Ability(_)
            | EvaluationValue::Region(_)
            | EvaluationValue::TokenDefinition(_)
            | EvaluationValue::Duration(_)
            | EvaluationValue::ScheduleBoundary(_)
            | EvaluationValue::EntryValueDomain(_)
            | EvaluationValue::VoteDomain(_)
            | EvaluationValue::CapturedRule(_)
            | EvaluationValue::CombatMembership(_)
            | EvaluationValue::Subtype(_)
            | EvaluationValue::CreatureTypes(_)
            | EvaluationValue::PlayerColors(_)
            | EvaluationValue::CreatureType(_)
            // A pause never stands inside the damage that fills a result.
            | EvaluationValue::DamageResult(_) => None,
        }
    }

    /// Whether a register of this type can take the value.
    pub(in crate::game) fn has_type(&self, value_type: vizier_rules::ValueType) -> bool {
        use vizier_rules::ValueType;
        match self {
            Self::Absent => false,
            Self::Bool(_) => value_type == ValueType::Bool,
            Self::Integer(_) => value_type == ValueType::Int,
            Self::Player(_) => value_type == ValueType::Player,
            Self::Players(_) => value_type == ValueType::PlayerSet,
            Self::Object(_) => value_type == ValueType::Object,
            Self::Objects(_) => value_type == ValueType::ObjectSet,
            Self::Target(_) => value_type == ValueType::Target,
            Self::Targets(_) => value_type == ValueType::TargetSet,
            Self::Damage(_) => value_type == ValueType::DamageResult,
        }
    }

    pub(in crate::game) fn into_evaluation(
        self,
        retained: &Retained<'_>,
    ) -> Option<EvaluationValue> {
        match self {
            Self::Absent => None,
            Self::Bool(value) => Some(EvaluationValue::Bool(value)),
            Self::Integer(value) => Some(EvaluationValue::Int(value)),
            Self::Player(player) => Some(EvaluationValue::Player(player)),
            Self::Players(players) => Some(EvaluationValue::PlayerSet(players)),
            Self::Object(object) => Some(EvaluationValue::Object(object)),
            Self::Objects(objects) => Some(EvaluationValue::ObjectSet(objects)),
            Self::Target(target) => target.into_target(retained).map(EvaluationValue::Target),
            Self::Targets(targets) => targets
                .into_iter()
                .map(|target| target.into_target(retained))
                .collect::<Option<_>>()
                .map(EvaluationValue::TargetSet),
            Self::Damage(damage) => Some(EvaluationValue::ResolvedDamage(DamageOutcome {
                total: damage.total,
                recipients: damage
                    .recipients
                    .into_iter()
                    .map(|recipient| {
                        Some(DamageRecipientOutcome {
                            target: recipient.target.into_target(retained)?,
                            amount: recipient.amount,
                            bound: recipient.bound,
                            excess: recipient.excess,
                        })
                    })
                    .collect::<Option<_>>()?,
            })),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCounterAdjustmentProgress {
    pub current_kind: crate::state::CounterKindId,
    pub add: Vec<bool>,
}

/// Counters are public, so each number is as public as the answer that gave
/// it. The holder and the kind are those of the current question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCounterChoiceProgress {
    pub holder: AnalysisHandle,
    pub current_kind: crate::state::CounterKindId,
    /// The holder of a pick is its place among the permanents that still hold
    /// counters for the choice.
    pub picks: Vec<crate::state::CounterNumberPick>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticTimeTravelProgress {
    pub repetition: u16,
    pub prior: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticScalarPlayerIteration {
    pub players: Vec<PlayerId>,
    pub index: u32,
}

/// One public scalar query at a pinned, linear program instruction. The query
/// kind comes from the verified program, not from an untrusted opcode on wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticScalarQueryObservation {
    pub instruction: u32,
    pub player: PlayerId,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticValueChoiceSubject {
    Spell(AnalysisHandle),
    Ability(AnalysisHandle),
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingValueChoice>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ValueChoice { candidates } = &cursor.stage else {
        return Ok(None);
    };
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Ok(None);
    };
    let observer = engine.decision_authority(cursor.decision_player) != Some(context.view.viewer);
    if observer
        && !cursor.evaluation.as_ref().is_some_and(|evaluation| {
            crate::game::resolution_evaluation::creature_types::public_visit(engine, evaluation)
        })
        || crate::game::resolution_evaluation::public_library_piles::current(engine).is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || candidates.is_empty()
        || candidates.len() > usize::from(u16::MAX)
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let handle = match context.bound_object(object) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let subject = match engine.state.objects().get(object).map(|row| &row.role) {
        Some(ObjectRole::Spell(_)) => SemanticValueChoiceSubject::Spell(handle),
        Some(ObjectRole::StackAbility(_)) => SemanticValueChoiceSubject::Ability(handle),
        Some(
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. },
        )
        | None => return Ok(None),
    };
    if matches!(subject, SemanticValueChoiceSubject::Spell(_))
        && resolution_each_player_ante::is_resolving(engine, object)
        && let Some(progress) =
            resolution_each_player_ante::progress(engine, object, cursor.decision_player)
    {
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: Some(progress),
            time_travel: None,
            counter_adjustments: None,
            called_coin_wins: None,
            counter_choice: None,
        }));
    }
    let Some(evaluation) = cursor.evaluation.as_ref() else {
        return Ok(None);
    };
    if let Some(EvaluationRequest::AdjustExistingCounters(request)) = evaluation.requests.front()
        && evaluation.requests.len() == 1
        && matches!(subject, SemanticValueChoiceSubject::Ability(_))
        && let Some(current_kind) = request.current_kind
    {
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: None,
            time_travel: None,
            counter_adjustments: Some(SemanticCounterAdjustmentProgress {
                current_kind,
                add: request.add.clone(),
            }),
            called_coin_wins: None,
            counter_choice: None,
        }));
    }
    if evaluation.requests.len() == 1
        && let Some((request, question)) =
            crate::game::resolution_evaluation::counter_choice::current(engine, evaluation)
    {
        let holder = match context.bound_object(question.holder) {
            Ok(holder) => holder,
            Err(SimulationError::IncompleteKnowledge) => return Ok(None),
            Err(error) => return Err(error),
        };
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: None,
            time_travel: None,
            counter_adjustments: None,
            called_coin_wins: None,
            counter_choice: Some(SemanticCounterChoiceProgress {
                holder,
                current_kind: question.kind,
                picks: request.picks,
            }),
        }));
    }
    if let Some(request) = crate::game::resolution_evaluation::called_coins::current(cursor) {
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: None,
            time_travel: None,
            counter_adjustments: None,
            called_coin_wins: Some(request.wins),
            counter_choice: None,
        }));
    }
    let Some(EvaluationRequest::ValueChoice(request)) = evaluation.requests.front() else {
        return Ok(None);
    };
    if evaluation.requests.len() != 1
        || request.player != cursor.decision_player
        || candidates
            .iter()
            .any(|candidate| !candidate.is_in(request.domain))
    {
        return Ok(None);
    }
    let time_travel = crate::game::resolution_evaluation::recover_time_travel_prefix(
        engine,
        object,
        cursor.decision_player,
        evaluation,
    )
    .ok();
    let (prior, committed_prefix, historical_queries) = if time_travel.is_some() {
        (Vec::new(), false, Vec::new())
    } else if let Some(linear) = linear_prefix(engine, object, cursor.decision_player, evaluation) {
        linear
    } else if crate::game::resolution_evaluation::rebuild_staged_value(
        engine,
        object,
        cursor.decision_player,
    )
    .is_ok_and(|rebuilt| {
        crate::game::resolution_evaluation::same_pending(engine, &rebuilt, evaluation)
    }) {
        (Vec::new(), true, Vec::new())
    } else {
        return Ok(None);
    };
    Ok(Some(SemanticPendingValueChoice {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates: candidates.clone(),
        prior,
        committed_prefix,
        historical_queries,
        player_iteration: None,
        time_travel,
        counter_adjustments: None,
        called_coin_wins: None,
        counter_choice: None,
    }))
}

/// The earlier answers and queries of a pause that a rebuild reaches by
/// evaluating every earlier instruction again.
type LinearPrefix = (
    Vec<DecisionValue>,
    bool,
    Vec<SemanticScalarQueryObservation>,
);

fn linear_prefix(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    chooser: PlayerId,
    evaluation: &crate::state::ProgramEvaluation,
) -> Option<LinearPrefix> {
    let (prior, committed) = super::evaluation_prefix::scalar_prefix(engine, evaluation, chooser)?;
    if !committed {
        return Some((prior, false, Vec::new()));
    }
    // Compare the entire continuation, including captures and invalid
    // values. Keep the effect-free export path out of this extra traversal.
    let (rebuilt, true, historical_queries) =
        crate::game::resolution_evaluation::recover_scalar_prefix(
            engine, object, chooser, &prior, evaluation,
        )
        .ok()?
    else {
        return None;
    };
    crate::game::resolution_evaluation::same_read(engine, &rebuilt, evaluation).then_some((
        prior,
        true,
        historical_queries,
    ))
}

/// The record of a pause that holds objects the viewer may not see, such as
/// the cards that an earlier player of a loop found. It is in no view. A root
/// takes it from its hypothesis, which places each such object in a sampled
/// hidden zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticConcealedProgress {
    pub wait: u32,
    pub visit: Option<u32>,
    pub answers: Vec<DecisionValue>,
    pub selections: Vec<Vec<SemanticConcealedReference>>,
    pub values: Vec<SemanticRecordedValue<SemanticConcealedReference>>,
}

impl SemanticConcealedProgress {
    /// The objects that an earlier answer chose and that the graph names.
    pub(super) fn chosen_seen(&self) -> impl Iterator<Item = AnalysisHandle> + '_ {
        self.selections
            .iter()
            .flatten()
            .filter_map(|reference| match reference {
                SemanticConcealedReference::Seen(SemanticObjectReference::Present(handle)) => {
                    Some(*handle)
                }
                SemanticConcealedReference::Seen(SemanticObjectReference::Snapshot(_))
                | SemanticConcealedReference::Hidden(_) => None,
            })
    }
}

/// An object of a concealed record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticConcealedReference {
    Seen(SemanticObjectReference),
    Hidden(SemanticHiddenCardSlot),
}

/// What the viewer's graph holds of the pause, and the whole record when the
/// graph cannot hold all of it.
pub(super) type ExportedProgress = (
    Option<SemanticResolutionProgress>,
    Option<SemanticConcealedProgress>,
);

/// The progress of the one pause in the references of the viewer's graph. An
/// object choice that the viewer may not see leaves only its count.
pub(super) fn export_progress(
    engine: &MagicEngine,
    closure: &mut super::Closure<'_>,
) -> Result<ExportedProgress, SimulationError> {
    let Some(record) = resolution_progress(engine) else {
        return Ok((None, None));
    };
    // The guess concerns an unannounced selection. Even if all card faces
    // are known, identifying which one was picked would answer it.
    let private_pick = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .filter(|_| !record.selections.is_empty())
        .map(|evaluation| crate::game::resolution_evaluation::guess::question(engine, evaluation))
        .transpose()
        .map_err(|_| SimulationError::InvalidObservation)?
        .flatten()
        .is_some_and(|question| question.conceals_selection());
    let selections: Vec<Vec<Option<SemanticObjectReference>>> = record
        .selections
        .iter()
        .map(|objects| {
            objects
                .iter()
                .map(|object| match closure.reference(object) {
                    Ok(_) if private_pick => Ok(None),
                    Ok(reference) => Ok(Some(reference)),
                    Err(SimulationError::IncompleteKnowledge) => Ok(None),
                    Err(error) => Err(error),
                })
                .collect::<Result<_, _>>()
        })
        .collect::<Result<_, _>>()?;
    // The size of a hidden set can tell what a hidden zone holds. A record
    // with an object that the viewer may not see is therefore not shown.
    let values = match record
        .values
        .iter()
        .map(|value| value.try_map(|object| closure.reference(object)))
        .collect::<Result<_, _>>()
    {
        Ok(values) => values,
        Err(SimulationError::IncompleteKnowledge) => {
            return Ok((None, conceal(engine, closure, &record)?));
        }
        Err(error) => return Err(error),
    };
    let complete = selections
        .iter()
        .all(|objects| objects.iter().all(Option::is_some));
    let concealed = if complete {
        None
    } else {
        conceal(engine, closure, &record)?
    };
    Ok((
        Some(SemanticResolutionProgress {
            wait: record.wait,
            visit: record.visit,
            answers: record.answers,
            selections,
            values,
        }),
        concealed,
    ))
}

/// The whole record, with each object that the viewer may not see named by its
/// place in a hidden zone. `None` is an object with no such name. Only a live
/// object gets one, because a departed object would add a row to the graph.
fn conceal(
    engine: &MagicEngine,
    closure: &super::Closure<'_>,
    record: &ResolutionRecord,
) -> Result<Option<SemanticConcealedProgress>, SimulationError> {
    let mut object = |object: &ObjectReference| {
        let ObjectReference::Live(object) = object else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        match closure.live(*object) {
            Ok(reference) => Ok(SemanticConcealedReference::Seen(reference)),
            Err(SimulationError::IncompleteKnowledge) => {
                hidden_slot(engine, *object).map(SemanticConcealedReference::Hidden)
            }
            Err(error) => Err(error),
        }
    };
    let concealed = record
        .selections
        .iter()
        .map(|objects| objects.iter().map(&mut object).collect())
        .collect::<Result<Vec<Vec<_>>, _>>()
        .and_then(|selections| {
            Ok(SemanticConcealedProgress {
                wait: record.wait,
                visit: record.visit,
                answers: record.answers.clone(),
                selections,
                values: record
                    .values
                    .iter()
                    .map(|value| value.try_map(&mut object))
                    .collect::<Result<_, _>>()?,
            })
        });
    match concealed {
        Ok(concealed) => Ok(Some(concealed)),
        Err(SimulationError::IncompleteKnowledge) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The place of a card in a library, counted from the top, or in a hand.
fn hidden_slot(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<SemanticHiddenCardSlot, SimulationError> {
    for owner in engine.players() {
        for zone in [ZoneKind::Library, ZoneKind::Hand] {
            let cards = engine.objects_in(engine.location(zone, Some(owner)));
            let Some(position) = cards.iter().position(|card| *card == object) else {
                continue;
            };
            let index = match zone {
                ZoneKind::Library => cards.len() - 1 - position,
                ZoneKind::Hand => crate::game::analysis::semantic_hidden_hand::cards(engine, owner)
                    .position(|card| card == object)
                    .ok_or(SimulationError::IncompleteKnowledge)?,
                ZoneKind::Graveyard
                | ZoneKind::Battlefield
                | ZoneKind::Stack
                | ZoneKind::Exile
                | ZoneKind::Command
                | ZoneKind::Ante => {
                    return Err(SimulationError::IncompleteKnowledge);
                }
            };
            return Ok(SemanticHiddenCardSlot {
                owner,
                zone,
                index: u32::try_from(index).map_err(|_| SimulationError::WorkBudget)?,
            });
        }
    }
    Err(SimulationError::IncompleteKnowledge)
}

/// The record that a root takes from its hypothesis.
pub(super) fn import_concealed(
    progress: &SemanticConcealedProgress,
    mut object: impl FnMut(SemanticConcealedReference) -> Result<ObjectReference, SimulationError>,
) -> Result<ResolutionRecord, SimulationError> {
    Ok(ResolutionRecord {
        wait: progress.wait,
        visit: progress.visit,
        answers: progress.answers.clone(),
        selections: progress
            .selections
            .iter()
            .map(|objects| objects.iter().map(|reference| object(*reference)).collect())
            .collect::<Result<_, _>>()?,
        values: progress
            .values
            .iter()
            .map(|value| value.try_map(|reference| object(*reference)))
            .collect::<Result<_, _>>()?,
    })
}

impl SemanticResolutionProgress {
    /// The objects that an earlier answer chose and that the viewer can name
    /// where they are now.
    pub(super) fn chosen_present(&self) -> impl Iterator<Item = AnalysisHandle> + '_ {
        self.selections
            .iter()
            .flatten()
            .filter_map(|reference| match reference {
                Some(SemanticObjectReference::Present(handle)) => Some(*handle),
                Some(SemanticObjectReference::Snapshot(_)) | None => None,
            })
    }
}

/// The record that a root takes from the graph. A choice that the graph only
/// counts cannot be rebuilt from it.
pub(super) fn import_progress(
    progress: &SemanticResolutionProgress,
    mut object: impl FnMut(SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
) -> Result<ResolutionRecord, SimulationError> {
    let selections = progress
        .selections
        .iter()
        .map(|objects| {
            objects
                .iter()
                .map(|reference| object(reference.ok_or(SimulationError::IncompleteKnowledge)?))
                .collect::<Result<_, _>>()
        })
        .collect::<Result<_, _>>()?;
    let values = progress
        .values
        .iter()
        .map(|value| value.try_map(|reference| object(*reference)))
        .collect::<Result<_, _>>()?;
    Ok(ResolutionRecord {
        wait: progress.wait,
        visit: progress.visit,
        answers: progress.answers.clone(),
        selections,
        values,
    })
}

/// Add the progress of the one pause that the graph holds.
pub(super) fn record_progress(
    graph: &mut super::SemanticReferenceGraph,
    progress: Option<SemanticResolutionProgress>,
) {
    if graph.pending_continuation_count() == 1 {
        graph.resolution_progress = progress;
    }
}

/// The recorded progress of the pause, unless a linear prefix of one value
/// choice rebuilds it.
pub(in crate::game) fn resolution_progress(engine: &MagicEngine) -> Option<ResolutionRecord> {
    let progress = crate::game::resolution_evaluation::resolution_progress(engine)?;
    let cursor = engine.in_flight.as_ref()?;
    // The record of the bids is the whole continuation of an auction.
    if crate::game::resolution_evaluation::bidding::request(cursor).is_some() {
        return None;
    }
    if matches!(cursor.stage, InFlightStage::ValueChoice { .. })
        && let InFlightSubject::ResolutionAbility(object) = cursor.subject
        && let Some(evaluation) = cursor.evaluation.as_ref()
        && linear_prefix(engine, object, cursor.decision_player, evaluation).is_some()
    {
        return None;
    }
    Some(progress)
}

#[cfg(test)]
#[path = "semantic_value_choice_hidden_hand_tests.rs"]
mod hidden_hand_tests;
