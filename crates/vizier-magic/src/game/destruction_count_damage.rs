use super::command::{BoundaryPlan, InitialMutation, faulted};
use super::evaluator::DestroySelection;
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CommittedEvent, DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind,
    MagicState, ObjectReference, RulesSource, SpellState, StackChoices, TargetRef, VariableId,
    ZoneKind,
};
use vizier_content_magic::{SubtypeId, TargetPredicate};
use vizier_core::ObjectId;
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
    targets: &[TargetRef],
    maximum: u16,
) -> MagicOutcome {
    resolve_checked(engine, meta, spell_object, spell, targets, maximum).unwrap_or_else(faulted)
}

fn resolve_checked(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
    targets: &[TargetRef],
    maximum: u16,
) -> Result<MagicOutcome, EngineFault> {
    let chosen_targets = chosen_targets(&spell.choices)?;
    if chosen_targets.len() > usize::from(maximum)
        || targets
            .iter()
            .any(|target| !chosen_targets.contains(target))
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    let ability = engine
        .spell_ability(spell_object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let [target_group] = ability.targets.as_slice() else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let objects = targets
        .iter()
        .map(|target| match target {
            TargetRef::Object(object) => Ok(ObjectReference::Live(*object)),
            _ => Err(EngineFault::UnsupportedTeamTarget),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let destruction = engine.destruction_plan(DestroySelection::Objects(objects), true)?;
    let mut before = vec![super::resolve::start_resolving(engine, spell_object)];
    before.extend(destruction.mutations);
    let before_zone_change_batches: Vec<_> = (!destruction.requests.is_empty())
        .then_some(destruction.requests)
        .into_iter()
        .collect();
    let mut initial = vec![InitialMutation::Events(before.clone())];
    initial.extend(
        before_zone_change_batches
            .iter()
            .cloned()
            .map(InitialMutation::ZoneChanges),
    );
    let reference = ObjectReference::Live(spell_object);
    // Stage the moves through the reducer before selecting damage recipients.
    // A damage-order decision can then suspend with the live state unmodified.
    let (state, events) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(reference.clone()),
        CauseRef::Command(meta.command_id),
        initial,
    )?;
    let predicate = super::text_words::target_predicate(
        engine.query_environment().query(&state),
        &reference,
        &target_group.predicate,
    );
    let TargetPredicate::PermanentSubtypes(subtypes) = predicate.as_ref() else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let &[subtype] = subtypes.as_slice() else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let arrivals = graveyard_arrivals(&state, &events, subtype);
    let middle = match damage_events(engine, meta, spell_object, &state, arrivals)? {
        DestructionCountDamage::Complete(events) => events,
        DestructionCountDamage::Suspended(outcome) => {
            return Ok(outcome);
        }
    };
    let owner = engine.owner(spell_object).ok_or(EngineFault::SpellOwner)?;
    let plan = BoundaryPlan {
        lifelink: None,
        reveal_grants: Vec::new(),
        payment_prefix: Vec::new(),
        before,
        before_zone_change_batches,
        middle,
        middle_zone_change_batches: Vec::new(),
        post_middle: Vec::new(),
        conditional_zone_moves: Vec::new(),
        library_edits: Vec::new(),
        ordered_draws: Vec::new(),
        draws: Vec::new(),
        random_discards: Vec::new(),
        zone_change_batches: vec![vec![super::adventure_layout::resolved_spell_move(
            engine.rules_query(),
            spell_object,
            owner,
        )?]],
        post_zone_change_library_edits: Vec::new(),
        after: vec![super::resolve::stop_resolving(engine, spell_object)],
        mana_activations: Vec::new(),
    };
    Ok(engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        plan,
        engine.priority_starter(),
    ))
}

fn graveyard_arrivals(state: &MagicState, events: &[CommittedEvent], subtype: SubtypeId) -> usize {
    let regions = &state.active_instance().regions;
    events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(|transition| {
            regions
                .get(transition.from.location.region)
                .is_some_and(|region| region.kind == ZoneKind::Battlefield)
                && transition
                    .last_known
                    .characteristics
                    .type_line
                    .subtypes
                    .contains(&subtype)
                && transition.successors.iter().any(|successor| {
                    regions
                        .get(successor.to.location.region)
                        .is_some_and(|region| region.kind == ZoneKind::Graveyard)
                })
        })
        .count()
}

fn creature_and_player_recipients(
    query: RulesQuery<'_>,
    arrivals: usize,
) -> Result<Vec<DamageRecipient>, EngineFault> {
    if arrivals == 0 {
        return Ok(Vec::new());
    }
    let amount = i64::try_from(arrivals).map_err(|_| EngineFault::ProgramEvaluation)?;
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(vizier_content_magic::PermanentType::Creature.oracle_name())
        .ok_or(EngineFault::Characteristics)?;
    let mut recipients = Vec::new();
    for object in query.rules_objects_in(query.location(ZoneKind::Battlefield, None)) {
        let current = query
            .current_characteristics(object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.type_line.card_types.contains(&creature) {
            recipients.push(DamageRecipient::Object {
                object,
                amount: amount.into(),
            });
        }
    }
    recipients.extend(
        query
            .participating_players_iter()
            .map(|player| DamageRecipient::Player {
                game: query.address().game,
                player,
                amount: amount.into(),
            }),
    );
    if recipients.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(recipients)
}

fn chosen_targets(choices: &StackChoices) -> Result<Vec<TargetRef>, EngineFault> {
    let count = choices
        .variables
        .get(&VariableId(0))
        .and_then(|value| usize::try_from(value.get()).ok())
        .ok_or(EngineFault::ProgramEvaluation)?;
    let targets = choices
        .target_groups
        .first()
        .map_or_else(Vec::new, |group| group.targets.clone());
    (targets.len() == count)
        .then_some(targets)
        .ok_or(EngineFault::ProgramEvaluation)
}

fn damage_events(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    state: &MagicState,
    arrivals: usize,
) -> Result<DestructionCountDamage, EngineFault> {
    let query = engine.query_environment().query(state);
    let recipients = creature_and_player_recipients(query, arrivals)?;
    if recipients.is_empty() {
        return Ok(DestructionCountDamage::Complete(Vec::new()));
    }
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(spell_object),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients,
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    match engine.damage_after_prevention_in(query, damage)? {
        super::prevention::DamageResolution::Complete {
            damage,
            mutations: mut events,
        } => {
            if let Some(damage) = damage {
                events.push(MagicEventKind::DamageDealt(damage));
            }
            if matches!(
                engine.in_flight.as_ref().map(|in_flight| &in_flight.stage),
                Some(super::in_flight::InFlightStage::DamageOrder { .. })
            ) {
                engine.in_flight = None;
            }
            Ok(DestructionCountDamage::Complete(events))
        }
        super::prevention::DamageResolution::Choice(choice) => Ok(
            DestructionCountDamage::Suspended(engine.suspend_damage_order(
                meta,
                super::in_flight::InFlightSubject::ResolutionSpell(spell_object),
                &choice,
            )),
        ),
    }
}

enum DestructionCountDamage {
    Complete(Vec<MagicEventKind>),
    Suspended(MagicOutcome),
}
