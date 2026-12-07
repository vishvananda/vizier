//! Announcement, selection and payment of the shared collect-evidence alternative.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::ObjectGroupChoiceSpec;
use crate::state::{ModeId, ObjectReference, RuleTag, StackChoices, VariableId};
use vizier_core::{ObjectId, PlayerId};

pub(super) const CAST_TAG: RuleTag = RuleTag(70_159);
pub(super) const MODES: [ModeId; 2] = [ModeId(701_591), ModeId(701_592)];

fn threshold(engine: &MagicEngine, player: PlayerId) -> Option<u16> {
    let catalog = engine.pack.catalog();
    let sources = engine.static_ability_source_candidates(|ability| {
        ability
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .any(|program| {
                vizier_content_magic::decode_collect_evidence_alternative_cost(program).is_some()
            })
    });
    sources
        .sources
        .into_iter()
        .filter_map(|source| engine.current_characteristics(source).ok())
        .filter(|current| current.controller == Some(player))
        .flat_map(|current| {
            current
                .abilities
                .into_iter()
                .filter_map(|id| catalog.ability(id))
                .flat_map(|ability| &ability.programs.continuous)
                .filter_map(|id| catalog.program(*id))
                .filter_map(vizier_content_magic::decode_collect_evidence_alternative_cost)
        })
        .min()
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    can_elect_face(engine, object, player, false)
}

pub(super) fn can_elect_face(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    back: bool,
) -> bool {
    (engine.can_play_card_from_hand_or_exile(object, player)
        || super::library_top_permission::can_cast(engine, player, object, back))
        && engine.card_definition(object).is_some_and(|id| {
            if back {
                engine
                    .pack
                    .modal_back_face(id)
                    .is_some_and(|face| !engine.pack.is_land_face(face))
            } else {
                !engine.pack.is_land(id)
            }
        })
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && !super::cascade::is_free_cast(engine, object)
        && !super::plot::can_cast(engine, player, object)
        && !super::foretell::can_cast(engine, object, player)
        && !super::airbend::can_cast(engine, object, player)
        && super::madness::cast_source(engine, object, player).is_none()
        && super::miracle::cast_source(engine, object, player).is_none()
        && super::miracle::cast_source(engine, object, player).is_none()
        && threshold(engine, player).is_some_and(|minimum| {
            super::collect_evidence::valid_selection(
                engine.rules_query(),
                player,
                minimum,
                &super::collect_evidence::candidates(engine.rules_query(), player),
            )
        })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    let cursor =
        match InFlightAction::for_subject_modes(&engine.state, meta, subject, 1, 1, MODES.to_vec())
        {
            Ok(cursor) => cursor,
            Err(error) => return faulted(error),
        };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = cursor.subject else {
        return None;
    };
    let InFlightStage::Modes { modes, .. } = &cursor.stage else {
        return None;
    };
    (modes.as_slice() == MODES
        && can_elect_face(
            engine,
            object,
            cursor.meta.player,
            matches!(cursor.subject, InFlightSubject::CastBack(_)),
        ))
    .then(|| (1, 1, MODES.to_vec()))
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<ObjectGroupChoiceSpec> {
    let back = engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| matches!(cursor.subject, InFlightSubject::CastBack(_)));
    can_elect_face(engine, object, player, back).then_some(())?;
    let candidates = super::collect_evidence::candidates(engine.rules_query(), player);
    Some(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::CostPayment,
        minimum: 1,
        maximum: u32::try_from(candidates.len()).ok()?,
        ordered: false,
        candidates,
    })
}

pub(super) fn resume_mode(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    modes: &[ModeId],
) -> MagicOutcome {
    let object = subject.object();
    if modes == [MODES[0]] {
        return if matches!(subject, InFlightSubject::CastBack(_)) {
            engine.begin_cast_selected_face(meta, object, true, StackChoices::default(), false)
        } else {
            engine.begin_cast_without_collect_evidence(meta, object)
        };
    }
    let Some(choice) = current_choice(engine, object, meta.player) else {
        return rejected(CommandRejection::CannotPay);
    };
    let cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        meta.player,
        subject,
        choice,
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_object_group_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedObjectGroup,
    )
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        ) && matches!(
            cursor.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::CostPayment,
                ..
            }
        )
    })
}

pub(super) fn resume_group(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = cursor.subject else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let subject = cursor.subject;
    let (decision, revision, selected) = match &command {
        MagicCommand::ChooseObjectGroup {
            decision_id,
            decision_revision,
            objects,
        } => (*decision_id, *decision_revision, Some(objects)),
        MagicCommand::DecisionCancellation {
            decision_id,
            decision_revision,
        } => (*decision_id, *decision_revision, None),
        _ => return faulted(EngineFault::DecisionRouting),
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision
        || cursor.decision_revision != revision
        || cursor.validate_fence_in(engine).is_err()
        || engine.validate_in_flight_object_group(cursor).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let original = cursor.clone();
    let outcome = if let Some(selected) = selected {
        let Some(minimum) = threshold(engine, meta.player) else {
            return rejected(CommandRejection::CannotPay);
        };
        if !super::collect_evidence::valid_selection(
            engine.rules_query(),
            meta.player,
            minimum,
            selected,
        ) {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        let mut choices = StackChoices {
            collect_evidence: Some((
                minimum,
                selected
                    .iter()
                    .copied()
                    .map(ObjectReference::Live)
                    .collect(),
            )),
            ..StackChoices::default()
        };
        if engine.subject_has_variable_cost(subject) {
            choices.variables.insert(VariableId(0), 0_i64.into());
        }
        if let Some(cursor) = engine.in_flight.as_mut() {
            cursor.cast_choices = choices.clone();
        }
        if matches!(subject, InFlightSubject::CastBack(_)) {
            engine.begin_cast_selected_face(meta, object, true, choices, false)
        } else if super::adventure_layout::is_hand_cast_choice(engine, object, meta.player) {
            let mut cursor = match InFlightAction::for_subject_modes(
                &engine.state,
                meta,
                InFlightSubject::Cast(object),
                1,
                1,
                vec![ModeId(1), ModeId(2)],
            ) {
                Ok(cursor) => cursor,
                Err(error) => return faulted(error),
            };
            cursor.cast_choices = choices;
            cursor.refresh_hash();
            engine.in_flight = Some(cursor);
            engine.pending_mode_decision().map_or_else(
                || faulted(EngineFault::DecisionRouting),
                MagicOutcome::SuspendedModes,
            )
        } else {
            engine.resume_cast_choices(meta, object, choices)
        }
    } else {
        engine.in_flight = None;
        MagicOutcome::DecisionAborted
    };
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = Some(original);
        return outcome;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

/// Reuse the production cost planner to validate retained pre-announcement choices.
pub(super) fn valid_retained(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    if cursor.cast_choices.collect_evidence.is_none() {
        return true;
    }
    if !matches!(
        cursor.subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return false;
    }
    lock(
        engine,
        cursor.decision_player,
        cursor.subject,
        &mut cursor.cast_choices.clone(),
        &mut Vec::new(),
        0,
    )
    .is_some()
}

pub(super) fn lock(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &mut StackChoices,
    zone_changes: &mut Vec<Vec<crate::state::ZoneChangeRequest>>,
    preceding: usize,
) -> Option<()> {
    if choices.collect_evidence.is_none() {
        return Some(());
    }
    if super::casting_form::selected_cost(engine, subject, choices).is_some() {
        return None;
    }
    let object = subject.object();
    let Some((minimum, cards)) = &mut choices.collect_evidence else {
        return Some(());
    };
    if threshold(engine, player).is_none_or(|available| available > *minimum)
        || choices.surged.is_paid()
        || choices.evoked
        || choices.sneak.is_some()
        || choices.web_slinging
        || choices.warped == crate::state::WarpCost::Paid
        || choices
            .variables
            .get(&VariableId(0))
            .is_some_and(|value| value.get() != 0)
    {
        return None;
    }
    let objects = cards
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if cards
        .iter()
        .any(|card| choices.ordered_objects.contains(card))
        || !super::collect_evidence::valid_selection(
            engine.rules_query(),
            player,
            *minimum,
            &objects,
        )
    {
        return None;
    }
    let preceding = preceding + zone_changes.iter().map(Vec::len).sum::<usize>();
    let moves = engine.plan_exile_graveyard_cost(
        u16::try_from(cards.len()).ok()?,
        &[],
        cards,
        preceding,
        Some((player, Some(object))),
    )?;
    for (index, request, last_known) in moves {
        zone_changes.push(vec![request]);
        cards[index] = ObjectReference::LastKnown(last_known);
    }
    Some(())
}

pub(super) fn finish_plan(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    prepared: &mut super::controlled_play::PreparedCast,
    choices: &StackChoices,
) -> Result<(), EngineFault> {
    super::cascade::finish_cast_plan(engine, object, player, prepared)?;
    let printed = engine
        .ability_for_subject(InFlightSubject::Cast(object))
        .map_or(0, |ability| {
            ability
                .additional_costs
                .iter()
                .filter(|cost| {
                    matches!(
                        cost,
                        vizier_content_magic::AdditionalCostDefinition::CollectEvidence(_)
                    )
                })
                .count()
        });
    for _ in 0..printed + usize::from(choices.collect_evidence.is_some()) {
        prepared
            .plan
            .after
            .push(crate::state::MagicEventKind::EvidenceCollected {
                game: engine.state.active_game_id(),
                player,
                reflexive: None,
            });
    }
    Ok(())
}

/// Keep announced evidence when the ordinary spell pipeline opens another choice.
pub(super) fn retain_choices(engine: &MagicEngine, cursor: &mut InFlightAction) {
    if let Some(previous) = engine
        .in_flight
        .as_ref()
        .filter(|previous| previous.subject == cursor.subject)
    {
        cursor.cast_face = previous.cast_face;
        cursor.cast_choices = match &previous.stage {
            InFlightStage::Payment(choices) => choices.clone(),
            _ => previous.cast_choices.clone(),
        };
        cursor.refresh_hash();
    }
}

pub(super) fn valid_domain(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    object: ObjectId,
    offered: &ObjectGroupChoiceSpec,
) -> bool {
    current_choice(engine, object, cursor.decision_player)
        .is_some_and(|choice| choice.same_selection_domain(offered))
}
