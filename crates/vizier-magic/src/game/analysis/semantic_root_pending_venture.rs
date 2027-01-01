#![forbid(clippy::wildcard_enum_match_arm)]
//! Restore a venture prompt against fresh source identities and decision fences.
use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::InFlightAction;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingVenture, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingVenture,
) -> Result<(), SimulationError> {
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || graph.decision_control.is_none_or(|control| {
            control.subject != choice.decision_player
                || Some(control.authority) != engine.decision_authority(choice.decision_player)
        })
    {
        return Err(SimulationError::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    let evaluation = crate::game::resolution_evaluation::rebuild_venture_prefix(
        engine,
        subject.object(),
        choice.decision_player,
    )
    .map_err(|_| SimulationError::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_resolution_venture(
        &engine.state,
        meta,
        subject,
        choice.decision_player,
        choice.options.clone(),
    )
    .map_err(|_| SimulationError::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| SimulationError::InvalidObservation)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine
            .in_flight
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}

pub(in crate::game::analysis::semantic_references::root::pending) mod resource_payment {
    //! Admit only a public phase rederived from a bounded typed resource sequence.
    #![forbid(clippy::wildcard_enum_match_arm)]
    use crate::game::analysis::semantic_references::root::pending::{
        pending_meta, record_pending_command, restore_prior_groups,
    };
    use crate::game::in_flight::{InFlightAction, InFlightSubject};
    use crate::{
        AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceKind, ObjectGroupChoiceSpec,
        SemanticPendingObjectGroup, SemanticReferenceGraph, SimulationError,
    };
    use std::collections::{BTreeMap, BTreeSet};
    use vizier_core::ObjectId;

    pub(in crate::game::analysis::semantic_references::root::pending) fn restore(
        engine: &mut MagicEngine,
        graph: &SemanticReferenceGraph,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
        choice: &SemanticPendingObjectGroup,
        subject: InFlightSubject,
    ) -> Result<bool, SimulationError> {
        let Some(ordinal) = choice.resource_payment else {
            return Ok(false);
        };
        let invalid = || SimulationError::InvalidObservation;
        if choice.kind != ObjectGroupChoiceKind::SacrificePermanents
            || !matches!(
                subject,
                InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
            )
            || choice.optional_sacrifice_or_damage
            || choice.prior.len() > 2
            || choice
                .prior
                .iter()
                .any(|prior| prior.decision_player != choice.decision_player)
            || !choice.prior_placements.is_empty()
            || !choice.inspected.is_empty()
            || choice.combat_declaration.is_some()
            || (choice.candidates.is_empty()
                && graph.viewer
                    == engine
                        .decision_authority(choice.decision_player)
                        .ok_or_else(invalid)?)
            || choice.candidates.iter().collect::<BTreeSet<_>>().len() != choice.candidates.len()
            || choice
                .source
                .and_then(|handle| bindings.get(&handle))
                .copied()
                != Some(subject.object())
        {
            return Err(invalid());
        }
        let evaluation = crate::game::resolution_evaluation::rebuild_resource_payment(
            engine,
            subject.object(),
            ordinal,
        )
        .map_err(|_| invalid())?;
        let history = restore_prior_groups(graph, bindings, &choice.prior)?;
        let candidates = choice
        .candidates
        .iter()
        .map(|handle| {
            if !crate::game::analysis::semantic_references::root::pending::graph_has_visible_row(graph, *handle) {
                return Err(invalid());
            }
            bindings.get(handle).copied().ok_or_else(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
        let foreign = engine.decision_authority(choice.decision_player) != Some(graph.viewer);
        let candidates = if foreign {
            if !candidates.is_empty() {
                return Err(invalid());
            }
            let Some(crate::state::EvaluationRequest::ResourcePayment(request)) =
                evaluation.requests.front()
            else {
                return Err(invalid());
            };
            crate::game::resolution_evaluation::resource_payment_choice(
                engine,
                subject.object(),
                *request,
                &history,
            )
            .map_err(|_| invalid())?
            .candidates
        } else {
            candidates
        };
        let mut candidates = candidates;
        candidates.sort_unstable();
        let meta = pending_meta(engine, choice.command_player);
        let mut cursor = InFlightAction::for_object_group_choice(
            &engine.state,
            meta,
            choice.decision_player,
            InFlightSubject::ResolutionAbility(subject.object()),
            ObjectGroupChoiceSpec {
                source: Some(subject.object()),
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates,
            },
        )
        .map_err(|_| invalid())?;
        cursor.object_group_selections = history;
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        engine.validate_in_flight().map_err(|_| invalid())?;
        let outcome = crate::game::resolution_evaluation::pending_outcome(
            engine,
            engine.in_flight.as_ref().ok_or_else(invalid)?,
        );
        record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
        Ok(true)
    }
}

pub(in crate::game::analysis::semantic_references::root) mod history {
    //! Seed asserted public history through the canonical dungeon mutation owner.
    use crate::game::analysis::semantic_references::root::{
        RootBinder, SemanticReferenceGraph, SemanticSetup, SimulationError, setup_error,
    };
    use crate::state::dungeon::DungeonVisit;
    use crate::state::{DungeonProgress, MagicEventKind, dungeon_actions as action};

    pub(in crate::game::analysis::semantic_references::root) fn install(
        setup: &mut SemanticSetup,
        graph: &SemanticReferenceGraph,
        binder: &mut RootBinder<'_>,
    ) -> Result<(), SimulationError> {
        for row in &graph.players {
            crate::game::analysis::semantic_references::dungeon::validate(
                setup.engine(),
                &row.dungeon,
            )?;
            // History is asserted state, not a replay of room effects. Trusted setup
            // stages ordinary proposals without running triggers at intermediate rows.
            for definition in &row.dungeon.completed {
                let engine = setup.engine();
                let entry =
                    action::enter(&engine.state, engine.pack.catalog(), row.id, *definition)
                        .map_err(|_| SimulationError::InvalidObservation)?;
                setup.stage(entry).map_err(setup_error)?;
                for _ in 0..crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
                    let engine = setup.engine();
                    let visit = engine.state.active_instance().dungeons[&row.id]
                        .visit
                        .ok_or(SimulationError::InvalidObservation)?;
                    let dungeon = &engine.pack.catalog().dungeons[definition];
                    if visit.room() == dungeon.bottom() {
                        break;
                    }
                    let room = dungeon
                        .room(visit.room())
                        .ok_or(SimulationError::InvalidObservation)?
                        .exits[0];
                    let next = action::advance(&engine.state, engine.pack.catalog(), row.id, room)
                        .map_err(|_| SimulationError::InvalidObservation)?;
                    setup.stage(vec![next]).map_err(setup_error)?;
                }
                let engine = setup.engine();
                let events = action::complete(
                    &engine.state,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                    row.id,
                )
                .map_err(|_| SimulationError::WorkBudget)?;
                setup.stage(events).map_err(setup_error)?;
            }
            if let Some(visit) = row.dungeon.visit {
                let source = binder
                    .objects
                    .get(&visit.source)
                    .copied()
                    .ok_or(SimulationError::InvalidObservation)?;
                let after_visit =
                    DungeonVisit::from_record(source, visit.definition, row.id, visit.room);
                let engine = setup.engine();
                let before = engine
                    .state
                    .active_instance()
                    .dungeons
                    .get(&row.id)
                    .cloned()
                    .unwrap_or_default();
                let after = DungeonProgress {
                    visit: Some(after_visit),
                    completed: before.completed.clone(),
                };
                setup
                    .stage(vec![MagicEventKind::DungeonProgressChanged {
                        game: engine.state.active_game_id(),
                        player: row.id,
                        before,
                        after,
                    }])
                    .map_err(setup_error)?;
            }
        }
        Ok(())
    }
}

pub(in crate::game::analysis) mod graph {
    // Public visit marker and history, with recipient-local source identities.
    use crate::game::analysis::semantic_references::Closure;
    use crate::{AnalysisHandle, MagicEngine, SimulationError};
    use vizier_content_magic::{CardDefId, dungeon::DungeonRoomId};
    use vizier_core::PlayerId;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct SemanticDungeonVisit {
        pub source: AnalysisHandle,
        pub definition: CardDefId,
        pub room: DungeonRoomId,
    }
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct SemanticDungeonProgress {
        pub visit: Option<SemanticDungeonVisit>,
        pub completed: Vec<CardDefId>,
    }

    pub(in crate::game::analysis::semantic_references) fn export(
        closure: &mut Closure<'_>,
        player: PlayerId,
    ) -> Result<SemanticDungeonProgress, SimulationError> {
        let Some(progress) = closure.engine.state.active_instance().dungeons.get(&player) else {
            return Ok(SemanticDungeonProgress::default());
        };
        if progress.completed.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
            return Err(SimulationError::WorkBudget);
        }
        let visit = progress
            .visit
            .map(|visit| {
                let reference =
                    closure.reference(&crate::state::ObjectReference::Live(visit.source()))?;
                let source = match reference {
                    crate::SemanticObjectReference::Present(source) => source,
                    crate::SemanticObjectReference::Snapshot(_) => {
                        return Err(SimulationError::InvalidObservation);
                    }
                };
                Ok(SemanticDungeonVisit {
                    source,
                    definition: visit.definition(),
                    room: visit.room(),
                })
            })
            .transpose()?;
        Ok(SemanticDungeonProgress {
            visit,
            completed: progress.completed.clone(),
        })
    }
    pub(in crate::game::analysis) fn validate(
        engine: &MagicEngine,
        progress: &SemanticDungeonProgress,
    ) -> Result<(), SimulationError> {
        if progress.completed.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            || progress
                .completed
                .iter()
                .any(|card| !engine.pack.catalog().dungeons.contains_key(card))
            || progress.visit.is_some_and(|visit| {
                engine
                    .pack
                    .catalog()
                    .dungeons
                    .get(&visit.definition)
                    .is_none_or(|dungeon| dungeon.room(visit.room).is_none())
            })
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    pub(in crate::game::analysis) mod venture_choice {
        //! Public typed venture phase; only its authority receives answer bindings.
        use crate::game::analysis::semantic_references::{
            SemanticPendingSubject, SimulationError, pending_subject,
        };
        use crate::game::analysis::simulation_actions::Context;
        use crate::game::in_flight::{InFlightStage, InFlightSubject};
        use crate::{MagicEngine, VentureOption};
        use vizier_core::PlayerId;
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct SemanticPendingVenture {
            pub subject: SemanticPendingSubject,
            pub command_player: PlayerId,
            pub decision_player: PlayerId,
            pub options: Vec<VentureOption>,
        }
        pub(in crate::game::analysis) fn export(
            engine: &MagicEngine,
            context: &Context,
        ) -> Result<Option<SemanticPendingVenture>, SimulationError> {
            let Some(cursor) = &engine.in_flight else {
                return Ok(None);
            };
            let InFlightStage::VentureChoice { options } = &cursor.stage else {
                return Ok(None);
            };
            if !matches!(
                cursor.subject,
                InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
            ) || engine.validate_in_flight().is_err()
            {
                return Err(SimulationError::InvalidObservation);
            }
            let rebuilt = crate::game::resolution_evaluation::rebuild_venture_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
            )
            .map_err(|_| SimulationError::UnsupportedProfile)?;
            if !cursor.evaluation.as_ref().is_some_and(|waiting| {
                crate::game::resolution_evaluation::same_pending(engine, &rebuilt, waiting)
            }) {
                return Err(SimulationError::UnsupportedProfile);
            }
            let subject =
                pending_subject(cursor, context)?.ok_or(SimulationError::InvalidObservation)?;
            Ok(Some(SemanticPendingVenture {
                subject,
                command_player: cursor.meta.player,
                decision_player: cursor.decision_player,
                options: options.clone(),
            }))
        }
    }

    pub(in crate::game::analysis) mod draw_cast {
        //! Public revealed draw incarnations bind a single resolving cast instruction.
        #![forbid(clippy::wildcard_enum_match_arm)]
        use crate::game::analysis::simulation_actions::Context;
        use crate::game::in_flight::{InFlightAction, InFlightSubject};
        use crate::{
            AnalysisHandle, MagicCommandMeta, MagicEngine, SemanticReferenceGraph, SimulationError,
        };
        use std::collections::{BTreeMap, BTreeSet};
        use vizier_core::{ObjectId, PlayerId};

        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct SemanticDrawCastSource {
            pub copied: bool,
            pub source: AnalysisHandle,
            pub player: PlayerId,
            pub command_player: PlayerId,
            pub count: u16,
            pub drawn: Vec<AnalysisHandle>,
            pub selected: Option<AnalysisHandle>,
        }

        pub(in crate::game::analysis) fn export(
            engine: &MagicEngine,
            context: &Context,
        ) -> Result<Option<SemanticDrawCastSource>, SimulationError> {
            let Some(request) = crate::game::resolution_evaluation::draw_cast::instruction(engine)
            else {
                return Ok(None);
            };
            // The offered cards can be the chooser's information. Another
            // recipient gets only the pending marker.
            if request.offer.is_some()
                && engine.decision_authority(request.player) != Some(context.view.viewer)
            {
                return Ok(None);
            }
            let object = engine
                .active_flow()
                .stack
                .live_resolving()
                .ok_or(SimulationError::InvalidObservation)?;
            let rebuilt = crate::game::resolution_evaluation::draw_cast::rebuild(
                engine,
                object,
                request.drawn.clone(),
                request.selected,
                request.count,
            )
            .map_err(|_| SimulationError::InvalidObservation)?;
            let cursor = engine
                .in_flight
                .as_ref()
                .ok_or(SimulationError::InvalidObservation)?;
            if !cursor.evaluation.as_ref().is_some_and(|waiting| {
                crate::game::resolution_evaluation::same_pending(engine, &rebuilt, waiting)
            }) {
                return Err(SimulationError::InvalidObservation);
            }
            Ok(Some(SemanticDrawCastSource {
                copied: request.copy.is_some(),
                source: context.bound_object(object)?,
                player: request.player,
                command_player: cursor.meta.player,
                count: request.count,
                drawn: request
                    .drawn
                    .iter()
                    .map(|id| context.bound_object(*id))
                    .collect::<Result<Vec<_>, _>>()?,
                selected: request
                    .selected
                    .map(|id| context.bound_object(id))
                    .transpose()?,
            }))
        }

        pub(in crate::game::analysis) fn restore(
            engine: &mut MagicEngine,
            graph: &SemanticReferenceGraph,
            bindings: &BTreeMap<AnalysisHandle, ObjectId>,
            meta: MagicCommandMeta,
        ) -> Result<(), SimulationError> {
            let Some(source) = &graph.draw_cast_source else {
                return Ok(());
            };
            let invalid = || SimulationError::InvalidObservation;
            if !graph.pending
                || source.count == 0
                || source.count > vizier_rules::MAXIMUM_OFFERED_PLAYS
                || source.drawn.len() > usize::from(vizier_rules::MAXIMUM_OFFERED_PLAYS)
                || source.drawn.iter().collect::<BTreeSet<_>>().len() != source.drawn.len()
                || source
                    .selected
                    .is_some_and(|id| !source.drawn.contains(&id))
            {
                return Err(invalid());
            }
            let object = bindings.get(&source.source).copied().ok_or_else(invalid)?;
            if engine.active_flow().stack.live_resolving() != Some(object) {
                return Err(invalid());
            }
            let drawn = source
                .drawn
                .iter()
                .map(|handle| bindings.get(handle).copied().ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?;
            let selected = source
                .selected
                .map(|handle| bindings.get(&handle).copied().ok_or_else(invalid))
                .transpose()?;
            let evaluation = crate::game::resolution_evaluation::draw_cast::rebuild(
                engine,
                object,
                drawn.clone(),
                selected,
                source.count,
            )
            .map_err(|_| invalid())?;
            let Some(crate::state::EvaluationRequest::DrawCast(request)) =
                evaluation.requests.front()
            else {
                return Err(invalid());
            };
            if request.copy.is_some() != source.copied
                || request.player != source.player
                || request.count != source.count
                || (request.offer.is_none() && drawn.len() > usize::from(request.count))
                || drawn.iter().any(|&id| {
                    !crate::game::resolution_evaluation::draw_cast::offered_at(engine, request, id)
                })
            {
                return Err(invalid());
            }
            let verify_selection = request.offer.as_ref().is_some_and(|offer| {
                offer.terms.copies > 0
                    || matches!(
                        offer.terms.terms.graveyard,
                        vizier_rules::SpellGraveyard::OwnersLibraryBottom
                            | vizier_rules::SpellGraveyard::ExileOwnedInstantOrSorcery
                    )
            });
            let mut cursor = InFlightAction::for_resolution_object_choice(
                &engine.state,
                meta,
                object,
                source.player,
                drawn,
            )
            .map_err(|_| invalid())?;
            if let Some(card) = selected {
                cursor.subject = InFlightSubject::Cast(card);
            }
            cursor.evaluation = Some(evaluation);
            cursor.refresh_hash();
            engine.in_flight = Some(cursor);
            // A record can contain uncastable cards too. Membership alone
            // cannot authorize a selected spell or its payment.
            if verify_selection
                && let Some(card) = selected
                && !crate::game::resolution_evaluation::draw_cast::current_candidates(
                    engine, object,
                )
                .is_some_and(|cards| cards.contains(&card))
            {
                return Err(invalid());
            }
            Ok(())
        }
    }
}
