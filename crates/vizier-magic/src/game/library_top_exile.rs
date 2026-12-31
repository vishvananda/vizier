//! Resolution support for top-library exile effects.

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::in_flight::{InFlightStage, InFlightSubject};
use super::query::{AbilityTargetQueries, RulesQuery};
use super::resolve::{InstantResolutionEffects, start_resolving, stop_resolving};
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
};
use crate::state::{
    EffectKind, EffectState, MagicEventKind, ObjectLocation, ObjectReference, ObjectRole,
    RegionRandomSelectionEvent, RegionReorderEvent, RuleQueryEffect, RuleQueryKind, RuleTag,
    RulesSource, StackAbilityState, TypedValue, ZoneKind,
};

/// Permission to play a card moved from the top of the library. The capture
/// identifies the immediate predecessor of the allowed exile incarnation.
pub(super) const PLAY_EXILED_CARD: RuleTag = RuleTag(116_005);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RandomChoice {
    controller: PlayerId,
    library: ObjectLocation,
    count: u16,
}

#[derive(Clone, Copy)]
struct RandomExileResolution {
    choice: RandomChoice,
    destination: ObjectLocation,
    look: u16,
    count: u16,
    reorder_player: PlayerId,
    reorder_region: ObjectLocation,
    subject: InFlightSubject,
}

pub(super) fn handles(effects: &[ProgramEffect]) -> bool {
    matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::WarpExileSource { .. }
                | CoreActionEffect::ExileTopForPlay { .. }
                | CoreActionEffect::RegisterTopExilePlayGrant { .. }
        )] | [
            ProgramEffect::CoreAction(CoreActionEffect::RandomlyExileTopCards { .. }),
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop { .. }),
        ]
    )
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &crate::state::SpellState,
    effects: &[ProgramEffect],
) -> MagicOutcome {
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::ExileTopForPlay {
                player,
                count,
                maximum,
                duration,
            }),
        ] => resolve_exile_top_card_for_play(
            engine,
            meta,
            stack_object,
            *player,
            (*count, *maximum),
            duration,
            spell.program,
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::RandomlyExileTopCards {
                player,
                source,
                destination,
                look,
                count,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player: reorder_player,
                region,
                count: reorder_count,
                destination: None,
            }),
        ] => resolve_random_exile_top_cards(
            engine,
            meta,
            stack_object,
            RandomExileResolution {
                choice: RandomChoice {
                    controller: *player,
                    library: *source,
                    count: *reorder_count,
                },
                destination: *destination,
                look: *look,
                count: *count,
                reorder_player: *reorder_player,
                reorder_region: *region,
                subject: InFlightSubject::ResolutionSpell(stack_object),
            },
        ),
        _ => faulted(EngineFault::ProgramEvaluation),
    }
}

pub(super) fn resolve_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> MagicOutcome {
    match effects {
        [ProgramEffect::CoreAction(CoreActionEffect::WarpExileSource { target })] => {
            super::warp_exile::resolve(engine, meta, stack_object, ability, target)
        }
        [ProgramEffect::CoreAction(CoreActionEffect::RegisterTopExilePlayGrant { player })] => {
            super::top_exile_grant::resolve(engine, meta, stack_object, ability, *player)
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::ExileTopForPlay {
                player,
                count,
                maximum,
                duration,
            }),
        ] => resolve_exile_top_card_for_play(
            engine,
            meta,
            stack_object,
            *player,
            (*count, *maximum),
            duration,
            ability.program,
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::RandomlyExileTopCards {
                player,
                source,
                destination,
                look,
                count,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player: reorder_player,
                region,
                count: reorder_count,
                destination: None,
            }),
        ] => resolve_random_exile_top_cards(
            engine,
            meta,
            stack_object,
            RandomExileResolution {
                choice: RandomChoice {
                    controller: *player,
                    library: *source,
                    count: *reorder_count,
                },
                destination: *destination,
                look: *look,
                count: *count,
                reorder_player: *reorder_player,
                reorder_region: *region,
                subject: InFlightSubject::ResolutionAbility(stack_object),
            },
        ),
        _ => faulted(EngineFault::ProgramEvaluation),
    }
}

fn resolve_exile_top_card_for_play(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    (count, maximum): (i64, u16),
    duration: &vizier_rules::DurationKind,
    program: vizier_content_magic::ProgramId,
) -> MagicOutcome {
    let cards_left = engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .len();
    let actual = u64::try_from(count)
        .ok()
        .and_then(|requested| u16::try_from(requested.min(cards_left as u64)).ok())
        .filter(|actual| *actual <= maximum);
    let Some(actual) = actual else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let moves = match top_exile_moves(engine, player, actual) {
        Ok(moves) => moves,
        Err(error) => return faulted(error),
    };
    let Ok(ids) = engine
        .state
        .effects()
        .next_ids_with_limit(moves.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
    else {
        return faulted(EngineFault::EffectIdentity);
    };
    let mut mutations = vec![start_resolving(engine, stack_object)];
    for (movement, id) in moves.iter().zip(ids) {
        let reference = ObjectReference::Live(movement.object);
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(reference.clone()),
            controller: Some(player),
            created_at: engine.rules_query().next_timestamp(),
            duration: super::effect_creation::effect_duration(
                engine.rules_query(),
                duration.clone(),
                &reference,
                player,
            ),
            program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: PLAY_EXILED_CARD,
                predicate: None,
                priority: 0,
            }),
            captured: vec![TypedValue::Object(reference)],
        })));
    }
    finish_resolution_instant(
        meta,
        stack_object,
        engine,
        InstantResolutionEffects {
            mutations,
            before_zone_change_batches: vec![moves],
            ..InstantResolutionEffects::default()
        },
    )
}

/// Propose moves for the available top cards in order. A resolving play
/// effect takes its candidates from the committed transitions for this batch.
pub(super) fn top_exile_moves(
    engine: &MagicEngine,
    player: PlayerId,
    count: u16,
) -> Result<Vec<crate::state::ZoneChangeRequest>, EngineFault> {
    let source = engine.location(ZoneKind::Library, Some(player));
    let destination = engine.location(ZoneKind::Exile, None);
    engine
        .objects_in(source)
        .iter()
        .rev()
        .take(usize::from(count))
        .map(|&object| {
            super::zone_move::plan(
                engine.rules_query(),
                &crate::state::TargetRef::Object(object),
                destination,
                player,
            )
            .ok()
            .flatten()
            .ok_or(EngineFault::ZoneChange)
        })
        .collect()
}

fn resolve_random_exile_top_cards(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    resolution: RandomExileResolution,
) -> MagicOutcome {
    let RandomExileResolution {
        choice,
        destination,
        look,
        count,
        reorder_player,
        reorder_region,
        subject,
    } = resolution;
    if choice.controller != reorder_player
        || choice.library != engine.location(ZoneKind::Library, Some(choice.controller))
        || reorder_region != choice.library
        || destination != engine.location(ZoneKind::Exile, None)
        || count != choice.count
        || count > look
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let top = engine
        .objects_in(choice.library)
        .iter()
        .rev()
        .take(usize::from(look))
        .copied()
        .collect::<Vec<_>>();
    let source = RulesSource::Object(ObjectReference::Live(stack_object));
    let mut before = vec![start_resolving(engine, stack_object)];
    match super::library_inspection::mutations(
        engine.rules_query(),
        &source,
        choice.controller,
        choice.controller,
        look,
    ) {
        Ok(inspections) => before.extend(inspections),
        Err(error) => return faulted(error),
    }
    let selected_count = usize::from(count).min(top.len());
    if selected_count == 0 {
        return finish_resolution_instant(
            meta,
            stack_object,
            engine,
            InstantResolutionEffects {
                mutations: before,
                ..InstantResolutionEffects::default()
            },
        );
    }
    let rng_before = engine.state.rng;
    let Ok((selected, rng_after, draws)) =
        super::random_discard::select(top.clone(), selected_count, rng_before)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let selection = MagicEventKind::RegionRandomSelection(Box::new(RegionRandomSelectionEvent {
        game: engine.state.active_game_id(),
        region: choice.library.region,
        candidates: top.clone(),
        selected: selected.clone(),
        rng_before,
        rng_after,
        draws,
    }));
    let requests = selected
        .iter()
        .map(|object| {
            super::zone_move::plan(
                engine.rules_query(),
                &crate::state::TargetRef::Object(*object),
                destination,
                choice.controller,
            )
        })
        .collect::<Result<Vec<_>, _>>()
        .and_then(|requests| {
            requests
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .ok_or(EngineFault::ZoneChange)
        });
    let Ok(requests) = requests else {
        return faulted(EngineFault::ZoneChange);
    };
    let candidates = top
        .into_iter()
        .filter(|object| !selected.contains(object))
        .collect::<Vec<_>>();
    let remaining = candidates.clone();
    if remaining.is_empty() {
        before.push(selection);
        return finish_resolution_instant(
            meta,
            stack_object,
            engine,
            InstantResolutionEffects {
                mutations: before,
                before_zone_change_batches: vec![requests],
                ..InstantResolutionEffects::default()
            },
        );
    }
    engine.commit_resolution_pause(
        meta,
        source,
        BoundaryPlan {
            before,
            middle: vec![selection],
            middle_zone_change_batches: vec![requests],
            ..BoundaryPlan::default()
        },
        ResolutionDecision {
            subject,
            player: choice.controller,
            stage: InFlightStage::ObjectChoice {
                candidates: remaining,
                chosen: Vec::new(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}

pub(super) fn handles_object_choice(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    random_choice(engine.rules_query(), stack_object).is_some()
}

pub(super) fn decision_player<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<PlayerId> {
    Some(random_choice(engine.into(), stack_object)?.controller)
}

/// The random exile has already committed. Only the surviving inspected top
/// window is reordered; reconstructing this stage must never draw RNG again.
pub(super) fn current_inspected_order(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object_opt() != Some(stack_object)
        || !matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
        || !engine.rules_query().is_resolving_object(stack_object)
    {
        return None;
    }
    let choice = random_choice(engine.rules_query(), stack_object)?;
    let cards = engine
        .objects_in(choice.library)
        .iter()
        .rev()
        .take(usize::from(choice.count))
        .copied()
        .collect::<Vec<_>>();
    (!cards.is_empty()).then_some((choice.controller, choice.controller, cards))
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let (_, _, cards) = current_inspected_order(engine, stack_object)?;
    if chosen.len() >= cards.len()
        || chosen
            .iter()
            .enumerate()
            .any(|(index, card)| !cards.contains(card) || chosen[..index].contains(card))
    {
        return None;
    }
    Some(
        cards
            .into_iter()
            .filter(|card| !chosen.contains(card))
            .collect(),
    )
}

pub(super) fn visible_region_objects(
    engine: &MagicEngine,
    stack_object: ObjectId,
    region: crate::state::RegionId,
) -> Option<Vec<ObjectId>> {
    let (viewer, _, mut cards) = current_inspected_order(engine, stack_object)?;
    (region == engine.location(ZoneKind::Library, Some(viewer)).region).then(|| {
        cards.reverse();
        cards
    })
}

fn random_choice(engine: RulesQuery<'_>, stack_object: ObjectId) -> Option<RandomChoice> {
    if let Some(spell) = engine.stack_spell(stack_object) {
        let ability = engine.spell_ability(stack_object)?;
        let (program, verification) = engine.pack.verified_program(spell.program)?;
        let parameters = super::resolve::spell_program_inputs(
            program,
            ability,
            &spell.choices,
            spell.controller,
        )?;
        let effects = super::evaluator::evaluate_verified(
            &AbilityTargetQueries {
                observation: crate::game::query::TargetObservation::default(),
                query: engine,
                ability: ability.id,
                groups: &ability.targets,
                choices: &spell.choices,
                source_controller: spell.controller,
                source: ObjectReference::Live(stack_object),
                variables: Some(&spell.choices.variables),
                settled: None,
            },
            engine.pack.ruleset(),
            program,
            verification,
            parameters,
        )
        .ok()?;
        return random_choice_from_effects(engine, &effects);
    }
    let ObjectRole::StackAbility(ability) = &engine.object(stack_object)?.role else {
        return None;
    };
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine,
        ability,
        definition,
        true,
        None,
        &ability.choices,
    )
    .ok()?;
    random_choice_from_effects(engine, &effects)
}

fn random_choice_from_effects(
    engine: RulesQuery<'_>,
    effects: &[ProgramEffect],
) -> Option<RandomChoice> {
    let [
        ProgramEffect::CoreAction(CoreActionEffect::RandomlyExileTopCards {
            player,
            source,
            destination,
            look,
            count,
        }),
        ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
            player: reorder_player,
            region,
            count: reorder_count,
            destination: None,
        }),
    ] = effects
    else {
        return None;
    };
    (*player == *reorder_player
        && *source == engine.location(ZoneKind::Library, Some(*player))
        && *region == *source
        && *destination == engine.location(ZoneKind::Exile, None)
        && *count == *reorder_count
        && *count <= *look)
        .then_some(RandomChoice {
            controller: *player,
            library: *source,
            count: *reorder_count,
        })
}

fn finish_random_order(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    order: &[ObjectId],
) -> MagicOutcome {
    let query = engine.rules_query();
    let library = engine.location(ZoneKind::Library, Some(player));
    let Some(region) = query.active_game().regions.get(library.region) else {
        return faulted(EngineFault::ZoneChange);
    };
    let before = region.loose_objects.clone();
    let top = before
        .iter()
        .rev()
        .take(order.len())
        .copied()
        .collect::<Vec<_>>();
    if top.len() != order.len()
        || order.iter().any(|object| !top.contains(object))
        || order
            .iter()
            .enumerate()
            .any(|(index, object)| order[..index].contains(object))
    {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut mutations = Vec::new();
    if !order.is_empty() {
        let mut after = before[..before.len() - order.len()].to_vec();
        after.extend(order.iter().rev().copied());
        let Some(after_identity_epoch) = region.identity_epoch.checked_add(1) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        mutations.push(MagicEventKind::RegionReordered(RegionReorderEvent {
            game: query.address().game,
            region: library.region,
            before: before.to_vec(),
            after,
            affected: order.to_vec(),
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch,
        }));
    }
    if !order.is_empty() {
        match super::knowledge::objects_mutation(
            query,
            &RulesSource::Object(ObjectReference::Live(stack_object)),
            player,
            order,
        ) {
            Ok(Some(knowledge)) => mutations.push(knowledge),
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    finish_resolution_instant(
        meta,
        stack_object,
        engine,
        InstantResolutionEffects {
            mutations,
            ..InstantResolutionEffects::default()
        },
    )
}

pub(super) fn finish_resolution_instant(
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    engine: &mut MagicEngine,
    effects: InstantResolutionEffects,
) -> MagicOutcome {
    finish_resolution_with_middle(meta, stack_object, engine, effects, Vec::new())
}

/// Finish a resolving spell or ability that records events between the moves
/// made before them and its own moves.
pub(super) fn finish_resolution_with_middle(
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    engine: &mut MagicEngine,
    effects: InstantResolutionEffects,
    middle: Vec<crate::state::MagicEventKind>,
) -> MagicOutcome {
    if !matches!(
        engine
            .state
            .objects()
            .get(stack_object)
            .map(|object| &object.role),
        Some(ObjectRole::StackAbility(_))
    ) {
        return engine.finish_instant_with_middle(meta, stack_object, effects, middle);
    }
    let mut zone_change_batches = Vec::new();
    if !effects.requests.is_empty() {
        zone_change_batches.push(effects.requests);
    }
    zone_change_batches.push(vec![crate::state::ZoneChangeRequest::retire(stack_object)]);
    let mut after = effects.after;
    after.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: effects.mutations,
            before_zone_change_batches: effects.before_zone_change_batches,
            middle,
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: effects.library_edits,
            ordered_draws: Vec::new(),
            draws: effects.draws,
            random_discards: effects.random_discards,
            zone_change_batches,
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: ObjectId,
    candidates: &[ObjectId],
    chosen: &[ObjectId],
    in_flight: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    if !candidates.contains(&selected) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    if chosen
        .iter()
        .enumerate()
        .any(|(index, object)| chosen[..index].contains(object))
    {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut ordered = chosen.to_vec();
    ordered.push(selected);
    let remaining = candidates
        .iter()
        .copied()
        .filter(|object| !ordered.contains(object))
        .collect::<Vec<_>>();
    if remaining.is_empty() {
        return finish_random_order(
            engine,
            meta,
            stack_object,
            in_flight.decision_player,
            &ordered,
        );
    }
    let continue_choice = match in_flight.subject {
        InFlightSubject::ResolutionAbility(_) => in_flight.continue_ability_object_choice(
            stack_object,
            in_flight.decision_player,
            remaining.clone(),
            ordered,
        ),
        InFlightSubject::ResolutionSpell(_) => in_flight.continue_spell_resolution_object_choice(
            stack_object,
            in_flight.decision_player,
            remaining.clone(),
            ordered,
        ),
        _ => Err(EngineFault::InvalidInFlightCursor),
    };
    if let Err(error) = continue_choice {
        return faulted(error);
    }
    let player = in_flight.decision_player;
    MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
        id: in_flight.decision,
        player,
        authority: super::controlled_play::resolving_spell_authority(
            engine.rules_query(),
            player,
            stack_object,
        )
        .or_else(|| engine.decision_authority(player))
        .expect("validated random-library decision player"),
        source: stack_object,
        expected_revision: in_flight.decision_revision,
        candidates: remaining,
    })
}
