//! Exile successors are identified by the canonical move batch before a pile is randomized.
use crate::game::command::{InitialMutation, conditional_zone_move_successor, faulted};
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::resolve::InstantResolutionEffects;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CardSubstrate, CauseRef, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement,
    RegionRandomSelectionEvent, RegionReorderEvent, RuleTag, RulesSource, TargetRef,
    ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [ProgramEffect::CoreAction(effect)] = effects else {
        return None;
    };
    let plan = if let CoreActionEffect::CloakTargetAndLibrary {
        target,
        player,
        count,
        tapped,
    } = effect
    {
        let mut objects = Vec::new();
        if let TargetRef::Object(object) = target {
            objects.push(*object);
        }
        objects.extend(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(*player)))
                .iter()
                .rev()
                .take(usize::from(*count))
                .copied(),
        );
        let arrival = Arrival::cloaked(*player, *tapped);
        plan(engine, meta, stack, &objects, arrival)
    } else if let CoreActionEffect::ManifestPile { objects, player } = effect {
        // A card that left its zone is not moved (rule 609.3).
        let objects = objects
            .iter()
            .filter_map(|reference| match reference {
                ObjectReference::Live(object) => Some(*object),
                ObjectReference::LastKnown(_) => None,
            })
            .filter(|object| engine.state.objects().get(*object).is_some())
            .collect::<Vec<_>>();
        let arrival = Arrival {
            player: *player,
            tapped: false,
            rule: crate::game::manifest::MANIFEST_FACE_DOWN,
        };
        plan(engine, meta, stack, &objects, arrival)
    } else {
        return None;
    };
    Some(match plan {
        Ok((effects, middle)) => crate::game::library_top_exile::finish_resolution_with_middle(
            meta, stack, engine, effects, middle,
        ),
        Err(error) => faulted(error),
    })
}

/// How the cards of a shuffled pile enter the battlefield.
#[derive(Clone, Copy)]
pub(super) struct Arrival {
    player: PlayerId,
    tapped: bool,
    rule: RuleTag,
}

impl Arrival {
    pub(super) fn cloaked(player: PlayerId, tapped: bool) -> Self {
        Self {
            player,
            tapped,
            rule: crate::game::cloak::CLOAK_FACE_DOWN,
        }
    }
}

pub(super) fn plan(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    objects: &[ObjectId],
    arrival: Arrival,
) -> Result<(InstantResolutionEffects, Vec<MagicEventKind>), EngineFault> {
    let exile = engine.location(ZoneKind::Exile, None);
    let requests = objects
        .iter()
        .copied()
        .map(|object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                exile,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_face_down(Some(crate::game::face_down_cast::FACE_DOWN_EXILED_CARD))
            .with_cast_method(None)
        })
        .collect::<Vec<_>>();
    let source = RulesSource::Object(ObjectReference::Live(stack));
    let (state, events) = engine.preview_initial_mutations(
        &engine.state,
        source,
        CauseRef::Command(meta.command_id),
        vec![InitialMutation::ZoneChanges(requests.clone())],
    )?;
    let mut staged = engine.clone();
    staged.state = state;
    let mut pile = requests
        .iter()
        .filter_map(|request| conditional_zone_move_successor(&events, request, false))
        .filter(|object| {
            staged
                .state
                .objects()
                .get(*object)
                .and_then(|state| state.representation.card_like())
                .is_some_and(|card| matches!(card.substrate, CardSubstrate::Components { .. }))
        })
        .collect::<Vec<_>>();
    let mut middle = Vec::new();
    if pile.len() > 1 {
        let before = staged.state.rng;
        let (randomized, after, draws) =
            crate::game::random_discard::select(pile.clone(), pile.len(), before)?;
        middle.push(MagicEventKind::RegionRandomSelection(Box::new(
            RegionRandomSelectionEvent {
                game: staged.state.active_game_id(),
                region: exile.region,
                candidates: pile.clone(),
                selected: randomized.clone(),
                rng_before: before,
                rng_after: after,
                draws,
            },
        )));
        let region = staged
            .active_game()
            .regions
            .get(exile.region)
            .ok_or(EngineFault::ZoneChange)?;
        let mut order = region
            .loose_objects
            .iter()
            .copied()
            .filter(|object| !pile.contains(object))
            .collect::<Vec<_>>();
        order.extend(randomized.iter().copied());
        middle.push(MagicEventKind::RegionReordered(RegionReorderEvent {
            game: staged.state.active_game_id(),
            region: exile.region,
            before: region.loose_objects.to_vec(),
            after: order,
            affected: pile,
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region
                .identity_epoch
                .checked_add(1)
                .ok_or(EngineFault::ZoneChange)?,
        }));
        pile = randomized;
    }
    let mut returning = Vec::new();
    crate::game::manifest::plan_exiled_cards(
        staged.rules_query(),
        &pile
            .into_iter()
            .map(ObjectReference::Live)
            .collect::<Vec<_>>(),
        arrival.player,
        arrival.rule,
        arrival.tapped,
        &mut middle,
        &mut returning,
    )?;
    Ok((
        InstantResolutionEffects {
            mutations: crate::game::resolution_evaluation::resolution_prefix(engine, stack).before,
            before_zone_change_batches: vec![requests],
            requests: returning,
            ..Default::default()
        },
        middle,
    ))
}
