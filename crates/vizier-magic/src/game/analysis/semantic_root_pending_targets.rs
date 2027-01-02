#![forbid(clippy::wildcard_enum_match_arm)]
//! Reconstruct rule-typed target prompts and player-choice continuations.
use super::{
    AnalysisHandle, BTreeMap, InFlightAction, InFlightStage, InFlightSubject, LastKnownId,
    MagicCommandMeta, MagicEngine, MagicOutcome, ObjectId, PendingTargetGroup, PlayerId,
    SemanticObjectReference, SemanticPendingSubject, SemanticPendingTargets,
    SemanticReferenceGraph, SemanticReferenceTarget, SimulationError, StackChoices, Target,
    entry_question_subject, pending_meta, reconstruct_pending_announcement, record_pending,
    restore_cast_form, restore_subject,
};
use crate::game::TargetGroupRelation;
use crate::{SemanticTargetChoicePurpose as Purpose, game::in_flight::PlayerChoicePurpose};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    targets: &SemanticPendingTargets,
    mill_seed: Option<crate::state::ProgramEvaluation>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    // The turn boundary asks for the protector of a Siege (rule 704.5x). It
    // has no object, and validation derives the choice again.
    let subject = if targets.subject == SemanticPendingSubject::TurnBoundary
        && targets.purpose == Purpose::ResolutionOpponent
    {
        InFlightSubject::TurnBoundary
    } else {
        restore_subject(engine, graph, bindings, targets.subject)?
    };
    let subject = if targets.purpose.asks_entry_question() {
        entry_question_subject(engine, subject)
    } else {
        subject
    };
    let authority =
        crate::game::controlled_play::cast_authority(engine, subject, targets.decision_player)
            .or_else(|| engine.decision_authority(targets.decision_player));
    if !players.contains(&targets.command_player)
        || !players.contains(&targets.decision_player)
        || authority != Some(graph.viewer)
    {
        return Err(Error::InvalidObservation);
    }
    let choices =
        reconstruct_pending_announcement(engine, &targets.announcement, bindings, snapshots)?;
    let bind_target = |target: &SemanticReferenceTarget| match target {
        SemanticReferenceTarget::Player(player) if players.contains(player) => {
            Ok(Target::Player(*player))
        }
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle))
            if graph.battlefield.iter().any(|row| row.handle == *handle)
                || graph.stack.iter().any(|row| row.object == *handle)
                || graph
                    .zones
                    .iter()
                    .any(|zone| zone.cards.iter().any(|row| row.handle == *handle))
                || graph
                    .recipient_hand
                    .iter()
                    .any(|card| card.handle == *handle) =>
        {
            bindings
                .get(handle)
                .copied()
                .map(Target::Object)
                .ok_or(Error::InvalidObservation)
        }
        SemanticReferenceTarget::Player(_)
        | SemanticReferenceTarget::Team(_)
        | SemanticReferenceTarget::DepartedAbility
        | SemanticReferenceTarget::Object(
            SemanticObjectReference::Present(_) | SemanticObjectReference::Snapshot(_),
        ) => Err(Error::InvalidObservation),
    };
    let groups = targets
        .groups
        .iter()
        .map(|group| {
            Ok(PendingTargetGroup {
                id: group.id,
                minimum: group.minimum,
                maximum: group.maximum,
                ordered: group.ordered,
                allow_repeated: group.allow_repeated,
                legal_targets: group
                    .legal_targets
                    .iter()
                    .map(&bind_target)
                    .collect::<Result<_, Error>>()?,
                candidate_partitions: group
                    .candidate_partitions
                    .iter()
                    .map(|partition| partition.iter().map(&bind_target).collect())
                    .collect::<Result<_, Error>>()?,
                relations: group
                    .relations
                    .iter()
                    .map(|relation| {
                        Ok(TargetGroupRelation {
                            rule: relation.rule,
                            members: relation
                                .members
                                .iter()
                                .map(|(member, values)| Ok((bind_target(member)?, values.clone())))
                                .collect::<Result<_, Error>>()?,
                        })
                    })
                    .collect::<Result<_, Error>>()?,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let mut meta = pending_meta(engine, targets.command_player);
    if (targets.purpose.asks_entry_question()
        || matches!(
            targets.purpose,
            Purpose::EntryAura { .. } | Purpose::CounterDistribution
        ))
        && matches!(subject, InFlightSubject::ResolutionAbility(_))
    {
        meta.origin = crate::game::CommandOrigin::System;
    }
    if !targets.purpose.asks_entry_question()
        && (!targets.entry_integers.is_empty()
            || !targets.entry_defenders.is_empty()
            || !targets.entry_values.is_empty())
    {
        return Err(Error::InvalidObservation);
    }
    let mut cursor = restore_cursor(
        engine,
        meta,
        subject,
        targets,
        (groups, choices),
        bindings,
        (&graph.entry_copy_answers(bindings)?, mill_seed),
    )?;
    restore_cast_form(engine, &mut cursor, targets.subject)?;
    crate::game::resolution_evaluation::retain_discover_cast(engine, &mut cursor);
    if let Some(object) = subject.object_opt()
        && let Ok(evaluation) =
            crate::game::resolution_evaluation::attacking_copy::rebuild(engine, object)
    {
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
    }
    if targets.purpose == Purpose::Targets
        && let Some(object) = subject.object_opt()
    {
        restore_sequenced_targets(engine, &mut cursor, object, targets.decision_player);
    }
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    // Both entry questions take one target, so validation alone does not tell
    // them apart.
    if targets.purpose.asks_entry_question()
        && crate::game::resolution_evaluation::entry_host_pending(engine)
            .map_err(|_| Error::InvalidObservation)?
            != (targets.purpose == Purpose::EntryHost)
    {
        return Err(Error::InvalidObservation);
    }
    let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
    let division = match &cursor.stage {
        InFlightStage::Targets { choices, .. } => {
            if targets.purpose == Purpose::CounterDistribution {
                crate::game::resolution_evaluation::counter_distribution::total(cursor)
            } else if targets.purpose.asks_entry_question()
                || matches!(targets.purpose, Purpose::EntryAura { .. })
            {
                None
            } else {
                engine.target_division_total(subject, choices)
            }
        }
        InFlightStage::PlayerChoice { .. } => None,
        InFlightStage::ValueChoice { .. }
        | InFlightStage::CoinFlipDecision { .. }
        | InFlightStage::EntryValues(_)
        | InFlightStage::TriggerOrder { .. }
        | InFlightStage::Modes { .. }
        | InFlightStage::Variables { .. }
        | InFlightStage::ObjectChoice { .. }
        | InFlightStage::TapStateChoice { .. }
        | InFlightStage::TextWordChoice { .. }
        | InFlightStage::ManaAbilityChoice { .. }
        | InFlightStage::DamageOrder { .. }
        | InFlightStage::ReplacementChoice { .. }
        | InFlightStage::ObjectGroupChoice { .. }
        | InFlightStage::ProliferateChoice { .. }
        | InFlightStage::ComponentChoice { .. }
        | InFlightStage::DiscardPlacementChoice { .. }
        | InFlightStage::VentureChoice { .. }
        | InFlightStage::Payment(_) => return Err(Error::InvalidObservation),
    };
    if targets.groups.iter().any(|group| {
        let shared = division.filter(|(id, _)| *id == group.id);
        group.division_total != shared.map(|(_, total)| total)
            || group.division_at_most != (shared.is_some() && engine.divides_at_most(subject))
    }) {
        return Err(Error::InvalidObservation);
    }
    let pending = engine
        .pending_target_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::Suspended(pending));
    Ok(())
}

fn restore_cursor(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    targets: &SemanticPendingTargets,
    announcement: (Vec<PendingTargetGroup>, StackChoices),
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    entry: (&[Option<ObjectId>], Option<crate::state::ProgramEvaluation>),
) -> Result<InFlightAction, SimulationError> {
    use SimulationError as Error;
    let (groups, choices) = announcement;
    if matches!(
        targets.purpose,
        Purpose::Targets
            | Purpose::EntryDefender
            | Purpose::EntryHost
            | Purpose::EntryAura { .. }
            | Purpose::CounterDistribution
    ) {
        let cursor_subject = if matches!(targets.purpose, Purpose::EntryAura { .. }) {
            match subject {
                InFlightSubject::ResolutionAbility(object)
                | InFlightSubject::ResolutionSpell(object) => {
                    InFlightSubject::ResolutionAbility(object)
                }
                InFlightSubject::Cast(_)
                | InFlightSubject::CastBack(_)
                | InFlightSubject::ActivatedAbility(_)
                | InFlightSubject::SpecialAction(_)
                | InFlightSubject::PlayLand(_)
                | InFlightSubject::TurnUntap(_)
                | InFlightSubject::TriggerPlacement(_)
                | InFlightSubject::ReturnEntry(_)
                | InFlightSubject::TurnBoundary
                | InFlightSubject::CombatDamage
                | InFlightSubject::CombatDamageAssignment
                | InFlightSubject::CombatDeclaration
                | InFlightSubject::OpeningHand => return Err(Error::InvalidObservation),
            }
        } else {
            subject
        };
        let mut cursor = InFlightAction::for_targets_for_player(
            &engine.state,
            meta,
            cursor_subject,
            targets.decision_player,
            groups,
            choices,
        )
        .map_err(|_| Error::InvalidObservation)?;
        if targets.purpose == Purpose::CounterDistribution {
            if !matches!(subject, InFlightSubject::ResolutionAbility(_)) {
                return Err(Error::InvalidObservation);
            }
            cursor.evaluation = Some(
                crate::game::resolution_evaluation::counter_distribution::rebuild(
                    engine,
                    subject.object(),
                    targets.decision_player,
                )
                .map_err(|_| Error::InvalidObservation)?,
            );
            cursor.refresh_hash();
        }
        if targets.purpose.asks_entry_question() {
            let defenders = targets
                .entry_defenders
                .iter()
                .map(|target| match target {
                    SemanticReferenceTarget::Player(player) => {
                        Ok(crate::state::TargetRef::Player(*player))
                    }
                    SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
                        bindings
                            .get(handle)
                            .copied()
                            .map(crate::state::TargetRef::Object)
                            .ok_or(Error::InvalidObservation)
                    }
                    SemanticReferenceTarget::Team(_)
                    | SemanticReferenceTarget::DepartedAbility
                    | SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_)) => {
                        Err(Error::InvalidObservation)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            cursor.evaluation = Some(
                crate::game::resolution_evaluation::entry_integer::rebuild_public_values_from(
                    engine,
                    subject,
                    &targets.entry_integers,
                    &targets
                        .entry_values
                        .iter()
                        .map(|value| value.map(crate::SemanticEntryValue::typed))
                        .collect::<Vec<_>>(),
                    &defenders,
                    entry.0,
                    entry.1,
                )
                .map_err(|_| Error::InvalidObservation)?,
            );
            cursor.refresh_hash();
        }
        if let Purpose::EntryAura {
            aura,
            mode_position,
        } = targets.purpose
        {
            let aura = *bindings.get(&aura).ok_or(Error::InvalidObservation)?;
            let mut evaluation =
                crate::game::resolution_evaluation::rebuild_library_choice_at_mode(
                    engine,
                    subject.object(),
                    targets.decision_player,
                    &[],
                    mode_position,
                )
                .map_err(|_| Error::InvalidObservation)?;
            let Some(crate::state::EvaluationRequest::RegionCardMove(request)) =
                evaluation.requests.front_mut()
            else {
                return Err(Error::InvalidObservation);
            };
            request.entering_aura = Some(aura);
            cursor.evaluation = Some(evaluation);
            cursor.refresh_hash();
        }
        return Ok(cursor);
    }
    let [group] = groups.as_slice() else {
        return Err(Error::InvalidObservation);
    };
    let candidates = group
        .legal_targets
        .iter()
        .map(|target| match target {
            Target::Player(player) => Ok(*player),
            Target::Object(_) => Err(Error::InvalidObservation),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut expected_group = crate::game::player_choice::pending_group(&candidates);
    if targets.purpose == Purpose::Gift {
        expected_group.minimum = 0;
    }
    if groups != [expected_group] || targets.groups[0].division_total.is_some() {
        return Err(Error::InvalidObservation);
    }
    let purpose = match targets.purpose {
        Purpose::Gift => PlayerChoicePurpose::Gift(choices),
        Purpose::TargetChooser => PlayerChoicePurpose::TargetChooser(choices),
        Purpose::ModeChooser => PlayerChoicePurpose::ModeChooser(choices),
        Purpose::CostRecipient => PlayerChoicePurpose::CostRecipient(choices),
        Purpose::ResolutionNumber => PlayerChoicePurpose::ResolutionNumber(choices),
        Purpose::ResolutionOpponent if choices == StackChoices::default() => {
            PlayerChoicePurpose::ResolutionOpponent
        }
        Purpose::Targets
        | Purpose::EntryDefender
        | Purpose::EntryHost
        | Purpose::EntryAura { .. }
        | Purpose::CounterDistribution
        | Purpose::ResolutionOpponent => {
            return Err(Error::InvalidObservation);
        }
    };
    InFlightAction::for_player_choice(
        &engine.state,
        meta,
        subject,
        targets.decision_player,
        candidates,
        purpose,
    )
    .map_err(|_| Error::InvalidObservation)
}

/// A sequence of effects can ask for targets twice: for a copy that it makes
/// and for a change of targets (rule 608.2c). The copy comes first, so a copy
/// of this resolution above the resolving object means that the change waits.
/// The evaluation is the one that gives the question of the stage.
fn restore_sequenced_targets(
    engine: &mut MagicEngine,
    cursor: &mut InFlightAction,
    object: ObjectId,
    chooser: PlayerId,
) {
    use crate::game::resolution_evaluation::{retarget, stack_copy};
    let copied = engine
        .objects_in(engine.location(crate::state::ZoneKind::Stack, None))
        .iter()
        .skip_while(|held| **held != object)
        .nth(1)
        .is_some();
    // Another wait keeps the evaluation that its cursor came with.
    let came_with = cursor.evaluation.clone();
    let mut rebuilds = [stack_copy::rebuild, retarget::rebuild];
    if copied {
        rebuilds.reverse();
    }
    for rebuild in rebuilds {
        let Ok(evaluation) = rebuild(engine, object, chooser) else {
            continue;
        };
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
        engine.in_flight = Some(cursor.clone());
        let holds = engine.validate_in_flight().is_ok();
        engine.in_flight = None;
        if holds {
            return;
        }
    }
    cursor.evaluation = came_with;
    cursor.refresh_hash();
}
