//! Optional card selection after preceding proposals have committed.
use crate::game::command::{BoundaryPlan, InitialPlan, faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{
    CommandRejection, EngineFault, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
    PendingTargetGroup, Target, TargetSelection,
};
use crate::state::{
    CauseRef, ConditionalZoneMovePlan, EvaluationRequest, ProgramEvaluation,
    RegionCardMoveInstruction, StackChoices, TargetRef, ZoneChangeRequest, ZoneKind,
};
use vizier_core::ObjectId;

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::RegionCardMove(_))
            )
        })
}

pub(in crate::game) fn pending_private_hand(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.evaluation.as_ref().is_some_and(|evaluation| {
            matches!(evaluation.requests.front(), Some(EvaluationRequest::RegionCardMove(request))
                if from_private_hand(engine, *request))
        })
    })
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: RegionCardMoveInstruction,
) -> Result<(), EngineFault> {
    if request.revealed_top.is_some() {
        if request.entering_aura.is_some() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        return crate::game::resolution_evaluation_revealed_creature::validate(engine, request);
    }
    let graveyard_to_library = request.source
        == engine.location(ZoneKind::Graveyard, Some(request.player))
        && request.destination == engine.location(ZoneKind::Library, Some(request.player));
    let hand_to_battlefield = request.source
        == engine.location(ZoneKind::Hand, Some(request.player))
        && request.destination == engine.location(ZoneKind::Battlefield, None);
    if !engine.active_game().players.contains_key(&request.player)
        || !(graveyard_to_library || hand_to_battlefield)
        || request.card_types == 0
        || request.card_types & !0x1f != 0
        || (request.entering_aura.is_some() && !hand_to_battlefield)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn from_private_hand(engine: &MagicEngine, request: RegionCardMoveInstruction) -> bool {
    request.source == engine.location(ZoneKind::Hand, Some(request.player))
}

pub(super) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: RegionCardMoveInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    if request.revealed_top.is_some() {
        return crate::game::resolution_evaluation_revealed_creature::choice(
            engine, object, request,
        );
    }
    validate_instruction(engine, request)?;
    let catalog = engine.pack.catalog();
    let card_types = vizier_content_magic::PermanentType::ALL
        .into_iter()
        .filter(|kind| request.card_types & kind.runtime_bit() != 0)
        .filter_map(|kind| catalog.registries.card_types.id_for(kind.oracle_name()))
        .collect::<Vec<_>>();
    // An absent type cannot match a card in this catalog. An empty predicate,
    // however, means every type, so keep the empty-domain refusal explicit.
    let has_types = !card_types.is_empty();
    let private = from_private_hand(engine, request);
    let predicate = vizier_content_magic::TargetPredicate::ZoneCards {
        zone: if private {
            vizier_content_magic::AbilityZone::Hand
        } else {
            vizier_content_magic::AbilityZone::Graveyard
        },
        card_types,
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
    };
    let mut candidates = engine
        .objects_in(request.source)
        .iter()
        .copied()
        .filter(|card| {
            #[cfg(any(test, feature = "runtime-profiling"))]
            crate::state::profile::record_target_predicate_visit();
            has_types
                && crate::game::query::predicate_matches(
                    engine.rules_query(),
                    &predicate,
                    request.player,
                    None,
                    &TargetRef::Object(*card),
                )
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    if candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum: 0,
        maximum: u32::from(!candidates.is_empty()),
        ordered: false,
        candidates,
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: RegionCardMoveInstruction,
) -> Result<(), EngineFault> {
    if let Some(aura) = request.entering_aura {
        let group = attachment_group(engine, cursor.subject.object(), request, aura)?;
        return if cursor.decision_player == request.player
            && matches!(&cursor.stage, InFlightStage::Targets { groups, choices }
                if MagicEngine::target_groups_match(groups, &[group]) && *choices == StackChoices::default())
        {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        };
    }
    let expected = choice(engine, cursor.subject.object(), request)?;
    if cursor.decision_player != request.player
        || expected.maximum == 0 && !from_private_hand(engine, request)
        || !super::object_group::matches_stage(&cursor.stage, &expected)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: RegionCardMoveInstruction,
) -> Result<super::Step, EngineFault> {
    if request.revealed_top.is_some() {
        return crate::game::resolution_evaluation_revealed_creature::step(
            view, object, evaluation, cause, request,
        );
    }
    if let Some(aura) = request.entering_aura {
        let group = attachment_group(view, object, request, aura)?;
        return Ok(super::Step {
            state: view.state.clone(),
            initial: InitialPlan::default(),
            events: Vec::new(),
            decision: Some((
                request.player,
                InFlightStage::Targets {
                    groups: vec![group],
                    choices: StackChoices::default(),
                },
            )),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let program = view
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if vizier_content_magic::decode_entry_mill(program).is_ok_and(|(_, recovery)| recovery) {
        // Milled cards now have new zone incarnations. The verified suffix uses
        // only the public player and region operands, so retire its dead prefix.
        for value in evaluation
            .continuation
            .registers
            .values
            .iter_mut()
            .take(7)
            .skip(1)
        {
            *value = None;
        }
    }
    let choice = choice(view, object, request)?;
    // Show the same decision boundary even when a private hand has no
    // eligible card. Otherwise observers could infer its contents from timing.
    let decision = if choice.maximum == 0 && !from_private_hand(view, request) {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.player,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        ))
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(super::Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(&EvaluationRequest::RegionCardMove(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if request.revealed_top.is_some() {
        return crate::game::resolution_evaluation_revealed_creature::apply(
            engine, evaluation, selected, request,
        );
    }
    validate_instruction(engine, request)?;
    if selected.len() > 1 {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if request.entering_aura.is_some() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if let [aura] = selected
        && request.destination == engine.location(ZoneKind::Battlefield, None)
        && engine.rules_query().aura_spell_ability(*aura).is_some()
    {
        let Some(movement) = movement(engine, request, *aura)? else {
            evaluation.requests.pop_front();
            return Ok(BoundaryPlan::default());
        };
        // An object with no host to take moves as any other card does.
        if let Some(hosts) = crate::game::aura_entry::hosts(engine, &movement)? {
            return match hosts.as_slice() {
                [] => {
                    evaluation.requests.pop_front();
                    Ok(BoundaryPlan::default())
                }
                [host] => {
                    evaluation.requests.pop_front();
                    Ok(attached_movement(movement, *host))
                }
                _ => {
                    evaluation.requests[0] =
                        EvaluationRequest::RegionCardMove(RegionCardMoveInstruction {
                            entering_aura: Some(*aura),
                            ..request
                        });
                    Ok(BoundaryPlan::default())
                }
            };
        }
    }
    let requests = selected
        .iter()
        .map(|object| movement(engine, request, *object))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .map(|movement| {
            if request.destination != engine.location(ZoneKind::Library, Some(request.player)) {
                return movement;
            }
            movement.with_library_placement(crate::state::LibraryPlacementEvidence {
                edge: crate::state::LibraryEdge::Top,
                order: crate::state::LibraryPlacementOrder::ChosenBy(request.player),
            })
        })
        .collect::<Vec<_>>();
    evaluation.requests.pop_front();
    Ok(BoundaryPlan {
        zone_change_batches: (!requests.is_empty())
            .then_some(requests)
            .into_iter()
            .collect(),
        ..BoundaryPlan::default()
    })
}

fn movement(
    engine: &MagicEngine,
    request: RegionCardMoveInstruction,
    card: ObjectId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    crate::game::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(card),
        request.destination,
        request.player,
    )
}

fn attached_movement(request: ZoneChangeRequest, host: Target) -> BoundaryPlan {
    let host = match host {
        Target::Object(object) => TargetRef::Object(object),
        Target::Player(player) => TargetRef::Player(player),
    };
    BoundaryPlan {
        conditional_zone_moves: vec![ConditionalZoneMovePlan::AttachOnEntry { request, host }],
        ..BoundaryPlan::default()
    }
}

pub(in crate::game) fn selected_aura(cursor: &InFlightAction) -> Option<ObjectId> {
    let EvaluationRequest::RegionCardMove(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    request.entering_aura
}

fn attachment_group(
    engine: &MagicEngine,
    object: ObjectId,
    request: RegionCardMoveInstruction,
    aura: ObjectId,
) -> Result<PendingTargetGroup, EngineFault> {
    if !choice(engine, object, request)?.candidates.contains(&aura)
        || engine.rules_query().aura_spell_ability(aura).is_none()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let movement = movement(engine, request, aura)?.ok_or(EngineFault::ZoneChange)?;
    let legal_targets = crate::game::aura_entry::hosts(engine, &movement)?.unwrap_or_default();
    if legal_targets.len() < 2 || legal_targets.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(PendingTargetGroup {
        id: 1,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        legal_targets,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
    })
}

pub(in crate::game) fn resume_attachment(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    selections: Option<&[TargetSelection]>,
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::RegionCardMove(request)) = evaluation.requests.pop_front() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(aura) = request.entering_aura else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some([selection]) = selections else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    let [host] = selection.targets.as_slice() else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    let object = cursor.subject.object();
    let Ok(group) = attachment_group(engine, object, request, aura) else {
        return rejected(CommandRejection::IllegalTargetDecision);
    };
    if selection.group_id != group.id
        || !selection.divisions.is_empty()
        || !group.legal_targets.contains(host)
    {
        return rejected(CommandRejection::IllegalTargetDecision);
    }
    let Ok(Some(movement)) = movement(engine, request, aura) else {
        return faulted(EngineFault::ZoneChange);
    };
    super::run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(attached_movement(
            movement, *host,
        ))),
    )
}

#[test]
fn hand_selection_visits_only_the_controllers_hand_once() {
    use crate::game::test_support::supported_playtest_pack;
    use crate::state::profile;
    use vizier_content_magic::PermanentType;
    use vizier_core::{MatchId, PlayerId};

    let player = PlayerId(1);
    let pack = supported_playtest_pack();
    let land = pack.id_for_name("Forest").unwrap();
    let creature = pack.id_for_name("Grizzly Bears").unwrap();
    for count in [50, 200, 800] {
        let mixed = [land, creature].repeat(count / 2);
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([13; 16]),
            [13; 32],
            pack.clone(),
            [(player, mixed), (PlayerId(2), vec![land; count])],
            count,
        )
        .unwrap();
        let source = engine.location(ZoneKind::Hand, Some(player));
        let hand = engine.objects_in(source);
        let mut expected = hand
            .iter()
            .copied()
            .filter(|card| engine.card_definition(*card) == Some(land))
            .collect::<Vec<_>>();
        expected.sort_unstable();
        assert_eq!(expected.len(), count / 2);
        let request = RegionCardMoveInstruction {
            player,
            source,
            destination: engine.location(ZoneKind::Battlefield, None),
            card_types: PermanentType::Land.runtime_bit(),
            revealed_top: None,
            entering_aura: None,
        };
        profile::begin_transition_counts();
        let offer = choice(&engine, hand[0], request).unwrap();
        let counts = profile::finish_transition_counts();
        assert_eq!(offer.candidates, expected);
        assert_eq!((offer.minimum, offer.maximum), (0, 1));
        assert_eq!(counts.target_predicate_visits, count);
        assert_eq!(counts.proposal_queries, 0);
    }
}
