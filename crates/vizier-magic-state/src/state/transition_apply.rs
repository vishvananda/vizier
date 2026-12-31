use std::sync::Arc;

use super::super::{AffectedSetPolicy, Duration, EffectKind};
use super::{
    BTreeSet, CardSubstrate, CharacteristicError, DefenderRef, LastKnownId, MagicState, ObjectId,
    ObjectReference, ObjectRole, ObjectState, RegionOrder, RegionPlacement, RelationEndpoint,
    RelationId, Representation, RulesSource, StateValidationError, ZoneChangeBatch, ZoneSuccessor,
    ZoneTransition, component_lineage, fmt, membership_values, record_transitions,
    relation_transitions,
};

#[path = "transition_designation_duration.rs"]
mod designation_duration;

pub fn apply_zone_change_batch_in_event(
    state: &mut MagicState,
    batch: &ZoneChangeBatch,
) -> Result<(), ZoneChangeError> {
    validate_zone_change_batch(state, batch)?;
    if !state.relations().is_empty() || !batch.relations.is_empty() {
        update_relations(state, batch)?;
    }
    if !state.records().is_empty() || !batch.records.is_empty() {
        update_records(state, batch)?;
    }
    for transition in &batch.transitions {
        apply_transition(state, transition)?;
    }
    // Rebind after every successor exists, so simultaneous transitions cannot
    // reintroduce a live reference to an already-retired object.
    for transition in &batch.transitions {
        update_object_references(state, transition);
    }
    for transition in &batch.transitions {
        for successor in &transition.successors {
            add_membership(
                state,
                &successor.object,
                RegionPlacement::Position(successor.to.index),
            )?;
        }
    }
    if let Some(attachment) = batch.entry_attachment.as_deref() {
        insert_entry_attachment(state, attachment)?;
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn insert_entry_attachment(
    state: &mut MagicState,
    attachment: &super::super::RelationState,
) -> Result<(), ZoneChangeError> {
    let id = state
        .relations_mut()
        .insert(attachment.clone())
        .map_err(|_| ZoneChangeError::IdentityExhausted)?;
    if id != attachment.id {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    Ok(())
}

pub(in crate::state) fn validate_zone_change_batch(
    state: &MagicState,
    batch: &ZoneChangeBatch,
) -> Result<(), ZoneChangeError> {
    if !batch.simultaneous {
        return Err(ZoneChangeError::StaleBatch);
    }
    if batch
        .transitions
        .iter()
        .any(|transition| transition.last_known.game != batch.game)
    {
        return Err(ZoneChangeError::CrossGameBatch);
    }
    for transition in &batch.transitions {
        validate_transition(state, transition)?;
    }
    super::library::validate(state, batch)?;
    if !state.relations().is_empty() || !batch.relations.is_empty() {
        validate_relation_transitions(state, batch)?;
    }
    if let Some(attachment) = &batch.entry_attachment {
        validate_entry_attachment(state, batch, attachment)?;
    }
    if (!state.records().is_empty() || !batch.records.is_empty())
        && batch.records != record_transitions(state, &batch.transitions)?
    {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn validate_entry_attachment(
    state: &MagicState,
    batch: &ZoneChangeBatch,
    attachment: &super::super::RelationState,
) -> Result<(), ZoneChangeError> {
    let RelationEndpoint::Object(aura) = attachment.from else {
        return Err(ZoneChangeError::TransitionMismatch);
    };
    let reference = ObjectReference::Live(aura);
    let arrives = batch
        .transitions
        .iter()
        .flat_map(|movement| &movement.successors)
        .any(|successor| {
            successor.object.id == aura
                && successor.object.game == attachment.game
                && matches!(successor.object.role, ObjectRole::Permanent(_))
        });
    let host_exists = match attachment.to {
        RelationEndpoint::Player(player) => state
            .instances
            .get(attachment.game)
            .is_some_and(|game| game.players.contains_key(&player)),
        RelationEndpoint::Object(host) => {
            host != aura
                && !batch
                    .transitions
                    .iter()
                    .any(|movement| movement.old_object == host)
                && state
                    .objects()
                    .get(host)
                    .is_some_and(|object| object.game == attachment.game)
        }
        RelationEndpoint::Component(_)
        | RelationEndpoint::Team(_)
        | RelationEndpoint::Region(_)
        | RelationEndpoint::Effect(_) => false,
    };
    if attachment.kind != super::super::RelationKind::Attachment
        || attachment.source != RulesSource::Object(reference.clone())
        || attachment.duration != Duration::WhileSource(reference)
        || !arrives
        || !host_exists
    {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    Ok(())
}

pub(in crate::state) fn validate_transition(
    state: &MagicState,
    transition: &ZoneTransition,
) -> Result<(), ZoneChangeError> {
    let old = state
        .objects()
        .get(transition.old_object)
        .ok_or(ZoneChangeError::UnknownObject)?;
    if transition.last_known.game != old.game
        || &transition.last_known.object != old
        || transition.from.location != old.location
        || !successor_matches(transition)
        || transition.battlefield_actor.is_some_and(|actor| {
            !transition.successors.iter().any(|successor| {
                matches!(successor.object.role, ObjectRole::Permanent(_))
                    && state
                        .instances
                        .get(successor.object.game)
                        .is_some_and(|game| game.players.contains_key(&actor))
            })
        })
    {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    validate_source_position(state, old, transition.from.index)
}

pub(in crate::state) fn apply_transition(
    state: &mut MagicState,
    transition: &ZoneTransition,
) -> Result<(), ZoneChangeError> {
    let old = &transition.last_known.object;
    remove_membership(state, old)?;
    if !state.effects().is_empty() {
        update_effects(state, transition)?;
    }
    update_designations(state, transition);
    update_mana_sources(state, transition);
    update_scheduled_sources(state, transition);
    if let Some(game) = state.instances.get_mut(transition.last_known.game) {
        game.rules_history.follow_transition(transition);
    }
    super::super::commander::record_command_cast(state, transition)?;
    update_knowledge(state, transition);
    update_combat(state, transition);
    update_components(state, old, &transition.successors)?;
    state
        .objects_mut()
        .remove_discard(transition.old_object)
        .map_err(|_| ZoneChangeError::UnknownObject)?;
    for successor in &transition.successors {
        let mut new_object = successor.object.clone();
        if transition.last_known.game != new_object.game
            || transition.from.location.region != new_object.location.region
        {
            super::super::commander::return_arrival::mark(state, &mut new_object)?;
        }
        let expected_id = new_object.id;
        let new_id = state
            .objects_mut()
            .insert(new_object)
            .map_err(|_| ZoneChangeError::IdentityExhausted)?;
        if new_id != expected_id {
            return Err(ZoneChangeError::TransitionMismatch);
        }
    }
    // The snapshot keeps the object as it was, but a designation the object
    // held from itself -- a number a permanent chose for itself -- names the
    // snapshot now, as every other reference to the departed object does.
    // Left naming the live object, it outlived it and the state refused to
    // commit.
    let mut record = transition.last_known.clone();
    super::super::object_information_designations::freeze_self_lifetimes(&mut record);
    if !record.object.designations.is_empty()
        && designation_set_mentions(&record.object.designations, transition.old_object)
    {
        rebind_designation_set(record.object.designations.make_vec_mut(), transition);
    }
    let lki = Arc::make_mut(&mut state.last_known)
        .insert(record)
        .map_err(|_| ZoneChangeError::IdentityExhausted)?;
    if lki != transition.last_known.id {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    Ok(())
}

fn designation_set_mentions(
    designations: &[super::super::DesignationState],
    old: ObjectId,
) -> bool {
    designations.iter().any(|d| {
        matches!(
            &d.duration,
            Duration::WhileSource(ObjectReference::Live(o))
                | Duration::WhileSourceControlled(ObjectReference::Live(o))
                | Duration::WhileSourceRemainsTapped {
                    source: ObjectReference::Live(o),
                    ..
                } if *o == old
        ) || matches!(d.source, RulesSource::Object(ObjectReference::Live(o)) if o == old)
            || matches!(
                d.value,
                super::super::TypedValue::Object(ObjectReference::Live(o)) if o == old
            )
    })
}

fn update_designations(state: &mut MagicState, transition: &ZoneTransition) {
    let old = transition.old_object;
    if state.components.has_designations()
        && state
            .components
            .values()
            .any(|component| designation_set_mentions(&component.designations, old))
    {
        for (_, component) in Arc::make_mut(&mut state.components).iter_mut() {
            if designation_set_mentions(&component.designations, old) {
                update_designation_set(&mut component.designations, transition);
            }
        }
    }
    if state.has_objects_with_designations() {
        for id in state.objects_with_designations() {
            let needs_update = state
                .objects()
                .get(id)
                .is_some_and(|obj| designation_set_mentions(&obj.designations, old));
            if !needs_update {
                continue;
            }
            let object = state
                .objects_mut()
                .get_mut(id)
                .expect("indexed live object");
            update_designation_set(object.designations.make_vec_mut(), transition);
            object.designations.normalize();
        }
    }
    let Some(game_ref) = state.instances.get(transition.last_known.game) else {
        return;
    };
    let game_needs = designation_set_mentions(&game_ref.designations, old);
    let players_need = game_ref
        .players
        .values()
        .any(|player| designation_set_mentions(&player.designations, old));
    let teams_need = game_ref
        .teams
        .values()
        .any(|team| designation_set_mentions(&team.designations, old));
    if !game_needs && !players_need && !teams_need {
        return;
    }
    let Some(game) = state.instances.get_mut(transition.last_known.game) else {
        return;
    };
    if game_needs {
        update_designation_set(&mut game.designations, transition);
    }
    if players_need {
        for player in game.players.values_mut() {
            if designation_set_mentions(&player.designations, old) {
                update_designation_set(&mut player.designations, transition);
            }
        }
    }
    if teams_need {
        for team in game.teams.values_mut() {
            if designation_set_mentions(&team.designations, old) {
                update_designation_set(&mut team.designations, transition);
            }
        }
    }
}

fn update_designation_set(
    designations: &mut super::super::DesignationSet,
    transition: &ZoneTransition,
) {
    if designations.is_empty() {
        return;
    }
    designation_duration::expire_for_departure(designations, transition.old_object);
    rebind_designation_set(designations, transition);
}

fn rebind_designation_set(
    designations: &mut super::super::DesignationSet,
    transition: &ZoneTransition,
) {
    for designation in designations {
        match &mut designation.duration {
            Duration::WhileSource(source)
            | Duration::WhileSourceControlled(source)
            | Duration::WhileSourceRemainsTapped { source, .. } => {
                update_object_reference(source, transition);
            }
            _ => {}
        }
        if let RulesSource::Object(source) = &mut designation.source {
            update_object_reference(source, transition);
        }
        update_typed_reference(
            &mut designation.value,
            transition.old_object,
            transition.last_known.id,
        );
    }
}

#[cold]
#[inline(never)]
fn rebind_object_information(object: &mut ObjectState, transition: &ZoneTransition) {
    if let Representation::Ability { source, .. } = &mut object.representation {
        update_object_reference(source, transition);
    }
    if let Representation::CardLike(card_like) = &mut object.representation {
        if let Some(copy) = card_like.copy.as_mut() {
            update_object_reference(&mut copy.copied_from, transition);
            if let Some(creator) = &mut copy.creator {
                update_object_reference(creator, transition);
            }
            for layer in &mut copy.beneath {
                update_object_reference(&mut layer.copied_from, transition);
                if let Some(creator) = &mut layer.creator {
                    update_object_reference(creator, transition);
                }
            }
        }
        if let CardSubstrate::Token { created_by, .. } = &mut card_like.substrate {
            update_object_reference(created_by, transition);
        }
    }
    match &mut object.role {
        super::super::ObjectRole::Spell(spell) => {
            update_payment_references(&mut spell.payment, transition);
            // Paid spell selections are information about the paying incarnation.
            // Targets remain live so departure still makes them illegal.
            for reference in &mut spell.choices.ordered_objects {
                update_object_reference(reference, transition);
            }
            if let Some((
                super::super::DefenderRef::Planeswalker(reference)
                | super::super::DefenderRef::Battle(reference),
                _,
            )) = spell
                .choices
                .extras
                .as_deref_mut()
                .and_then(|extras| extras.sneak_defender.as_mut())
            {
                update_object_reference(reference, transition);
            }
        }
        super::super::ObjectRole::StackAbility(ability) => {
            let Ok(()) = ability.try_map_information_references(|reference| {
                update_object_reference(reference, transition);
                Ok::<(), std::convert::Infallible>(())
            });
        }
        super::super::ObjectRole::InherentAbility(ability) => {
            if let Some(subject) = &mut ability.subject {
                update_object_reference(subject, transition);
            }
            if let Representation::InherentAbility(representation) = &mut object.representation {
                representation.subject.clone_from(&ability.subject);
            }
        }
        super::super::ObjectRole::ZoneCard
        | super::super::ObjectRole::Permanent(_)
        | super::super::ObjectRole::Emblem { .. } => {}
    }
}

fn object_information_mentions(object: &ObjectState, old: ObjectId) -> bool {
    let live = ObjectReference::Live(old);
    if let Representation::Ability { source, .. } = &object.representation
        && *source == live
    {
        return true;
    }
    if let Representation::CardLike(card_like) = &object.representation {
        if let Some(copy) = card_like.copy.as_ref()
            && (copy.copied_from == live
                || copy.creator.as_ref() == Some(&live)
                || copy.beneath.iter().any(|layer| {
                    layer.copied_from == live || layer.creator.as_ref() == Some(&live)
                }))
        {
            return true;
        }
        if let CardSubstrate::Token { created_by, .. } = &card_like.substrate
            && *created_by == live
        {
            return true;
        }
    }
    match &object.role {
        super::super::ObjectRole::Spell(spell) => {
            spell
                .payment
                .payments
                .iter()
                .any(|entry| matches!(&entry.source, RulesSource::Object(s) if *s == live))
                || spell.choices.ordered_objects.contains(&live)
                || matches!(
                    spell
                        .choices
                        .extras
                        .as_deref()
                        .and_then(|extras| extras.sneak_defender.as_ref()),
                    Some((
                        super::super::DefenderRef::Planeswalker(r)
                            | super::super::DefenderRef::Battle(r),
                        _,
                    )) if *r == live
                )
        }
        super::super::ObjectRole::StackAbility(_) => true,
        super::super::ObjectRole::InherentAbility(ability) => {
            ability.subject.as_ref() == Some(&live)
        }
        super::super::ObjectRole::ZoneCard
        | super::super::ObjectRole::Permanent(_)
        | super::super::ObjectRole::Emblem { .. } => false,
    }
}

fn update_object_references(state: &mut MagicState, transition: &ZoneTransition) {
    let old = transition.old_object;
    if crate::state::verifying_memos() || state.has_object_information_references() {
        let candidates = state.object_information_reference_candidates();
        if crate::state::verifying_memos() {
            for (id, object) in state.objects().iter() {
                if candidates.binary_search(&id).is_ok() {
                    continue;
                }
                let mut reference = object.clone();
                rebind_object_information(&mut reference, transition);
                assert_eq!(
                    &reference, object,
                    "reference index omitted a changed object"
                );
            }
        }
        for id in candidates {
            let mentions = state
                .objects()
                .get(id)
                .is_some_and(|obj| object_information_mentions(obj, old));
            if !mentions {
                if crate::state::verifying_memos()
                    && let Some(obj) = state.objects().get(id)
                {
                    let mut reference = obj.clone();
                    rebind_object_information(&mut reference, transition);
                    assert_eq!(
                        &reference, obj,
                        "object_information_mentions missed a changed object"
                    );
                }
                continue;
            }
            let object = state
                .objects_mut()
                .get_mut(id)
                .expect("indexed live object");
            rebind_object_information(object, transition);
        }
    }
    let Some(game_ref) = state.instances.get(transition.last_known.game) else {
        return;
    };
    let flows_need = game_ref.flows.iter().any(|(_, flow)| {
        flow.stack.resolving == Some(ObjectReference::Live(old))
            || !flow.pending_triggers.is_empty()
    });
    let subgame_needs = matches!(
        game_ref.execution,
        super::super::ExecutionState::SuspendedBySubgame { .. }
    );
    if !flows_need && !subgame_needs {
        return;
    }
    let Some(game) = state.instances.get_mut(transition.last_known.game) else {
        return;
    };
    if flows_need {
        for (_, flow) in game.flows.iter_mut() {
            if let Some(reference) = &mut flow.stack.resolving {
                update_object_reference(reference, transition);
            }
            for trigger in &mut flow.pending_triggers {
                if let Some(source) = trigger.origin.source_mut() {
                    update_object_reference(source, transition);
                }
                for value in &mut trigger.captured {
                    update_typed_reference(value, old, transition.last_known.id);
                }
            }
        }
    }
    if subgame_needs {
        rebind_suspended_subgame(game, transition);
    }
}

#[cold]
#[inline(never)]
fn rebind_suspended_subgame(
    game: &mut super::super::GameInstanceState,
    transition: &ZoneTransition,
) {
    if let super::super::ExecutionState::SuspendedBySubgame {
        flow,
        source,
        continuation,
        ..
    } = &mut game.execution
    {
        // The physical spell can leave for the child without canceling its
        // suspended instructions. Only the physical stack bookmark expires.
        if let Some(parent_flow) = game.flows.get_mut(*flow)
            && parent_flow.stack.resolving
                == Some(super::super::ObjectReference::LastKnown(
                    transition.last_known.id,
                ))
        {
            parent_flow.stack.resolving = None;
            parent_flow.stack.resolving_since = None;
            parent_flow.stack.resolving_draw_floor = None;
            parent_flow.stack.illegal_slots.clear();
        }
        update_object_reference(source, transition);
        for value in &mut continuation.registers {
            update_typed_reference(value, transition.old_object, transition.last_known.id);
        }
        continuation
            .live_objects
            .retain(|object| *object != transition.old_object);
        if let Some(choices) = &mut continuation.choices {
            for reference in &mut choices.ordered_objects {
                update_object_reference(reference, transition);
            }
        }
    }
}

fn update_payment_references(
    payment: &mut super::super::PaymentRecord,
    transition: &ZoneTransition,
) {
    for entry in &mut payment.payments {
        if let RulesSource::Object(source) = &mut entry.source {
            update_object_reference(source, transition);
        }
    }
}

fn update_mana_sources(state: &mut MagicState, transition: &ZoneTransition) {
    let old = transition.old_object;
    let Some(game_ref) = state.instances.get(transition.last_known.game) else {
        return;
    };
    let needs = game_ref.players.values().any(|player| {
        player.mana.iter().any(|mana| {
            mana.source == ObjectReference::Live(old)
                || mana
                    .cast_only
                    .as_ref()
                    .and_then(|r| r.spell.as_ref())
                    .is_some_and(|s| *s == ObjectReference::Live(old))
        })
    });
    if !needs {
        return;
    }
    let Some(game) = state.instances.get_mut(transition.last_known.game) else {
        return;
    };
    for player in game.players.values_mut() {
        for mana in &mut player.mana {
            update_object_reference(&mut mana.source, transition);
            if let Some(spell) = mana
                .cast_only
                .as_mut()
                .and_then(|restriction| restriction.spell.as_mut())
            {
                update_object_reference(spell, transition);
            }
        }
    }
}

fn update_scheduled_sources(state: &mut MagicState, transition: &ZoneTransition) {
    let Some(game_ref) = state.instances.get(transition.last_known.game) else {
        return;
    };
    if !game_ref
        .flows
        .iter()
        .any(|(_, flow)| flow.turn.schedule.is_some())
    {
        return;
    }
    let Some(game) = state.instances.get_mut(transition.last_known.game) else {
        return;
    };
    for (_, flow) in game.flows.iter_mut() {
        if let Some(schedule) = flow.turn.schedule.as_deref_mut() {
            for turn in schedule
                .upcoming_turns
                .iter_mut()
                .chain(&mut schedule.turns_after_next)
            {
                if let Some(source) = &mut turn.source {
                    update_object_reference(source, transition);
                }
            }
            for control in &mut schedule.controls {
                update_object_reference(&mut control.source, transition);
            }
            for phase in &mut schedule.extra_phases {
                update_object_reference(&mut phase.source, transition);
            }
        }
    }
}

#[cold]
#[inline(never)]
fn update_effects(
    state: &mut MagicState,
    transition: &ZoneTransition,
) -> Result<(), ZoneChangeError> {
    if state.effects().is_empty() {
        return Ok(());
    }
    let expired = state
        .effects()
        .iter()
        .filter_map(|(id, effect)| effect_expires_with_transition(effect, transition).then_some(id))
        .collect::<Vec<_>>();
    for effect in expired {
        state
            .effects_mut()
            .remove(effect)
            .map_err(|_| ZoneChangeError::TransitionMismatch)?;
    }
    state.effects_mut().for_each_mut(|_, effect| {
        if matches!(
            transition.last_known.object.role,
            super::super::ObjectRole::Spell(_)
        ) && let [successor] = transition.successors.as_slice()
            && matches!(
                successor.object.role,
                super::super::ObjectRole::Permanent(_)
            )
            && let Some(reference) = effect.chosen_damage_source_mut()
            && *reference == ObjectReference::Live(transition.old_object)
        {
            *reference = ObjectReference::Live(successor.object.id);
        }
        let mut carried_successor = None;
        if let EffectKind::Continuous(continuous) = &mut effect.kind
            && let AffectedSetPolicy::LockedSpellToPermanent(objects) = &mut continuous.affected
            && objects.contains(&ObjectReference::Live(transition.old_object))
            && matches!(
                transition.last_known.object.role,
                super::super::ObjectRole::Spell(_)
            )
            && let [successor] = transition.successors.as_slice()
            && matches!(
                successor.object.role,
                super::super::ObjectRole::Permanent(_)
            )
        {
            for reference in objects {
                if *reference == ObjectReference::Live(transition.old_object) {
                    *reference = ObjectReference::Live(successor.object.id);
                }
            }
            carried_successor = Some(successor.object.id);
        }
        if let RulesSource::Object(reference) = &mut effect.source {
            update_object_reference(reference, transition);
        }
        for value in &mut effect.captured {
            if let (
                Some(successor),
                super::super::TypedValue::Object(ObjectReference::Live(reference)),
            ) = (carried_successor, &mut *value)
                && *reference == transition.old_object
            {
                *reference = successor;
            } else {
                update_typed_reference(value, transition.old_object, transition.last_known.id);
            }
        }
        if let EffectKind::Scheduled(scheduled) = &mut effect.kind {
            for reference in &mut scheduled.tracked {
                update_object_reference(reference, transition);
            }
        }
    });
    Ok(())
}

fn effect_expires_with_transition(
    effect: &super::super::EffectState,
    transition: &ZoneTransition,
) -> bool {
    let object = transition.old_object;
    if matches!(&effect.kind, EffectKind::Query(rule)
        if rule.query == super::super::REPLACEABLE_TOP_EXILE_GRANT)
        && matches!(effect.captured.as_slice(), [super::super::TypedValue::Object(ObjectReference::Live(card))]
            if *card == object)
    {
        return true;
    }
    if matches!(
        effect.duration,
        Duration::UntilControllerUntap(ObjectReference::Live(source))
            | Duration::WhileSource(ObjectReference::Live(source))
            | Duration::WhileSourceControlled(ObjectReference::Live(source))
            | Duration::WhileSourceRemainsTapped {
                source: ObjectReference::Live(source),
                ..
            } if source == object
    ) {
        return true;
    }
    let EffectKind::Continuous(continuous) = &effect.kind else {
        return false;
    };
    match &continuous.affected {
        AffectedSetPolicy::Dynamic(_) => false,
        AffectedSetPolicy::Locked(objects) => objects.contains(&ObjectReference::Live(object)),
        AffectedSetPolicy::LockedSpellToPermanent(objects) => {
            objects.contains(&ObjectReference::Live(object))
                && !(matches!(
                    transition.last_known.object.role,
                    super::super::ObjectRole::Spell(_)
                ) && matches!(transition.successors.as_slice(), [successor]
                        if matches!(successor.object.role, super::super::ObjectRole::Permanent(_))))
        }
        AffectedSetPolicy::PerPart(parts) => parts
            .iter()
            .any(|part| part.objects.contains(&ObjectReference::Live(object))),
    }
}

fn update_object_reference(reference: &mut ObjectReference, transition: &ZoneTransition) {
    if *reference == ObjectReference::Live(transition.old_object) {
        *reference = ObjectReference::LastKnown(transition.last_known.id);
    }
}

pub(in crate::state) fn successor_matches(transition: &ZoneTransition) -> bool {
    if transition.successors.is_empty() {
        return true;
    }
    if let [successor] = transition.successors.as_slice() {
        if successor.object.provenance.prior_object != Some(transition.old_object)
            || successor.object.provenance.lineage
                != transition.last_known.object.provenance.lineage
            || successor.object.location != successor.to.location
        {
            return false;
        }
        let expected_slice: &[super::super::CardComponentId] =
            match &transition.last_known.object.representation {
                Representation::CardLike(card) => match &card.substrate {
                    CardSubstrate::Components { components, .. } => components.as_slice(),
                    CardSubstrate::Token { .. }
                    | CardSubstrate::Virtual { .. }
                    | CardSubstrate::Opaque { .. } => &[],
                },
                Representation::Ability { .. }
                | Representation::InherentAbility(_)
                | Representation::Emblem { .. } => &[],
            };
        let actual_slice: &[super::super::CardComponentId] = match &successor.object.representation
        {
            Representation::CardLike(card) => match &card.substrate {
                CardSubstrate::Components { components, .. } => components.as_slice(),
                CardSubstrate::Token { .. }
                | CardSubstrate::Virtual { .. }
                | CardSubstrate::Opaque { .. } => &[],
            },
            Representation::Ability { .. }
            | Representation::InherentAbility(_)
            | Representation::Emblem { .. } => &[],
        };
        if expected_slice.len() <= 1 && actual_slice.len() <= 1 {
            return successor.component_lineage.as_slice() == actual_slice
                && actual_slice == expected_slice;
        }
    }
    let expected = component_lineage(&transition.last_known.object)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut observed = BTreeSet::new();
    for successor in &transition.successors {
        if successor.object.provenance.prior_object != Some(transition.old_object)
            || successor.object.provenance.lineage
                != transition.last_known.object.provenance.lineage
            || successor.object.location != successor.to.location
            || successor.component_lineage != component_lineage(&successor.object)
            || successor
                .component_lineage
                .iter()
                .any(|component| !observed.insert(*component))
        {
            return false;
        }
    }
    observed == expected
}

pub(in crate::state) fn validate_source_position(
    state: &MagicState,
    object: &ObjectState,
    expected: u32,
) -> Result<(), ZoneChangeError> {
    let (_, objects) = membership_values(state, object.game, object.location)?;
    let index = objects
        .iter()
        .position(|candidate| *candidate == object.id)
        .ok_or(ZoneChangeError::MissingRegionMembership)?;
    if u32::try_from(index).ok() == Some(expected) {
        Ok(())
    } else {
        Err(ZoneChangeError::TransitionMismatch)
    }
}

pub(in crate::state) fn remove_membership(
    state: &mut MagicState,
    object: &ObjectState,
) -> Result<(), ZoneChangeError> {
    let region = state
        .instances
        .get_mut(object.game)
        .and_then(|game| game.regions.get_mut(object.location.region))
        .ok_or(ZoneChangeError::UnknownRegion)?;
    match object.location.container {
        Some(container) => {
            let objects = &mut region
                .containers
                .get_mut(container)
                .ok_or(ZoneChangeError::UnknownContainer)?
                .objects;
            let index = objects
                .iter()
                .position(|candidate| *candidate == object.id)
                .ok_or(ZoneChangeError::MissingRegionMembership)?;
            objects.remove(index);
        }
        None => {
            if !region.loose_objects.remove_id(object.id) {
                return Err(ZoneChangeError::MissingRegionMembership);
            }
        }
    }
    Ok(())
}

pub(in crate::state) fn add_membership(
    state: &mut MagicState,
    object: &ObjectState,
    placement: RegionPlacement,
) -> Result<(), ZoneChangeError> {
    let region = state
        .instances
        .get_mut(object.game)
        .and_then(|game| game.regions.get_mut(object.location.region))
        .ok_or(ZoneChangeError::UnknownRegion)?;
    let order = match object.location.container {
        Some(container) => {
            region
                .containers
                .get(container)
                .ok_or(ZoneChangeError::UnknownContainer)?
                .order
        }
        None => region.order,
    };
    match object.location.container {
        Some(container) => {
            let objects = &mut region
                .containers
                .get_mut(container)
                .ok_or(ZoneChangeError::UnknownContainer)?
                .objects;
            let index = placement_index(order, placement, objects.len())?;
            objects.insert(index, object.id);
        }
        None => {
            let index = placement_index(order, placement, region.loose_objects.len())?;
            region.loose_objects.insert(index, object.id);
        }
    }
    Ok(())
}

pub(in crate::state) fn placement_index(
    order: RegionOrder,
    placement: RegionPlacement,
    length: usize,
) -> Result<usize, ZoneChangeError> {
    vizier_engine::transition::placement_index(order, placement, length).map_err(Into::into)
}

pub(in crate::state) fn update_components(
    state: &mut MagicState,
    old: &ObjectState,
    successors: &[ZoneSuccessor],
) -> Result<(), ZoneChangeError> {
    let Representation::CardLike(card_like) = &old.representation else {
        return Ok(());
    };
    let CardSubstrate::Components { components, .. } = &card_like.substrate else {
        return Ok(());
    };
    for component in components.iter() {
        let new_id = successors
            .iter()
            .find(|successor| successor.component_lineage.contains(component))
            .map(|successor| successor.object.id);
        let component_id = *component;
        match Arc::make_mut(&mut state.components).update_current_object(
            component_id,
            Some(old.id),
            new_id,
        ) {
            Ok(()) => {}
            Err(false) => return Err(ZoneChangeError::MissingCardComponent),
            Err(true) => return Err(ZoneChangeError::ComponentMismatch),
        }
        if new_id.is_none() {
            add_outside_membership(state, component_id)?;
        }
    }
    Ok(())
}

fn add_outside_membership(
    state: &mut MagicState,
    component: super::super::CardComponentId,
) -> Result<(), ZoneChangeError> {
    let (game, player) = component_retirement_pool(state, component)?;
    let outside = &mut state
        .instances
        .get_mut(game)
        .and_then(|instance| instance.players.get_mut(&player))
        .ok_or(ZoneChangeError::ComponentMismatch)?
        .outside_game;
    // A component bound to the departing live object cannot already belong to
    // an outside pool. Append without rescanning earlier retirements in a batch.
    outside.push(component);
    Ok(())
}

pub(in crate::state) fn component_retirement_pool(
    state: &MagicState,
    component: super::super::CardComponentId,
) -> Result<(super::super::GameInstanceId, vizier_core::PlayerId), ZoneChangeError> {
    use super::super::ComponentOwner;
    let value = state
        .components
        .get(component)
        .ok_or(ZoneChangeError::MissingCardComponent)?;
    match value.owner {
        // Physical player-owned cards outlive a child game. Keep removed cards
        // outside the match's root game, not in a pool retired with the child.
        ComponentOwner::Player(player) => Ok((state.root_game, player)),
        ComponentOwner::Binding(id) => {
            let binding = state
                .owner_bindings
                .get(id)
                .filter(|binding| binding.retired_at.is_none())
                .ok_or(ZoneChangeError::UnknownOwnerBinding)?;
            Ok((binding.game, binding.effective_owner))
        }
    }
}

#[cold]
#[inline(never)]
pub(in crate::state) fn update_relations(
    state: &mut MagicState,
    batch: &ZoneChangeBatch,
) -> Result<(), ZoneChangeError> {
    validate_relation_transitions(state, batch)?;
    for relation in &batch.relations {
        let before = state
            .relations()
            .get(relation.old_relation)
            .ok_or(ZoneChangeError::UnknownRelation)?;
        if before != &relation.before {
            return Err(ZoneChangeError::TransitionMismatch);
        }
        state
            .relations_mut()
            .remove(relation.old_relation)
            .map_err(|_| ZoneChangeError::UnknownRelation)?;
        if let Some(after) = &relation.new_relation {
            let id = state
                .relations_mut()
                .insert(after.clone())
                .map_err(|_| ZoneChangeError::IdentityExhausted)?;
            if id != after.id {
                return Err(ZoneChangeError::TransitionMismatch);
            }
        }
    }
    Ok(())
}

#[cold]
#[inline(never)]
pub(in crate::state) fn validate_relation_transitions(
    state: &MagicState,
    batch: &ZoneChangeBatch,
) -> Result<(), ZoneChangeError> {
    if state.relations().is_empty() && batch.relations.is_empty() {
        return Ok(());
    }
    let expected = relation_transitions(state, &batch.transitions);
    if expected.len() != batch.relations.len() {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    for change in &batch.relations {
        let before = expected
            .iter()
            .find(|expected| expected.old_relation == change.old_relation)
            .map(|expected| &expected.before)
            .ok_or(ZoneChangeError::TransitionMismatch)?;
        if before != &change.before {
            return Err(ZoneChangeError::TransitionMismatch);
        }
        if let Some(after) = &change.new_relation {
            let expected_generation = change
                .old_relation
                .generation
                .checked_add(1)
                .ok_or(ZoneChangeError::IdentityExhausted)?;
            if after.id != RelationId::from_parts(change.old_relation.slot, expected_generation)
                || after.game != before.game
                || after.kind != before.kind
                || !endpoint_follows_zone_change(before.from, after.from, &batch.transitions)
                || !endpoint_follows_zone_change(before.to, after.to, &batch.transitions)
            {
                return Err(ZoneChangeError::TransitionMismatch);
            }
        }
    }
    Ok(())
}

pub(in crate::state) fn endpoint_follows_zone_change(
    before: RelationEndpoint,
    after: RelationEndpoint,
    transitions: &[ZoneTransition],
) -> bool {
    let RelationEndpoint::Object(old) = before else {
        return before == after;
    };
    let Some(transition) = transitions
        .iter()
        .find(|transition| transition.old_object == old)
    else {
        return before == after;
    };
    transition
        .successors
        .iter()
        .any(|successor| after == RelationEndpoint::Object(successor.object.id))
}

#[cold]
#[inline(never)]
pub(in crate::state) fn update_records(
    state: &mut MagicState,
    batch: &ZoneChangeBatch,
) -> Result<(), ZoneChangeError> {
    let expected = record_transitions(state, &batch.transitions)?;
    if batch.records != expected {
        return Err(ZoneChangeError::TransitionMismatch);
    }
    for change in &batch.records {
        let record = state
            .records_mut()
            .get_mut(change.record)
            .ok_or(ZoneChangeError::UnknownRecord)?;
        if record != &change.before {
            return Err(ZoneChangeError::TransitionMismatch);
        }
        *record = change.after.clone();
    }
    Ok(())
}

pub(in crate::state) fn update_record_reference_values(
    record: &mut super::super::ExtensionRecord,
    old_object: ObjectId,
    last_known: LastKnownId,
) {
    for field in record.fields.iter_mut().flatten() {
        match field {
            super::super::RecordValue::Scalar(value) => {
                update_typed_reference(value, old_object, last_known);
            }
            super::super::RecordValue::List(values) => {
                for value in values {
                    update_typed_reference(value, old_object, last_known);
                }
            }
            super::super::RecordValue::Record(_) => {}
        }
    }
}

pub(in crate::state) fn update_typed_reference(
    value: &mut super::super::TypedValue,
    old_object: ObjectId,
    last_known: LastKnownId,
) {
    if let super::super::TypedValue::Object(reference) = value
        && *reference == ObjectReference::Live(old_object)
    {
        *reference = ObjectReference::LastKnown(last_known);
    }
}

fn knowledge_grant_affected(
    source: &RulesSource,
    duration: &super::super::Duration,
    old: ObjectId,
    subject_left: bool,
) -> bool {
    subject_left
        || matches!(
            duration,
            super::super::Duration::WhileSource(ObjectReference::Live(object))
                | super::super::Duration::WhileSourceControlled(ObjectReference::Live(object))
                | super::super::Duration::WhileSourceRemainsTapped {
                    source: ObjectReference::Live(object),
                    ..
                }
                if *object == old
        )
        || matches!(
            source,
            RulesSource::Object(ObjectReference::Live(object)) if *object == old
        )
}

pub(in crate::state) fn update_knowledge(state: &mut MagicState, transition: &ZoneTransition) {
    let Some(game_ref) = state.instances.get(transition.last_known.game) else {
        return;
    };
    let old = transition.old_object;
    let any_affected = game_ref.knowledge.viewers.values().any(|knowledge| {
        knowledge
            .controlled_player_grants
            .iter()
            .any(|g| knowledge_grant_affected(&g.source, &g.duration, old, false))
            || knowledge
                .object_grants
                .iter()
                .any(|g| knowledge_grant_affected(&g.source, &g.duration, old, g.object == old))
            || knowledge
                .component_grants
                .iter()
                .any(|g| knowledge_grant_affected(&g.source, &g.duration, old, false))
            || knowledge
                .region_grants
                .iter()
                .any(|g| knowledge_grant_affected(&g.source, &g.duration, old, false))
    });
    if !any_affected {
        return;
    }
    let Some(game) = state.instances.get_mut(transition.last_known.game) else {
        return;
    };
    for knowledge in game.knowledge.viewers.values_mut() {
        knowledge.controlled_player_grants.retain_mut(|grant| {
            retain_knowledge_grant(&mut grant.source, &grant.duration, transition, false)
        });
        knowledge.object_grants.retain_mut(|grant| {
            retain_knowledge_grant(
                &mut grant.source,
                &grant.duration,
                transition,
                grant.object == transition.old_object,
            )
        });
        knowledge.component_grants.retain_mut(|grant| {
            retain_knowledge_grant(&mut grant.source, &grant.duration, transition, false)
        });
        knowledge.region_grants.retain_mut(|grant| {
            retain_knowledge_grant(&mut grant.source, &grant.duration, transition, false)
        });
    }
}

pub(in crate::state) fn retain_knowledge_grant(
    source: &mut RulesSource,
    duration: &super::super::Duration,
    transition: &ZoneTransition,
    subject_left: bool,
) -> bool {
    if subject_left
        || matches!(
            duration,
            super::super::Duration::WhileSource(ObjectReference::Live(object))
                | super::super::Duration::WhileSourceControlled(ObjectReference::Live(object))
                | super::super::Duration::WhileSourceRemainsTapped {
                    source: ObjectReference::Live(object),
                    ..
                }
                if *object == transition.old_object
        )
    {
        return false;
    }
    if let RulesSource::Object(reference) = source
        && *reference == ObjectReference::Live(transition.old_object)
    {
        *reference = ObjectReference::LastKnown(transition.last_known.id);
    }
    true
}

pub(in crate::state) fn update_combat(state: &mut MagicState, transition: &ZoneTransition) {
    let Some(game_ref) = state.instances.get(transition.last_known.game) else {
        return;
    };
    if !game_ref.flows.iter().any(|(_, flow)| flow.combat.is_some()) {
        return;
    }
    let old = transition.old_object;
    for (_, flow) in state
        .instances
        .get_mut(transition.last_known.game)
        .into_iter()
        .flat_map(|game| game.flows.iter_mut())
    {
        let Some(combat) = &mut flow.combat else {
            continue;
        };
        super::super::remove_from_combat(combat, old);
        for attacker in &mut combat.attackers {
            if attacker.blockers_seen.remove(&ObjectReference::Live(old)) {
                attacker
                    .blockers_seen
                    .insert(ObjectReference::LastKnown(transition.last_known.id));
            }
            replace_declared_defender(
                &mut attacker.declared_defender,
                old,
                transition.last_known.id,
            );
            if attacker
                .current_defender
                .as_ref()
                .is_some_and(|defender| defender_is_live_object(defender, old))
            {
                attacker.current_defender = None;
            }
        }
    }
}

pub(in crate::state) fn replace_declared_defender(
    defender: &mut DefenderRef,
    old: ObjectId,
    last_known: LastKnownId,
) {
    let reference = match defender {
        DefenderRef::Planeswalker(reference) | DefenderRef::Battle(reference) => reference,
        DefenderRef::Player(_) => return,
    };
    if *reference == ObjectReference::Live(old) {
        *reference = ObjectReference::LastKnown(last_known);
    }
}

pub(in crate::state) fn defender_is_live_object(defender: &DefenderRef, object: ObjectId) -> bool {
    matches!(
        defender,
        DefenderRef::Planeswalker(ObjectReference::Live(candidate))
            | DefenderRef::Battle(ObjectReference::Live(candidate))
            if *candidate == object
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneChangeError {
    EmptyBatch,
    UnknownObject,
    DuplicateObject,
    CrossGameBatch,
    IdentityExhausted,
    MissingCardComponent,
    ComponentMismatch,
    UnknownOwnerBinding,
    UnknownTeam,
    UnknownLastKnown,
    UnknownRelation,
    UnknownRecord,
    UnknownRegion,
    UnknownContainer,
    MissingRegionMembership,
    InvalidPlacement,
    InvalidLibraryPlacementEvidence,
    TransitionMismatch,
    StaleBatch,
    JournalCapacity,
    Characteristics(CharacteristicError),
    State(StateValidationError),
}

impl fmt::Display for ZoneChangeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Characteristics(error) => write!(formatter, "characteristics: {error}"),
            Self::State(error) => write!(formatter, "state validation: {error}"),
            other => formatter.write_str(match other {
                Self::EmptyBatch => "zone-change batch is empty",
                Self::UnknownObject => "zone-change object is stale or unknown",
                Self::DuplicateObject => "zone-change batch repeats an object",
                Self::CrossGameBatch => "zone-change batch crosses game instances",
                Self::IdentityExhausted => "zone-change identity space is exhausted",
                Self::MissingCardComponent => "card object has no valid component",
                Self::ComponentMismatch => "component is not bound to the old object",
                Self::UnknownOwnerBinding => "component owner binding is unknown",
                Self::UnknownTeam => "region team is unknown",
                Self::UnknownLastKnown => "last-known reference is unknown",
                Self::UnknownRelation => "zone-transition relation is unknown",
                Self::UnknownRecord => "zone-transition extension record is unknown",
                Self::UnknownRegion => "zone-change region is unknown",
                Self::UnknownContainer => "zone-change container is unknown",
                Self::MissingRegionMembership => "object is absent from its source region",
                Self::InvalidPlacement => "destination placement is out of bounds",
                Self::InvalidLibraryPlacementEvidence => {
                    "library placement evidence contradicts the batch"
                }
                Self::TransitionMismatch => "zone transition does not match its old object",
                Self::StaleBatch => "zone-change batch no longer matches the state cursor",
                Self::JournalCapacity => "zone-change undo journal capacity exceeded",
                Self::Characteristics(_) | Self::State(_) => unreachable!(),
            }),
        }
    }
}

impl std::error::Error for ZoneChangeError {}
