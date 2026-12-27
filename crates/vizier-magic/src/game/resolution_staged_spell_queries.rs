//! Scoped reads for staged spell sacrifice, search and payment.

use vizier_content_magic::{AbilityDefinition, ResolutionSacrificeDefinition, TriggerPlayer};
use vizier_core::{ObjectId, PlayerId};

use crate::game::EngineFault;
use crate::game::evaluator::{ProgramEffect, evaluate_verified};
use crate::game::query::{AbilityTargetQueries, RulesQuery};
use crate::state::{
    GameInt, ManaRequirement, ObjectReference, ObjectRole, SpellState, StackChoices, TargetRef,
    ZoneKind,
};

pub(in crate::game) fn current_object_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>, bool)> {
    let engine = engine.into();
    let (spell, ability) = spell_and_ability(engine, stack_object)?;
    if let Some(hosts) = crate::game::aura_reattachment::candidates(
        engine,
        &ability,
        spell.controller,
        &ObjectReference::Live(stack_object),
        &spell.choices,
    ) {
        return Some((spell.controller, hosts, false));
    }
    let (chooser, candidates) = object_choice(engine, &spell, &ability)?;
    let optional = ability.resolution_object_choice.as_ref()?.minimum == 0;
    Some((chooser, candidates, optional))
}

pub(in crate::game) fn requirements<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ManaRequirement>)> {
    let engine = engine.into();
    let (spell, ability) = spell_and_ability(engine, stack_object)?;
    let payment = ability.resolution_payment.as_ref()?;
    let player = spell_player(engine, &spell, payment.payer)?;
    let amount = dynamic_payment_amount(engine, &ability, &spell.choices)?;
    Some((player, vec![ManaRequirement::Generic(amount)]))
}

pub(in crate::game) fn current_payment_choices<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<StackChoices> {
    let engine = engine.into();
    let (spell, ability) = spell_and_ability(engine, stack_object)?;
    let amount = dynamic_payment_amount(engine, &ability, &spell.choices)?;
    (amount != GameInt::ZERO).then_some(spell.choices)
}

pub(in crate::game) fn payment_selection_revealed<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> bool {
    let engine = engine.into();
    let Some((spell, ability)) = spell_and_ability(engine, stack_object) else {
        return false;
    };
    matches!(
        spell.choices.ordered_objects.as_slice(),
        [ObjectReference::LastKnown(_), ObjectReference::Live(_)]
    ) && ability
        .resolution_object_choice
        .as_ref()
        .is_some_and(|choice| choice.reveal)
        && dynamic_payment_amount(engine, &ability, &spell.choices)
            .is_some_and(|amount| amount != GameInt::ZERO)
}

pub(in crate::game) fn sacrifice_choice<'a>(
    query: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let query = query.into();
    let (spell, ability) = spell_and_ability(query, stack_object)?;
    if !spell.choices.ordered_objects.is_empty() {
        return None;
    }
    sacrifice_candidates(query, &spell, ability.resolution_sacrifice.as_ref()?)
}

pub(in crate::game) fn evaluate_program(
    engine: RulesQuery<'_>,
    stack_object: ObjectId,
    spell: &SpellState,
    ability: &AbilityDefinition,
    program_id: vizier_content_magic::ProgramId,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let object = engine
        .object(stack_object)
        .ok_or(EngineFault::StackObject)?;
    if !matches!(object.role, ObjectRole::Spell(_)) {
        return Err(EngineFault::StackObject);
    }
    engine
        .player(spell.controller)
        .ok_or(EngineFault::SpellController)?;
    let (program, verification) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::MissingSpellProgram)?;
    let parameters = crate::game::resolve::spell_program_inputs(
        program,
        ability,
        &spell.choices,
        spell.controller,
    )
    .ok_or(EngineFault::ProgramEvaluation)?;
    let mut effects = evaluate_verified(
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
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    crate::game::text_words::program_effects(
        engine,
        &ObjectReference::Live(stack_object),
        &mut effects,
    );
    Ok(effects)
}

pub(super) fn has_staging(ability: &AbilityDefinition) -> bool {
    ability.resolution_sacrifice.is_some()
        && ability.resolution_object_choice.is_some()
        && ability.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(
                payment.cost,
                vizier_content_magic::ResolutionPaymentCost::DynamicGeneric(_)
            )
        })
}

pub(super) fn spell_and_ability(
    engine: RulesQuery<'_>,
    stack_object: ObjectId,
) -> Option<(SpellState, AbilityDefinition)> {
    let state = engine.object(stack_object)?;
    let ObjectRole::Spell(spell) = &state.role else {
        return None;
    };
    engine.player(spell.controller)?;
    let ability = engine.resolving_spell_ability(stack_object)?.into_owned();
    (has_staging(&ability)
        || vizier_content_magic::aura_reattachment::host_policy(engine.pack.catalog(), &ability)
            .is_some())
    .then_some((spell.as_ref().clone(), ability))
}

pub(super) fn spell_player(
    engine: RulesQuery<'_>,
    spell: &SpellState,
    player: TriggerPlayer,
) -> Option<PlayerId> {
    let player = match player {
        TriggerPlayer::AbilityController => Some(spell.controller),
        TriggerPlayer::OpponentOfAbilityController => engine
            .participating_players()
            .into_iter()
            .find(|player| engine.players_are_opponents(spell.controller, *player)),
        TriggerPlayer::ActivePlayer => engine.active_player(),
        TriggerPlayer::DefendingPlayer
        | TriggerPlayer::EventActor
        | TriggerPlayer::SubjectController
        | TriggerPlayer::FirstWillingOpponent
        | TriggerPlayer::AnyPlayer => None,
        TriggerPlayer::TargetOwner { target_group } => target_group
            .checked_sub(1)
            .and_then(|index| spell.choices.target_groups.get(usize::from(index)))
            .and_then(|group| group.targets.first())
            .and_then(|target| match target {
                crate::state::TargetRef::Object(object) => engine.owner(*object),
                crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => None,
            }),
        TriggerPlayer::TargetPlayer { target_group } => {
            crate::game::trigger_reference::selected_target_player(&spell.choices, target_group)
        }
    }?;
    engine.player(player).map(|_| player)
}

pub(super) fn sacrifice_candidates(
    engine: RulesQuery<'_>,
    spell: &SpellState,
    sacrifice: &ResolutionSacrificeDefinition,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    if sacrifice.chooser != vizier_content_magic::ResolutionSacrificeChooser::Controller {
        return None;
    }
    let controller = spell_player(engine, spell, sacrifice.controller)?;
    let mut candidates = engine
        .rules_objects_in(engine.location(ZoneKind::Battlefield, None))
        .filter(|object| engine.controller(*object) == Some(controller))
        .filter(|object| crate::game::forbidden_change::can_sacrifice(engine, *object))
        .filter(|object| {
            crate::game::query::predicate_matches(
                engine,
                &sacrifice.predicate,
                spell.controller,
                None,
                &TargetRef::Object(*object),
            )
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    Some((controller, candidates))
}

pub(super) fn object_choice(
    engine: RulesQuery<'_>,
    spell: &SpellState,
    ability: &AbilityDefinition,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let [ObjectReference::LastKnown(last_known)] = spell.choices.ordered_objects.as_slice() else {
        return None;
    };
    engine.last_known(*last_known)?;
    search_candidates(engine, spell, ability)
}

// The coordinator also asks this before staging the sacrifice and its snapshot.
// This query inspects the search region; it does not authenticate a paid stage.
pub(super) fn search_candidates(
    engine: RulesQuery<'_>,
    spell: &SpellState,
    ability: &AbilityDefinition,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let choice = ability.resolution_object_choice.as_ref()?;
    let source_player = spell_player(engine, spell, choice.source_player)?;
    let chooser = spell_player(engine, spell, choice.chooser)?;
    let zone = match &choice.predicate {
        vizier_content_magic::TargetPredicate::ZoneCards { zone, .. }
        | vizier_content_magic::TargetPredicate::SourceControllerZoneCards { zone, .. }
        | vizier_content_magic::TargetPredicate::SourceControllerZoneCardsWithColors {
            zone, ..
        } => *zone,
        _ => return None,
    };
    let location = match zone {
        vizier_content_magic::AbilityZone::Library => {
            engine.location(ZoneKind::Library, Some(source_player))
        }
        vizier_content_magic::AbilityZone::Hand => {
            engine.location(ZoneKind::Hand, Some(source_player))
        }
        vizier_content_magic::AbilityZone::Graveyard => {
            engine.location(ZoneKind::Graveyard, Some(source_player))
        }
        vizier_content_magic::AbilityZone::Battlefield => {
            engine.location(ZoneKind::Battlefield, None)
        }
        vizier_content_magic::AbilityZone::Exile => engine.location(ZoneKind::Exile, None),
        vizier_content_magic::AbilityZone::Command => engine.location(ZoneKind::Command, None),
        vizier_content_magic::AbilityZone::Ante => engine.location(ZoneKind::Ante, None),
        vizier_content_magic::AbilityZone::Any
        | vizier_content_magic::AbilityZone::Stack
        | vizier_content_magic::AbilityZone::Sideboard => return None,
    };
    let mut candidates = engine
        .objects_in(location)
        .iter()
        .copied()
        .filter(|object| {
            crate::game::query::predicate_matches(
                engine,
                &choice.predicate,
                spell.controller,
                None,
                &TargetRef::Object(*object),
            )
        })
        .collect::<Vec<_>>();
    crate::game::library_search::sort_inspected_candidates(engine, &mut candidates);
    Some((chooser, candidates))
}

pub(super) fn dynamic_payment_amount(
    engine: RulesQuery<'_>,
    ability: &AbilityDefinition,
    choices: &StackChoices,
) -> Option<GameInt> {
    let [ObjectReference::LastKnown(_), ObjectReference::Live(_)] =
        choices.ordered_objects.as_slice()
    else {
        return None;
    };
    if choices
        .ordered_objects
        .iter()
        .any(|object| engine.reference_object(object).is_none())
    {
        return None;
    }
    let vizier_content_magic::ResolutionPaymentCost::DynamicGeneric(expression) =
        &ability.resolution_payment.as_ref()?.cost
    else {
        return None;
    };
    let value = crate::game::resolution_number::evaluate(
        engine,
        expression,
        crate::game::resolution_number::NumberInputs {
            choices,
            activation_choices: None,
            source: None,
            captured: None,
        },
    )?;
    (value >= 0).then(|| GameInt::new(value))
}
