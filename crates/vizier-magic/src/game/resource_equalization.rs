use crate::game::in_flight::suspend_object_group_choice;
use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, faulted};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{
    EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{
    DiscardCause, ObjectRole, RegionPlacement, SpellState, ZoneChangeRequest, ZoneKind,
    ZoneMoveReason,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Lands,
    Hands,
    Creatures,
}

enum Progress {
    Choice {
        player: PlayerId,
        spec: ObjectGroupChoiceSpec,
        prior_public: Vec<(PlayerId, Vec<ObjectId>)>,
    },
    DiscardPlacement {
        player: PlayerId,
        source: ObjectId,
        cards: Vec<ObjectId>,
    },
    Complete(Vec<Vec<ZoneChangeRequest>>),
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    _spell: &SpellState,
    players: &[PlayerId],
    maximum: u16,
) -> MagicOutcome {
    let Ok(expected_players) = action_players(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if players != expected_players || maximum != action_maximum(engine, stack_object).unwrap_or(0) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    match plan(engine, stack_object) {
        Ok(Progress::Choice { player, spec, .. }) => {
            suspend(engine, meta, stack_object, player, spec)
        }
        Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
        }) => super::discard_replacement::suspend(engine, meta, player, source, cards),
        Ok(Progress::Complete(batches)) => finish(engine, meta, stack_object, batches),
        Err(error) => faulted(error),
    }
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    match plan(engine, stack_object).ok()? {
        Progress::Choice { player, spec, .. } => Some((player, spec)),
        Progress::DiscardPlacement { .. } | Progress::Complete(_) => None,
    }
}

pub(super) fn current_discard_placement(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectId, Vec<ObjectId>)> {
    match plan(engine, stack_object).ok()? {
        Progress::DiscardPlacement {
            player,
            source,
            cards,
        } => Some((player, source, cards)),
        Progress::Choice { .. } | Progress::Complete(_) => None,
    }
}

pub(super) fn prior_public_selections(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<(PlayerId, Vec<ObjectId>)>> {
    match plan(engine, stack_object).ok()? {
        Progress::Choice { prior_public, .. } => Some(prior_public),
        Progress::DiscardPlacement { .. } | Progress::Complete(_) => None,
    }
}

pub(super) fn is_spell(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    let Some(object) = engine.state.objects().get(stack_object) else {
        return false;
    };
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    engine
        .pack
        .catalog()
        .program(spell.program)
        .is_some_and(|program| {
            super::program_action::contains(
                &program.operations,
                ActionKind::EqualizeLandHandCreatureCounts,
            )
        })
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    super::in_flight::resume_spell_object_group(engine, meta, command, current_choice)
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    let stack_object = engine
        .in_flight
        .as_ref()
        .and_then(|in_flight| {
            matches!(in_flight.stage, InFlightStage::ObjectGroupChoice { .. })
                .then_some(in_flight.subject)
        })
        .and_then(|subject| match subject {
            InFlightSubject::ResolutionSpell(object) => Some(object),
            _ => None,
        })?;
    matches!(plan(engine, stack_object), Ok(Progress::Complete(_)))
        .then(|| engine.in_flight.take())
        .flatten()
}

fn plan(engine: &MagicEngine, stack_object: ObjectId) -> Result<Progress, EngineFault> {
    plan_with_choice_players(engine, stack_object, |_| {}, |_| {})
}

/// Replay the same production plan to identify the subjects of retained answers.
/// Subjects are not inferred from ownership or from the current chooser.
pub(super) fn prior_choice_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<PlayerId>> {
    let mut players = Vec::new();
    plan_with_choice_players(engine, stack_object, |player| players.push(player), |_| {}).ok()?;
    Some(players)
}

/// Identify consumed placement subjects through the same production plan.
pub(super) fn prior_placement_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<PlayerId>> {
    let mut subjects = Vec::new();
    plan_with_choice_players(engine, stack_object, |_| {}, |player| subjects.push(player)).ok()?;
    Some(subjects)
}

fn plan_with_choice_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
    mut record_player: impl FnMut(PlayerId),
    mut record_placement: impl FnMut(PlayerId),
) -> Result<Progress, EngineFault> {
    if !is_spell(engine, stack_object) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let players = action_players(engine, stack_object)?;
    let selections = engine
        .in_flight
        .as_ref()
        .map(|in_flight| in_flight.object_group_selections.as_slice())
        .unwrap_or_default();
    let mut selection_index = 0_usize;
    let mut removed_lands = BTreeSet::new();
    let mut batches = Vec::new();

    for stage in [Stage::Lands, Stage::Hands, Stage::Creatures] {
        let candidates = players
            .iter()
            .copied()
            .map(|player| {
                candidates(engine, stage, player, &removed_lands).map(|objects| (player, objects))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let minimum = candidates
            .iter()
            .map(|(_, objects)| objects.len())
            .min()
            .ok_or(EngineFault::ProgramEvaluation)?;
        let mut selected_for_stage = Vec::new();
        let mut prior_public = Vec::new();
        for (player, objects) in candidates {
            let remove = objects.len().saturating_sub(minimum);
            if remove == 0 {
                continue;
            }
            let exact = u32::try_from(remove).map_err(|_| EngineFault::ProgramEvaluation)?;
            let spec = ObjectGroupChoiceSpec {
                source: Some(stack_object),
                kind: match stage {
                    Stage::Hands => ObjectGroupChoiceKind::CleanupDiscard,
                    Stage::Lands | Stage::Creatures => ObjectGroupChoiceKind::SacrificePermanents,
                },
                minimum: exact,
                maximum: exact,
                ordered: false,
                candidates: objects,
            };
            let Some(selection) = selections.get(selection_index) else {
                return Ok(Progress::Choice {
                    player,
                    spec,
                    prior_public,
                });
            };
            validate_selection(selection, &spec)?;
            record_player(player);
            selection_index = selection_index
                .checked_add(1)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            let selected = selection.objects.clone();
            if stage != Stage::Hands {
                prior_public.push((player, selected.clone()));
            }
            selected_for_stage.extend(selected);
        }
        if stage == Stage::Lands {
            removed_lands.extend(selected_for_stage.iter().copied());
        }
        let requests = selected_for_stage
            .into_iter()
            .map(|object| request(engine, stage, object))
            .collect::<Result<Vec<_>, _>>()?;
        if !requests.is_empty() {
            batches.push(requests);
        }
        if stage == Stage::Hands {
            let preview = BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix: Vec::new(),
                before: Vec::new(),
                before_zone_change_batches: batches.clone(),
                middle: Vec::new(),
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                ordered_draws: Vec::new(),
                draws: Vec::new(),
                random_discards: Vec::new(),
                zone_change_batches: Vec::new(),
                post_zone_change_library_edits: Vec::new(),
                after: Vec::new(),
                mana_activations: Vec::new(),
            };
            match super::discard_replacement::plan_with_placement_players(
                engine,
                preview,
                &mut record_placement,
            )? {
                super::discard_replacement::DiscardReplacementPlan::Choice {
                    player,
                    source,
                    cards,
                    ..
                } => {
                    return Ok(Progress::DiscardPlacement {
                        player,
                        source,
                        cards,
                    });
                }
                super::discard_replacement::DiscardReplacementPlan::Complete(_) => {}
            }
        }
    }
    if selection_index != selections.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Progress::Complete(batches))
}

fn validate_selection(
    selection: &super::in_flight::ObjectGroupSelection,
    spec: &ObjectGroupChoiceSpec,
) -> Result<(), EngineFault> {
    let unique = selection.objects.iter().copied().collect::<BTreeSet<_>>();
    let count =
        u32::try_from(selection.objects.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    if !selection.choice.same_selection_domain(spec)
        || count != spec.minimum
        || unique.len() != selection.objects.len()
        || selection
            .objects
            .iter()
            .any(|object| !spec.candidates.contains(object))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

fn candidates(
    engine: &MagicEngine,
    stage: Stage,
    player: PlayerId,
    removed_lands: &BTreeSet<ObjectId>,
) -> Result<Vec<ObjectId>, EngineFault> {
    let mut objects = match stage {
        Stage::Hands => engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec(),
        Stage::Lands | Stage::Creatures => {
            let card_type = match stage {
                Stage::Lands => engine.pack.catalog().registries.card_types.id_for("Land"),
                Stage::Creatures => engine.pack.creature_type(),
                Stage::Hands => unreachable!(),
            }
            .ok_or(EngineFault::ProgramEvaluation)?;
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .filter(|object| !removed_lands.contains(object))
                .filter(|object| {
                    engine.state.objects().get(*object).is_some_and(|state| {
                        matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                    })
                })
                .filter(|object| {
                    engine.current_characteristics(*object).is_ok_and(|current| {
                        current.controller == Some(player)
                            && current.type_line.card_types.contains(&card_type)
                    })
                })
                .collect()
        }
    };
    objects.sort_unstable();
    Ok(objects)
}

fn request(
    engine: &MagicEngine,
    stage: Stage,
    object: ObjectId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let owner = engine.owner(object).ok_or(EngineFault::SpellOwner)?;
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    Ok(if stage == Stage::Hands {
        request.with_reason(ZoneMoveReason::Discard(DiscardCause::Effect))
    } else {
        request.with_reason(ZoneMoveReason::Sacrifice)
    })
}

fn action_maximum(engine: &MagicEngine, stack_object: ObjectId) -> Option<u16> {
    let object = engine.state.objects().get(stack_object)?;
    let ObjectRole::Spell(spell) = &object.role else {
        return None;
    };
    let program = engine.pack.catalog().program(spell.program)?;
    super::program_action::item_bound(
        &program.operations,
        ActionKind::EqualizeLandHandCreatureCounts,
    )
}

fn action_players(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Result<Vec<PlayerId>, EngineFault> {
    let maximum = action_maximum(engine, stack_object).ok_or(EngineFault::ProgramEvaluation)?;
    let players = engine.players_in_apnap_order();
    if players.len() > usize::from(maximum) {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(players)
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    suspend_object_group_choice(
        engine,
        meta,
        player,
        InFlightSubject::ResolutionSpell(stack_object),
        spec,
    )
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    batches: Vec<Vec<ZoneChangeRequest>>,
) -> MagicOutcome {
    engine.finish_instant(
        meta,
        stack_object,
        InstantResolutionEffects {
            mutations: vec![start_resolving(engine, stack_object)],
            before_zone_change_batches: batches,
            ..InstantResolutionEffects::default()
        },
    )
}
