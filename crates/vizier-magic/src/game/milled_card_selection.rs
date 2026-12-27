//! Physical successors of one bounded, simultaneous all-player mill.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};

use super::{
    EngineFault, MagicEngine,
    command::{BoundaryPlan, BoundaryPreparation, InitialPlan},
    query::RulesQuery,
    resolution_evaluation, zone_move,
};
use crate::state::{
    CauseRef, CommittedEvent, MagicEventKind, MagicState, ObjectLocation, ObjectReference,
    ObjectRole, RulesSource, TargetRef, VisibilityPolicy, ZoneChangeRequest, ZoneKind,
};

/// Tracks only the actual starting identities visited by this instruction.
/// Movement to another public zone can still mill a card (rule 701.17c).
pub(super) struct MillSelectionBatch {
    origins: BTreeMap<ObjectId, ObjectLocation>,
    pub(super) moves: Vec<ZoneChangeRequest>,
}

impl MillSelectionBatch {
    pub(super) fn new(query: RulesQuery<'_>, count: u16) -> Result<Self, EngineFault> {
        const INVALID: EngineFault = EngineFault::InvalidResolutionEffect;
        if !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&count) {
            return Err(INVALID);
        }
        let mut origins = BTreeMap::new();
        let mut moves = Vec::new();
        for player in query
            .active_game()
            .players
            .keys()
            .copied()
            .filter(|player| query.player_is_playing(*player))
        {
            let library = query.location(ZoneKind::Library, Some(player));
            let graveyard = query.location(ZoneKind::Graveyard, Some(player));
            let window =
                crate::game::counted_replacement::milled_cards(query, player, usize::from(count))?;
            for object in query.objects_in(library).iter().rev().copied().take(window) {
                if origins.insert(object, library).is_some()
                    || moves.len() == usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                {
                    return Err(INVALID);
                }
                moves.push(zone_move::mill_request(
                    object,
                    query.address().game,
                    graveyard,
                ));
            }
        }
        Ok(Self { origins, moves })
    }

    /// Stage one simultaneous batch and produce the exact live candidates
    /// from its resulting receipts. A replacement that requires an
    /// unsupported intermediate decision is not flattened into a move.
    pub(super) fn stage(
        self,
        engine: &MagicEngine,
        stack: ObjectId,
        controller: PlayerId,
        cause: CauseRef,
    ) -> Result<StagedMillSelection, EngineFault> {
        let receipt = Self {
            origins: self.origins,
            moves: Vec::new(),
        };
        let mut plan = resolution_evaluation::resolution_prefix(engine, stack);
        if !self.moves.is_empty() {
            plan.before_zone_change_batches.push(self.moves);
        }
        let BoundaryPreparation::Ready(plan) = engine.prepare_boundary_plan(plan)? else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let (state, initial, events) =
            resolution_evaluation::stage_prepared(engine, stack, cause, *plan)?;
        let candidates = receipt.even_creature_arrivals(
            engine.query_environment().query(&state),
            &events,
            controller,
        )?;
        Ok(StagedMillSelection {
            state,
            initial,
            events,
            candidates,
        })
    }

    /// Yield each exact face-up, still-public card moved by the committed
    /// instruction. Being in the graveyard, or sharing a card definition with
    /// one of its arrivals, is not sufficient.
    pub(super) fn even_creature_arrivals(
        &self,
        after: RulesQuery<'_>,
        events: &[CommittedEvent],
        controller: PlayerId,
    ) -> Result<Vec<ObjectId>, EngineFault> {
        eligible_creatures(after, self.public_arrivals(after, events)?, controller)
    }

    fn public_arrivals(
        &self,
        after: RulesQuery<'_>,
        events: &[CommittedEvent],
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let mut arrived = BTreeSet::new();
        for transition in transitions(events) {
            if self.origins.get(&transition.old_object) != Some(&transition.from.location) {
                continue;
            }
            for arrival in &transition.successors {
                if public_card(after, arrival.object.id, arrival.to.location)
                    && !arrived.insert(arrival.object.id)
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
            }
        }
        Ok(arrived.into_iter().collect())
    }
}

fn transitions(events: &[CommittedEvent]) -> impl Iterator<Item = &crate::state::ZoneTransition> {
    events
        .iter()
        .filter_map(|event| {
            if let MagicEventKind::ZoneChanged(batch) = &event.kind {
                Some(batch.transitions.as_slice())
            } else {
                None
            }
        })
        .flatten()
}

fn public_card(after: RulesQuery<'_>, id: ObjectId, location: ObjectLocation) -> bool {
    after.object(id).is_some_and(|card| {
        card.location == location
            && location.container.is_none()
            && matches!(card.role, ObjectRole::ZoneCard)
            && after
                .active_game()
                .regions
                .get(location.region)
                .is_some_and(|region| region.visibility == VisibilityPolicy::Public)
            && card.representation.card_like().is_some_and(|card| {
                card.card_definition().is_some() && card.face.face_down.is_none()
            })
    })
}

fn eligible_creatures(
    after: RulesQuery<'_>,
    arrivals: Vec<ObjectId>,
    controller: PlayerId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let creature = after
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(EngineFault::Characteristics)?;
    let mut eligible = Vec::new();
    let destination = after.location(ZoneKind::Battlefield, None);
    for id in arrivals {
        if after
            .object_reference_mana_value(&ObjectReference::Live(id))
            .is_some_and(|value| value.get() % 2 == 0)
            && after
                .current_characteristics(id)
                .map_err(|_| EngineFault::Characteristics)?
                .type_line
                .card_types
                .contains(&creature)
            && zone_move::can_move_to(after, id, destination, controller)?
        {
            eligible.push(id);
        }
    }
    Ok(eligible)
}

pub(super) struct StagedMillSelection {
    pub(super) state: MagicState,
    pub(super) initial: InitialPlan,
    pub(super) events: Vec<CommittedEvent>,
    pub(super) candidates: Vec<ObjectId>,
}

/// The typed decision is mandatory if a candidate exists. An answer that
/// names another copy of the same definition cannot redirect the move.
pub(super) fn enter_selected(
    query: RulesQuery<'_>,
    chooser: PlayerId,
    candidates: &[ObjectId],
    chosen: Option<ObjectId>,
) -> Result<BoundaryPlan, EngineFault> {
    const INVALID: EngineFault = EngineFault::InvalidInFlightChoices;
    let mut plan = BoundaryPlan::default();
    match chosen {
        None if candidates.is_empty() => Ok(plan),
        Some(chosen) if candidates.contains(&chosen) && query.player_is_playing(chooser) => {
            let destination = query.location(ZoneKind::Battlefield, None);
            let movement =
                zone_move::plan(query, &TargetRef::Object(chosen), destination, chooser)?
                    .ok_or(INVALID)?;
            plan.zone_change_batches.push(vec![movement]);
            Ok(plan)
        }
        None | Some(_) => Err(INVALID),
    }
}

pub(super) fn owns(engine: &MagicEngine, evaluation: &crate::state::ProgramEvaluation) -> bool {
    engine
        .pack
        .verified_program(evaluation.program)
        .and_then(|(program, _)| vizier_rules::milled_creature_action::decode(program))
        .is_some()
}

pub(super) fn begin(
    view: &MagicEngine,
    stack: ObjectId,
    controller: PlayerId,
    evaluation: &mut crate::state::ProgramEvaluation,
    cause: CauseRef,
    effects: &[super::evaluator::ProgramEffect],
) -> Result<Option<resolution_evaluation::Step>, EngineFault> {
    use super::evaluator::{CoreActionEffect, ProgramEffect};
    use crate::state::EvaluationRequest;

    let [
        ProgramEffect::CoreAction(CoreActionEffect::MillAllThenReturnEvenCreature {
            player,
            count,
        }),
    ] = effects
    else {
        return Ok(None);
    };
    if *player != controller
        || !view.rules_query().player_is_playing(controller)
        || !owns(view, evaluation)
        || !evaluation.requests.is_empty()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let StagedMillSelection {
        state,
        initial,
        events,
        candidates,
    } = MillSelectionBatch::new(view.rules_query(), *count)?
        .stage(view, stack, controller, cause)?;
    if !candidates.is_empty() {
        evaluation
            .requests
            .push_back(EvaluationRequest::ObjectSelection(selection(
                controller, candidates,
            )));
    }
    Ok(Some(resolution_evaluation::Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    }))
}

fn selection(
    player: PlayerId,
    candidates: Vec<ObjectId>,
) -> crate::state::ObjectSelectionInstruction {
    crate::state::ObjectSelectionInstruction {
        player,
        candidates,
        count: 1,
        library_owner: None,
        by_chance: false,
        test: None,
        search: false,
        policy: vizier_rules::LibrarySelectionPolicy {
            require_count: true,
            ordered: false,
        },
    }
}

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;

/// Public rows from the one journal batch attributed to this resolving ability.
/// Private destinations and private starting identities are never disclosed.
pub(super) struct CommittedMill {
    pub(super) stack: ObjectId,
    pub(super) player: PlayerId,
    pub(super) public_arrivals: Vec<ObjectId>,
}

pub(super) fn committed(engine: &MagicEngine) -> Result<Option<CommittedMill>, EngineFault> {
    use crate::state::EvaluationRequest;
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(evaluation) = cursor
        .evaluation
        .as_ref()
        .filter(|evaluation| owns(engine, evaluation))
    else {
        return Ok(None);
    };
    let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
        return Ok(None);
    };
    let stack = cursor.subject.object_opt().ok_or(INVALID)?;
    let query = engine.rules_query();
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(INVALID)?;
    let count = usize::from(vizier_rules::milled_creature_action::decode(program).ok_or(INVALID)?);
    let source = RulesSource::Object(ObjectReference::Live(stack));
    // Each library with the number of cards that its owner mills.
    let libraries = query
        .active_game()
        .players
        .keys()
        .copied()
        .filter(|player| query.player_is_playing(*player))
        .map(|player| {
            let window = crate::game::counted_replacement::milled_cards(query, player, count)?;
            Ok((query.location(ZoneKind::Library, Some(player)), window))
        })
        .collect::<Result<BTreeMap<_, _>, EngineFault>>()?;
    let batch = engine
        .batches()
        .iter()
        .rev()
        .find(|batch| {
            batch.command == cursor.meta.command_id
                && batch.actor == cursor.meta.actor
                && batch.events.iter().any(|event| {
                    event.provenance.source == source
                        && matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
                    if batch.transitions.iter().any(|transition|
                        libraries.contains_key(&transition.from.location)))
                })
        })
        .ok_or(INVALID)?;
    let mut prefixes = batch.events.iter().filter(|event| {
        event.provenance.source == source
            && matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
                if batch.transitions.iter().any(|transition|
                    libraries.contains_key(&transition.from.location)))
    });
    let prefix = prefixes.next().ok_or(INVALID)?;
    if prefixes.next().is_some() {
        return Err(INVALID);
    }
    let events = std::slice::from_ref(prefix);
    let mut origins = BTreeMap::new();
    let mut visits = BTreeMap::<_, usize>::new();
    for transition in transitions(events) {
        let library = transition.from.location;
        let Some(window) = libraries.get(&library) else {
            return Err(INVALID);
        };
        if origins.insert(transition.old_object, library).is_some()
            || origins.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        {
            return Err(INVALID);
        }
        let seen = visits.entry(library).or_default();
        *seen += 1;
        if *seen > *window {
            return Err(INVALID);
        }
    }
    let public_arrivals = MillSelectionBatch {
        origins,
        moves: Vec::new(),
    }
    .public_arrivals(query, events)?;
    let rebuilt = rebuild_from_public(engine, stack, request.player, &public_arrivals)?;
    if !crate::game::resolution_evaluation::same_read(engine, &rebuilt, evaluation) {
        return Err(INVALID);
    }
    Ok(Some(CommittedMill {
        stack,
        player: request.player,
        public_arrivals,
    }))
}

pub(super) fn validate_committed(engine: &MagicEngine) -> Result<(), EngineFault> {
    committed(engine).map(drop)
}

/// Replay just the verified instruction's typed operands, without milling.
/// The containing view's authenticated batch discloses the public arrivals.
pub(super) fn rebuild_from_public(
    engine: &MagicEngine,
    stack: ObjectId,
    player: PlayerId,
    arrivals: &[ObjectId],
) -> Result<crate::state::ProgramEvaluation, EngineFault> {
    use crate::state::EvaluationRequest;

    let query = engine.rules_query();
    if !query.is_resolving_object(stack)
        || !query.player_is_playing(player)
        || arrivals.is_empty()
        || arrivals.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(INVALID);
    }
    let mut evaluation = resolution_evaluation::rebuild_milled_selection(engine, stack, player)?;
    let unique: BTreeSet<_> = arrivals.iter().copied().collect();
    if unique.len() != arrivals.len()
        || unique.iter().any(|id| {
            !query
                .object(*id)
                .is_some_and(|card| public_card(query, *id, card.location))
        })
    {
        return Err(INVALID);
    }
    let candidates = eligible_creatures(query, unique.into_iter().collect(), player)?;
    if candidates.is_empty() {
        return Err(INVALID);
    }
    evaluation
        .requests
        .push_back(EvaluationRequest::ObjectSelection(selection(
            player, candidates,
        )));
    Ok(evaluation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::test_support::move_to_zone;
    use crate::state::{
        RegionPlacement, RuleTag, RulesSource, ZoneChangeContext, propose_zone_changes,
    };
    use crate::{CardPack, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
    use vizier_core::{ActorId, ClientCommandId, MatchId};

    #[test]
    fn each_players_mill_keeps_only_its_own_public_even_creature_successors() {
        let pack = CardPack::from_json_lines(concat!(
            r#"{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2"}"#,
            "\n",
            r#"{"oracle_id":"2f5bf099-2e01-4e1c-9ebf-0ce0ac66939e","name":"Centaur Courser","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Centaur Warrior","power":"3","toughness":"3"}"#,
            "\n",
            r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)"}"#,
        ))
        .unwrap();
        let bear = pack.id_for_name("Grizzly Bears").unwrap();
        let courser = pack.id_for_name("Centaur Courser").unwrap();
        let forest = pack.id_for_name("Forest").unwrap();
        let a = PlayerId(1);
        let b = PlayerId(2);
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId([241; 16]),
            [241; 32],
            pack,
            [
                (a, vec![bear, bear, forest, courser]),
                (b, vec![bear, bear]),
            ],
            0,
        )
        .unwrap();
        let old_bear = engine
            .objects_in(engine.location(ZoneKind::Library, Some(a)))
            .iter()
            .find(|id| engine.card_definition(**id) == Some(bear))
            .copied()
            .unwrap();
        move_to_zone(
            &mut engine,
            old_bear,
            ZoneKind::Graveyard,
            Some(a),
            ObjectRole::ZoneCard,
            1,
        );
        let old_bear = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(a)))[0];
        let plan = MillSelectionBatch::new(engine.rules_query(), 4).unwrap();
        assert_eq!(
            plan.moves.len(),
            5,
            "short libraries contribute all their cards"
        );
        let exile = engine.location(ZoneKind::Exile, None);
        let hand = engine.location(ZoneKind::Hand, Some(b));
        let mut b_index = 0;
        let moves = plan
            .moves
            .iter()
            .cloned()
            .map(|proposal| {
                if plan.origins[&proposal.object] != engine.location(ZoneKind::Library, Some(b)) {
                    return proposal;
                }
                let destination = if b_index == 0 { exile } else { hand };
                b_index += 1;
                ZoneChangeRequest::move_to(
                    proposal.object,
                    engine.state.root_game,
                    destination,
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
            })
            .collect::<Vec<_>>();
        let transition = propose_zone_changes(
            &engine.state,
            &ZoneChangeContext {
                catalog: engine.pack.catalog(),
                characteristic_rules: &engine.characteristic_rules,
            },
            &moves,
        )
        .unwrap();
        let outcome = engine.commit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(2),
                actor: ActorId(1),
                player: a,
                base_revision: engine.state.revision(),
                origin: CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(999)),
            vec![MagicEventKind::ZoneChanged(transition)],
        );
        let MagicOutcome::Committed(committed) = outcome else {
            panic!("{outcome:?}")
        };
        let result = plan
            .even_creature_arrivals(engine.rules_query(), &committed.events, PlayerId(1))
            .unwrap();
        assert_eq!(result.len(), 2);
        assert!(
            !result.contains(&old_bear),
            "a preexisting copy is unrelated"
        );
        assert!(
            result
                .iter()
                .all(|object| engine.card_definition(*object) == Some(bear))
        );
        assert!(
            result.contains(&engine.objects_in(exile)[0]),
            "public exile is reachable"
        );
        assert!(
            !result.contains(&engine.objects_in(hand)[0]),
            "hidden hand is not"
        );
        let query = engine.rules_query();
        assert!(enter_selected(query, b, &result, None).is_err());
        assert!(enter_selected(query, b, &result, Some(old_bear)).is_err());
        assert!(enter_selected(query, b, &[], None).is_ok());
        let chosen = engine.objects_in(exile)[0];
        let enter = enter_selected(query, b, &result, Some(chosen)).unwrap();
        assert_eq!(enter.zone_change_batches[0][0].object, chosen);
    }
}
