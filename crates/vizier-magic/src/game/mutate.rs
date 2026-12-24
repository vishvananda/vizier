//! Cost-driven mutate casting, targeting and the resolution placement decision.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::query::{RulesQuery, TargetingContext};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup,
    Target,
};
use crate::state::{
    CastMethod, MagicEventKind, ModeId, ObjectReference, ObjectRole, RuleTag, RulesSource,
    StackChoices, TargetRef, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityKind, MutateDefinition, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};

pub(super) const MUTATE_CAST: RuleTag = RuleTag(702_140);

pub(super) fn definition(query: RulesQuery<'_>, object: ObjectId) -> Option<MutateDefinition> {
    let card = query.card_definition(object)?;
    query.pack.default_face(card)?.mutate
}

pub(super) fn selected(engine: &MagicEngine, object: ObjectId, choices: &StackChoices) -> bool {
    selected_definition(definition(engine.rules_query(), object), choices).is_some()
}

pub(super) fn selected_definition(
    definition: Option<MutateDefinition>,
    choices: &StackChoices,
) -> Option<MutateDefinition> {
    definition.filter(|_| choices.modes.first() == Some(&ModeId(2)))
}

pub(super) fn is_mutating(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(|value| matches!(&value.role, ObjectRole::Spell(spell) if spell.cast_via == CastMethod::Alternative(MUTATE_CAST)))
}

pub(super) fn graveyard_permission(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    choices: &StackChoices,
) -> bool {
    selected(engine, object, choices)
        && definition(engine.rules_query(), object).is_some_and(|value| value.from_graveyard)
        && engine.object_in_player_region(object, ZoneKind::Graveyard, player)
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> Option<MagicOutcome> {
    let definition = definition(engine.rules_query(), object)?;
    let hand = engine.object_in_player_region(object, ZoneKind::Hand, meta.player);
    let graveyard = definition.from_graveyard
        && engine.object_in_player_region(object, ZoneKind::Graveyard, meta.player);
    if !hand && !graveyard {
        return None;
    }
    if engine.priority_holder() != Some(meta.player) {
        return Some(rejected(CommandRejection::NoPriority));
    }
    let modes = if hand {
        vec![ModeId(1), ModeId(2)]
    } else {
        vec![ModeId(2)]
    };
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        modes,
    ) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    engine.in_flight = Some(cursor);
    Some(engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    ))
}

pub(super) fn cast_mode(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    modes: &[ModeId],
) -> Option<MagicOutcome> {
    let InFlightSubject::Cast(object) = subject else {
        return None;
    };
    definition(engine.rules_query(), object)?;
    let original = engine.in_flight.clone();
    let mut choices = StackChoices::default();
    choices.modes.extend_from_slice(modes);
    if let Err(error) = engine.in_flight.as_mut()?.begin_payment(choices.clone()) {
        return Some(faulted(error));
    }
    let outcome = engine.begin_cast_with_face_choice(meta, object, choices);
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = original;
    }
    Some(outcome)
}

pub(super) fn chosen_cost(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<vizier_content_magic::CostExprId> {
    selected_definition(definition(engine.rules_query(), object), choices).map(|value| value.cost)
}

pub(super) fn target_groups(
    engine: &MagicEngine,
    object: ObjectId,
    choices: Option<&StackChoices>,
) -> Option<Vec<PendingTargetGroup>> {
    let cursor_choices = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| match &cursor.stage {
            InFlightStage::Payment(choices)
            | InFlightStage::Targets { choices, .. }
            | InFlightStage::Variables { choices, .. } => Some(choices),
            _ => None,
        });
    if !choices
        .or(cursor_choices)
        .is_some_and(|choices| selected(engine, object, choices))
    {
        return None;
    }
    Some(vec![PendingTargetGroup {
        id: 1,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
        legal_targets: legal_targets(engine.rules_query(), object),
    }])
}

fn legal_targets(query: RulesQuery<'_>, source: ObjectId) -> Vec<Target> {
    let Some(controller) = query.controller(source).or_else(|| query.owner(source)) else {
        return Vec::new();
    };
    let Some(owner) = query.owner(source) else {
        return Vec::new();
    };
    let human = query.pack.catalog().registries.subtypes.id_for("Human");
    let predicate = TargetPredicate::PermanentWithoutSubtypes(human.into_iter().collect());
    query
        .targets_for_predicate(
            &predicate,
            controller,
            &ObjectReference::Live(source),
            None,
            TargetingContext {
                ability_kind: Some(AbilityKind::Spell),
                source_controller: Some(controller),
                ..Default::default()
            },
            &[],
        )
        .into_iter()
        .filter(|target| match target {
            Target::Object(object) => {
                query.owner(*object) == Some(owner)
                    && query.current_characteristics(*object).is_ok_and(|current| {
                        query.pack.creature_type().is_some_and(|creature| {
                            current.type_line.card_types.contains(&creature)
                        })
                    })
            }
            Target::Player(_) => false,
        })
        .collect()
}

fn resolution_target(query: RulesQuery<'_>, object: ObjectId) -> Option<ObjectId> {
    let ObjectRole::Spell(spell) = &query.object(object)?.role else {
        return None;
    };
    let [TargetRef::Object(target)] = spell.choices.target_groups.first()?.targets.as_slice()
    else {
        return None;
    };
    legal_targets(query, object)
        .contains(&Target::Object(*target))
        .then_some(*target)
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> Option<MagicOutcome> {
    if !is_mutating(engine.rules_query(), object)
        || resolution_target(engine.rules_query(), object).is_none()
    {
        return None;
    }
    let controller = engine.controller(object)?;
    let cursor = match InFlightAction::for_spell_resolution_modes(
        &engine.state,
        meta,
        object,
        controller,
        vec![ModeId(1), ModeId(2)],
    ) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    engine.in_flight = Some(cursor);
    Some(engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    ))
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    mode: ModeId,
) -> MagicOutcome {
    let Some(target) = resolution_target(engine.rules_query(), object) else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    let program = vizier_rules::mutate_resolution_program();
    let Ok(verification) = engine.pack.ruleset().verify(&program) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Ok(effects) = super::evaluator::evaluate_verified(
        &engine.rules_query(),
        engine.pack.ruleset(),
        &program,
        verification,
        vec![
            super::evaluator::RuntimeValue::Object(ObjectReference::Live(object)),
            super::evaluator::RuntimeValue::Target(TargetRef::Object(target)),
            super::evaluator::RuntimeValue::Bool(mode == ModeId(1)),
        ],
    ) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let [
        super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::MergeMutatingSpell {
                source,
                target,
                over,
            },
        ),
    ] = effects.as_slice()
    else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    let mut mutations = vec![super::resolve::start_resolving(engine, object)];
    if let Err(error) = plan(
        engine,
        engine.rules_query(),
        source,
        target,
        *over,
        &mut mutations,
    ) {
        return faulted(error);
    }
    mutations.push(super::resolve::stop_resolving(engine, object));
    engine.commit_with_state_based(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        mutations,
        engine.priority_starter(),
    )
}

pub(super) fn plan(
    engine: &MagicEngine,
    query: RulesQuery<'_>,
    source: &ObjectReference,
    target: &TargetRef,
    over: bool,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ObjectReference::Live(source) = source else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let TargetRef::Object(target) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if !is_mutating(query, *source) || resolution_target(query, *source) != Some(*target) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let spell = engine
        .zone_batch(&[ZoneChangeRequest::retire(*source)])
        .map_err(|_| EngineFault::EventApply)?;
    mutations.push(MagicEventKind::ObjectsMerged {
        target: *target,
        over,
        spell,
    });
    Ok(())
}

pub(super) fn graveyard_target(
    query: RulesQuery<'_>,
    object: ObjectId,
    controller: PlayerId,
) -> bool {
    query
        .objects_in(query.location(ZoneKind::Graveyard, Some(controller)))
        .contains(&object)
        && definition(query, object).is_some()
        && query.current_characteristics(object).is_ok_and(|current| {
            query
                .pack
                .creature_type()
                .is_some_and(|creature| current.type_line.card_types.contains(&creature))
        })
}

pub(super) fn can_offer(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    prohibited: &[vizier_content_magic::ExpansionCode],
) -> bool {
    let Some(value) = definition(engine.rules_query(), object) else {
        return false;
    };
    if !(engine.object_in_player_region(object, ZoneKind::Hand, player)
        || value.from_graveyard
            && engine.object_in_player_region(object, ZoneKind::Graveyard, player))
    {
        return false;
    }
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(0),
        actor: vizier_core::ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: super::CommandOrigin::Player,
    };
    let Ok(mut cursor) = InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        vec![ModeId(2)],
    ) else {
        return false;
    };
    let mut choices = StackChoices::default();
    choices.modes.push(ModeId(2));
    if cursor.begin_payment(choices).is_err() {
        return false;
    }
    let mut preview = engine.clone();
    preview.in_flight = Some(cursor);
    preview.can_offer_cast_form_with(player, object, prohibited)
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    match cursor.subject {
        InFlightSubject::Cast(object) if definition(engine.rules_query(), object).is_some() => {
            Some((
                1,
                1,
                if engine.object_in_player_region(object, ZoneKind::Graveyard, cursor.meta.player) {
                    vec![ModeId(2)]
                } else {
                    vec![ModeId(1), ModeId(2)]
                },
            ))
        }
        InFlightSubject::ResolutionSpell(object) if is_mutating(engine.rules_query(), object) => {
            Some((1, 1, vec![ModeId(1), ModeId(2)]))
        }
        _ => None,
    }
}
