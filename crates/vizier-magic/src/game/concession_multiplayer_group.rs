//! Rebind staged multiplayer choices after a participant leaves.

use super::{BoundaryPlan, BoundaryPreparation, ResolutionNext, ResolutionPlan, staged_departure};
use crate::game::command::{ResolutionAnswers, ResolutionDecision, initial_mutations};
use crate::game::in_flight::{InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use crate::game::prevention::DamageOrderChoice;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, multiplayer_group_history};
use crate::state::{MagicEventKind, ZoneChangeRequest};
use vizier_core::{ObjectId, PlayerId};

use crate::game::{
    chosen_hand_discard::group as chosen, each_player_discard_up_to_damage as optional,
    fractional_resource_sequence as fractional,
};

pub(in crate::game) enum Progress {
    Group(PlayerId, ObjectGroupChoiceSpec),
    Placement(PlayerId, ObjectId, Vec<ObjectId>),
    Complete {
        batches: Vec<Vec<ZoneChangeRequest>>,
        middle: Vec<MagicEventKind>,
    },
    Damage(DamageOrderChoice),
    AdvanceFractional,
    Prepared(Box<BoundaryPlan>, ResolutionNext),
}

pub(super) fn prepare(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Result<Option<ResolutionPlan>, EngineFault> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell)) =
        cursor.subject
    else {
        return Ok(None);
    };
    if !matches!(
        cursor.stage,
        InFlightStage::ObjectGroupChoice { .. } | InFlightStage::DiscardPlacementChoice { .. }
    ) {
        return Ok(None);
    }
    let progress: fn(&MagicEngine, ObjectId) -> Result<Progress, EngineFault> =
        if chosen::is_group(engine, spell) {
            chosen::after_departure
        } else if !matches!(cursor.subject, InFlightSubject::ResolutionSpell(_)) {
            return Ok(None);
        } else if fractional::is_spell(engine, spell) {
            fractional::after_departure
        } else if optional::is_spell(engine, spell) {
            optional::after_departure
        } else if crate::game::destruction_life_payment::allocation::is_spell(engine, spell) {
            crate::game::destruction_life_payment::allocation::after_departure
        } else {
            return Ok(None);
        };

    // The object leaves with its controller, so no other player chooses any
    // more (rule 800.4a).
    if engine.rules_query().controller(spell) == Some(meta.player) {
        return super::leaves_with_its_player(engine, meta, departure, spell).map(Some);
    }
    let mut cursor = cursor.clone();
    let players = multiplayer_group_history::prior_players(engine, spell)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let placement_players = multiplayer_group_history::prior_placement_players(engine, spell)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if players.len() != cursor.object_group_selections.len()
        || placement_players.len() != cursor.discard_placement_selections.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut groups = players
        .into_iter()
        .zip(std::mem::take(&mut cursor.object_group_selections))
        .filter(|(player, _)| *player != meta.player)
        .peekable();
    let mut placements = placement_players
        .into_iter()
        .zip(std::mem::take(&mut cursor.discard_placement_selections))
        .filter(|(player, _)| *player != meta.player)
        .peekable();
    let (source, mut prefix, staged) = staged_departure(engine, meta, departure, spell)?;
    let (mut plan, next) = loop {
        cursor.refresh_hash();
        let next = engine.query_staged_state_with_cursor(
            staged.clone(),
            Some(cursor.clone()),
            |view| {
                view.rules_query()
                    .is_resolving_object(spell)
                    .then(|| progress(view, spell))
                    .transpose()
            },
        )?;
        match next {
            None => {
                let priority =
                    engine.query_staged_state(staged, crate::game::MagicEngine::priority_starter);
                break (BoundaryPlan::default(), ResolutionNext::Complete(priority));
            }
            Some(Progress::Group(player, spec))
                if groups.peek().is_some_and(|(owner, answer)| {
                    *owner == player && answer.choice.kind == spec.kind
                }) =>
            {
                let (_, mut selection) = groups.next().expect("matched prior group");
                selection
                    .objects
                    .retain(|object| spec.candidates.contains(object));
                selection.choice = spec;
                cursor.object_group_selections.push(selection);
            }
            Some(Progress::Placement(player, source, cards))
                if placements.peek().is_some_and(|(owner, _)| *owner == player) =>
            {
                let (_, mut selection) = placements.next().expect("matched discard replacement");
                selection.library_top.retain(|card| cards.contains(card));
                selection.cards = cards;
                selection.source = Some(source);
                cursor.discard_placement_selections.push(selection);
            }
            Some(next) => {
                if groups.peek().is_some() || placements.peek().is_some() {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                if matches!(next, Progress::AdvanceFractional) {
                    let (tail, next) = fractional::prepare_boundaries(
                        engine,
                        meta,
                        spell,
                        &source,
                        staged,
                        Some(cursor),
                    )?;
                    let mut plan = initial_mutations(BoundaryPlan {
                        before: prefix,
                        ..BoundaryPlan::default()
                    });
                    plan.mutations.extend(tail.mutations);
                    plan.mana_activations.extend(tail.mana_activations);
                    return Ok(Some(ResolutionPlan::ordered(source, plan, next)));
                }
                break engine.query_staged_state_with_cursor(
                    staged,
                    Some(cursor.clone()),
                    |view| resume(view, spell, &cursor, next),
                )?;
            }
        }
    };
    prefix.append(&mut plan.before);
    plan.before = prefix;
    Ok(Some(ResolutionPlan::boundary(source, plan, next)))
}

fn resume(
    engine: &MagicEngine,
    spell: ObjectId,
    cursor: &crate::game::in_flight::InFlightAction,
    next: Progress,
) -> Result<(BoundaryPlan, ResolutionNext), EngineFault> {
    let (player, stage) = match next {
        Progress::Group(player, spec) => (
            player,
            InFlightStage::ObjectGroupChoice {
                source: spec.source,
                kind: spec.kind,
                minimum: spec.minimum,
                maximum: spec.maximum,
                ordered: spec.ordered,
                candidates: spec.candidates,
            },
        ),
        Progress::Placement(player, source, cards) => (
            player,
            InFlightStage::DiscardPlacementChoice {
                source: Some(source),
                cards,
            },
        ),
        Progress::Damage(choice) => (
            choice.player,
            InFlightStage::DamageOrder {
                proposal: choice.proposal,
                choices: choice.choices,
                affected: choice.affected,
                options: choice.options,
            },
        ),
        Progress::Complete { batches, middle } => {
            let plan = engine.instant_finish_plan(
                spell,
                crate::game::resolve::InstantResolutionEffects {
                    before_zone_change_batches: batches,
                    ..Default::default()
                },
                middle,
            )?;
            let BoundaryPreparation::Ready(plan) = engine.prepare_boundary_plan(plan)? else {
                return Err(EngineFault::InvalidInFlightChoices);
            };
            return Ok((*plan, ResolutionNext::Complete(engine.priority_starter())));
        }
        Progress::AdvanceFractional => return Err(EngineFault::InvalidInFlightChoices),
        Progress::Prepared(plan, next) => return Ok((*plan, next)),
    };
    let decision = ResolutionDecision {
        subject: cursor.subject,
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::from_cursor(cursor),
    };
    Ok((
        BoundaryPlan::default(),
        ResolutionNext::Decision(Box::new(decision)),
    ))
}
