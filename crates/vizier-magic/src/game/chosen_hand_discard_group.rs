//! Adapt chosen-discard groups to the shared hand-selection and batch owners.
use super::{
    Action, BoundaryPlan, EngineFault, MagicEngine, ObjectGroupChoiceKind, ObjectGroupChoiceSpec,
    ObjectId, ObjectRole, PlayerId, Progress,
};
use vizier_engine::hand_selection::{HandAccess, collect, collect_optional};

pub(in crate::game) fn is_group(engine: &MagicEngine, object: ObjectId) -> bool {
    count(engine, object).is_some()
}
fn count(engine: &MagicEngine, object: ObjectId) -> Option<i64> {
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    vizier_content_magic::decode_opponent_discard(engine.pack.verified_program(ability.program)?.0)
}
pub(super) fn action(engine: &MagicEngine, object: ObjectId) -> Option<Action> {
    let count = count(engine, object)?;
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    let effects = super::ability_effects(engine, ability)?;
    let mut players = Vec::new();
    for effect in effects {
        let super::super::evaluator::ProgramEffect::CoreAction(
            super::super::evaluator::CoreActionEffect::TargetHandDiscardByChooser {
                player,
                chooser,
                count: actual,
                look: false,
                reveal: false,
                filter,
                optional,
            },
        ) = effect
        else {
            return None;
        };
        if player != chooser
            || actual != count
            || players.contains(&player)
            || optional
            || filter != super::super::evaluator::HandDiscardFilter::ExcludedTypes(0)
        {
            return None;
        }
        players.push(player);
    }
    Some(Action {
        players: Some(players),
        player: ability.controller,
        chooser: ability.controller,
        count,
        look: false,
        reveal: false,
        filter: super::super::evaluator::HandDiscardFilter::ExcludedTypes(0),
        optional: false,
    })
}
struct Access<'a> {
    engine: &'a MagicEngine,
    filter: super::super::evaluator::HandDiscardFilter,
}
impl HandAccess for Access<'_> {
    type Player = PlayerId;
    type Card = ObjectId;
    type Error = EngineFault;
    fn candidates(&self, player: PlayerId) -> Result<Vec<ObjectId>, EngineFault> {
        super::super::hand_discard_filter::candidates(self.engine, player, self.filter)
    }
}
fn specs(
    engine: &MagicEngine,
    object: ObjectId,
    action: &Action,
) -> Result<Vec<(PlayerId, PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    let count = usize::try_from(action.count).map_err(|_| EngineFault::ProgramEvaluation)?;
    if count == 0 && action.look && action.players.is_none() {
        // The inspection happens before the chooser confirms an empty set.
        // There are no legal card candidates when the spell calls for zero.
        return Ok(vec![(
            action.player,
            action.chooser,
            ObjectGroupChoiceSpec {
                source: Some(object),
                kind: ObjectGroupChoiceKind::CleanupDiscard,
                minimum: 0,
                maximum: 0,
                ordered: false,
                candidates: Vec::new(),
            },
        )]);
    }
    let requests = action.players.as_ref().map_or_else(
        || vec![(action.player, action.chooser, count)],
        |players| {
            players
                .iter()
                .map(|player| (*player, *player, count))
                .collect()
        },
    );
    let access = Access {
        engine,
        filter: action.filter,
    };
    let answers = engine
        .in_flight
        .as_ref()
        .map(|cursor| {
            cursor
                .object_group_selections
                .iter()
                .map(|row| row.objects.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let batch = if action.optional {
        collect_optional(&access, &requests, &answers)
    } else {
        collect(&access, &requests, &answers)
    }
    .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    batch
        .choices()
        .iter()
        .map(|choice| {
            let required =
                u32::try_from(choice.required).map_err(|_| EngineFault::ProgramEvaluation)?;
            Ok((
                choice.player,
                choice.chooser,
                ObjectGroupChoiceSpec {
                    source: Some(object),
                    kind: ObjectGroupChoiceKind::CleanupDiscard,
                    minimum: u32::try_from(choice.minimum)
                        .map_err(|_| EngineFault::ProgramEvaluation)?,
                    maximum: required,
                    ordered: false,
                    candidates: choice.candidates.clone(),
                },
            ))
        })
        .collect()
}
pub(super) fn plan(
    engine: &MagicEngine,
    object: ObjectId,
    action: &Action,
) -> Result<Progress, EngineFault> {
    plan_with_placements(engine, object, action, |_| {})
}
fn plan_with_placements(
    engine: &MagicEngine,
    object: ObjectId,
    action: &Action,
    record: impl FnMut(PlayerId),
) -> Result<Progress, EngineFault> {
    let specs = specs(engine, object, action)?;
    let prior = engine
        .in_flight
        .as_ref()
        .map(|c| c.object_group_selections.as_slice())
        .unwrap_or_default();
    if prior.len() > specs.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut cards = Vec::new();
    for (selection, (_, _, spec)) in prior.iter().zip(&specs) {
        if !selection.choice.same_selection_domain(spec) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut chosen = selection.objects.clone();
        chosen.sort_unstable();
        cards.extend(chosen);
    }
    if let Some((player, chooser, spec)) = specs.get(prior.len()) {
        return Ok(Progress::Choice {
            chooser: *chooser,
            subject: *player,
            spec: spec.clone(),
        });
    }
    let batches = if cards.is_empty() {
        Vec::new()
    } else {
        vec![
            cards
                .into_iter()
                .map(|card| super::request(engine, card))
                .collect::<Result<Vec<_>, _>>()?,
        ]
    };
    let preview = BoundaryPlan {
        before_zone_change_batches: batches.clone(),
        ..BoundaryPlan::default()
    };
    match super::super::discard_replacement::plan_with_placement_players(engine, preview, record)? {
        super::super::discard_replacement::DiscardReplacementPlan::Choice {
            player,
            source,
            cards,
            ..
        } => Ok(Progress::DiscardPlacement {
            player,
            source,
            cards,
        }),
        super::super::discard_replacement::DiscardReplacementPlan::Complete(_) => {
            Ok(Progress::Complete(batches))
        }
    }
}
pub(in crate::game) fn prior_players(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<PlayerId>> {
    let action = action(engine, object)?;
    plan(engine, object, &action).ok()?;
    let specs = specs(engine, object, &action).ok()?;
    let count = engine.in_flight.as_ref()?.object_group_selections.len();
    Some(
        specs
            .iter()
            .take(count)
            .map(|(_, chooser, _)| *chooser)
            .collect(),
    )
}
pub(in crate::game) fn current_placement(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectId, Vec<ObjectId>)> {
    match plan(engine, object, &action(engine, object)?).ok()? {
        Progress::DiscardPlacement {
            player,
            source,
            cards,
        } => Some((player, source, cards)),
        Progress::Choice { .. } | Progress::Complete(_) => None,
    }
}

pub(in crate::game) fn prior_placement_players(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<PlayerId>> {
    let mut players = Vec::new();
    plan_with_placements(engine, object, &action(engine, object)?, |player| {
        players.push(player);
    })
    .ok()?;
    Some(players)
}
