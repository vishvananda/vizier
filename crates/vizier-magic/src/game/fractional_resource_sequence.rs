//! Each player loses, discards and sacrifices a rounded-up fraction of their
//! resources. Players choose in turn order, then each step happens
//! simultaneously before the next one starts (CR 101.4, 608.2c).

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted};
use super::in_flight::{InFlightAction, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{
    DiscardCause, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, SpellState,
    VariableId, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

#[path = "fractional_resource_boundaries.rs"]
mod boundaries;
pub(super) use boundaries::prepare as prepare_boundaries;

// Reserved for the committed prefix of this exact typed resolution. The
// spell's ordinary announcement variables use separate, linked slots.
const STAGE_RECEIPT: VariableId = VariableId(u32::MAX - 32_769);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Hands,
    Creatures,
    Lands,
}

impl Stage {
    fn current(spell: &SpellState) -> Result<Self, EngineFault> {
        match spell
            .choices
            .variables
            .get(&STAGE_RECEIPT)
            .map(|value| value.get())
        {
            None => Ok(Self::Hands),
            Some(1) => Ok(Self::Creatures),
            Some(2) => Ok(Self::Lands),
            Some(_) => Err(EngineFault::InvalidInFlightChoices),
        }
    }

    fn advance(self, object: ObjectId, spell: &SpellState) -> Option<MagicEventKind> {
        let receipt = match self {
            Self::Hands => 1_i64,
            Self::Creatures => 2,
            Self::Lands => return None,
        };
        let mut choices = spell.choices.clone();
        choices.variables.insert(STAGE_RECEIPT, receipt.into());
        Some(MagicEventKind::StackChoicesChanged {
            object,
            before: Box::new(spell.choices.clone()),
            after: Box::new(choices),
        })
    }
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
    Complete {
        stage: Stage,
        requests: Vec<ZoneChangeRequest>,
    },
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    _spell: &SpellState,
    players: &[PlayerId],
    divisor: i64,
) -> MagicOutcome {
    let Ok((expected_players, expected_divisor)) = action(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if players != expected_players || divisor != expected_divisor {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if !engine.rules_query().is_resolving_object(stack_object) {
        return boundaries::advance(engine, meta, stack_object);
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
        Ok(Progress::Complete { .. }) => boundaries::advance(engine, meta, stack_object),
        Err(error) => faulted(error),
    }
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    match plan(engine, stack_object).ok()? {
        Progress::Choice { player, spec, .. } => Some((player, spec)),
        Progress::DiscardPlacement { .. } | Progress::Complete { .. } => None,
    }
}

pub(super) fn prior_public_selections(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<(PlayerId, Vec<ObjectId>)>> {
    match plan(engine, stack_object).ok()? {
        Progress::Choice { prior_public, .. } => Some(prior_public),
        Progress::DiscardPlacement { .. } | Progress::Complete { .. } => None,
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
        Progress::Choice { .. } | Progress::Complete { .. } => None,
    }
}

pub(super) fn is_spell(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    action(engine, stack_object).is_ok()
}

pub(super) fn after_departure(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Result<super::concession::MultiplayerProgress, EngineFault> {
    use super::concession::MultiplayerProgress as Next;
    Ok(match plan(engine, spell)? {
        Progress::Choice { player, spec, .. } => Next::Group(player, spec),
        Progress::DiscardPlacement {
            player,
            source,
            cards,
        } => Next::Placement(player, source, cards),
        Progress::Complete { .. } => Next::AdvanceFractional,
    })
}

fn plan(engine: &MagicEngine, stack_object: ObjectId) -> Result<Progress, EngineFault> {
    plan_with_choice_players(engine, stack_object, |_| {}, |_| {})
}

/// Identify prior answer subjects through the same production plan.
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
    let (players, divisor) = action(engine, stack_object)?;
    let selections = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.object_group_selections.as_slice())
        .unwrap_or_default();
    let spell = engine
        .rules_query()
        .stack_spell(stack_object)
        .ok_or(EngineFault::StackObject)?;
    let stage = Stage::current(spell)?;
    let mut selection_index = 0;
    let mut prior_public = Vec::new();
    let mut requests = Vec::new();
    for player in players {
        let candidates = candidates(engine, stage, player)?;
        let count = fraction_count(candidates.len(), divisor)?;
        if count == 0 {
            continue;
        }
        let selected = if stage != Stage::Hands && candidates.len() == 1 {
            candidates
        } else {
            let spec = ObjectGroupChoiceSpec {
                source: Some(stack_object),
                kind: match stage {
                    Stage::Hands => ObjectGroupChoiceKind::CleanupDiscard,
                    Stage::Creatures | Stage::Lands => ObjectGroupChoiceKind::SacrificePermanents,
                },
                minimum: count,
                maximum: count,
                ordered: false,
                candidates,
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
            selection_index += 1;
            selection.objects.clone()
        };
        if stage != Stage::Hands {
            prior_public.push((player, selected.clone()));
        }
        requests.extend(
            selected
                .into_iter()
                .map(|object| request(engine, stage, object))
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    if selection_index != selections.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if stage == Stage::Hands
        && let Some(progress) = discard_placement(engine, &requests, &mut record_placement)?
    {
        return Ok(progress);
    }
    Ok(Progress::Complete { stage, requests })
}

/// Discards may be replaced by a different destination, which asks the
/// discarding player where the cards go before the sacrifices begin.
fn discard_placement(
    engine: &MagicEngine,
    requests: &[ZoneChangeRequest],
    record_placement: impl FnMut(PlayerId),
) -> Result<Option<Progress>, EngineFault> {
    let preview = BoundaryPlan {
        before_zone_change_batches: vec![requests.to_vec()],
        ..BoundaryPlan::default()
    };
    Ok(
        match super::discard_replacement::plan_with_placement_players(
            engine,
            preview,
            record_placement,
        )? {
            super::discard_replacement::DiscardReplacementPlan::Choice {
                player,
                source,
                cards,
                ..
            } => Some(Progress::DiscardPlacement {
                player,
                source,
                cards,
            }),
            super::discard_replacement::DiscardReplacementPlan::Complete(_) => None,
        },
    )
}

/// The rounded-up `1/divisor` share of `count` objects.
fn fraction_count(count: usize, divisor: i64) -> Result<u32, EngineFault> {
    let divisor = usize::try_from(divisor)
        .ok()
        .filter(|divisor| *divisor > 0)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let rounded = count
        .checked_add(divisor - 1)
        .ok_or(EngineFault::ProgramEvaluation)?
        / divisor;
    u32::try_from(rounded).map_err(|_| EngineFault::ProgramEvaluation)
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
) -> Result<Vec<ObjectId>, EngineFault> {
    let mut objects = match stage {
        Stage::Hands => engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec(),
        Stage::Creatures | Stage::Lands => {
            let card_type = match stage {
                Stage::Creatures => engine.pack.creature_type(),
                Stage::Lands => engine.pack.catalog().registries.card_types.id_for("Land"),
                Stage::Hands => unreachable!(),
            }
            .ok_or(EngineFault::ProgramEvaluation)?;
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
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

fn action(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Result<(Vec<PlayerId>, i64), EngineFault> {
    let object = engine
        .state
        .objects()
        .get(stack_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let ObjectRole::Spell(spell) = &object.role else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let query = engine.rules_query();
    let ability = query
        .spell_ability(stack_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let (program, verification) = query
        .pack
        .verified_program(spell.program)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)
            .ok_or(EngineFault::ProgramEvaluation)?;
    let effects = super::evaluator::evaluate_verified(
        &super::query::AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query,
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(stack_object),
            variables: Some(&spell.choices.variables),
            settled: None,
        },
        query.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::LoseLifeDiscardAndSacrificeFraction {
                players,
                divisor,
            },
        ),
    ] = effects.as_slice()
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    Ok((players.clone(), *divisor))
}

/// Every player loses their rounded-up share of their current life total.
fn life_loss(
    engine: &MagicEngine,
    players: &[PlayerId],
    divisor: i64,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for player in players.iter().copied() {
        let life = engine
            .player(player)
            .ok_or(EngineFault::ProgramEvaluation)?
            .life
            .get();
        let loss = if life > 0 {
            life.checked_add(divisor - 1)
                .ok_or(EngineFault::LifeOverflow)?
                / divisor
        } else {
            0
        };
        if let Some(event) = super::effect_creation::life_change_mutation(engine, player, -loss)? {
            mutations.push(event);
        }
    }
    Ok(mutations)
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    spec: ObjectGroupChoiceSpec,
) -> MagicOutcome {
    let in_flight = match engine.in_flight.take() {
        Some(mut value) => {
            if let Err(error) = value.continue_object_group_choice(player, spec.clone()) {
                engine.in_flight = Some(value);
                return faulted(error);
            }
            value
        }
        None => match InFlightAction::for_object_group_choice(
            &engine.state,
            meta,
            player,
            InFlightSubject::ResolutionSpell(stack_object),
            spec,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        },
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored fractional resource choice projects"),
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    super::in_flight::resume_spell_object_group(engine, meta, command, current_choice)
}

#[cfg(test)]
#[path = "fractional_resource_sequence_tests.rs"]
pub(super) mod tests;
