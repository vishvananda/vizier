pub(super) fn stack_effect_boundary_plan(
    engine: &MagicEngine,
    reference: &ObjectReference,
    commit: StackEffectCommit,
) -> Result<BoundaryPlan, Box<super::prevention::DamageOrderChoice>> {
    let object = crate::state::object_information::incarnation(&engine.state, reference)
        .expect("the resolution source was validated before planning");
    let StackEffectCommit {
        reveal_grants,
        finalize,
        mut source_plan,
        payment_change,
        mut mutations,
        mut after,
        damage,
        draws,
        random_discards,
        requests,
        payment_zone_changes,
        conditional_zone_moves,
        library_edits,
    } = commit;
    match damage {
        super::prevention::DamageResolution::Complete {
            damage,
            mutations: mut prevention,
        } => {
            mutations.append(&mut prevention);
            if let Some(damage) = damage {
                mutations.push(MagicEventKind::DamageDealt(damage));
            }
        }
        super::prevention::DamageResolution::Choice(choice) => {
            return Err(Box::new(choice));
        }
    }
    let mut zone_change_batches = Vec::new();
    if !requests.is_empty() {
        zone_change_batches.push(requests);
    }
    if finalize && matches!(reference, ObjectReference::Live(_)) {
        zone_change_batches.push(vec![ZoneChangeRequest::retire(object)]);
    }
    let has_resource_payment = !payment_zone_changes.is_empty()
        || !payment_change.is_empty()
        || !source_plan.mutations.is_empty()
        || !source_plan.zone_change_batches.is_empty();
    let mut before = (engine.active_flow().stack.resolving.as_ref() != Some(reference))
        .then(|| start_resolving(engine, object))
        .into_iter()
        .collect::<Vec<_>>();
    let (mut middle, mut payment_after) = super::collect_evidence::payment_events(payment_change);
    if has_resource_payment {
        before.append(&mut source_plan.mutations);
        if payment_zone_changes.is_empty() {
            middle.append(&mut mutations);
        }
    } else {
        before.append(&mut mutations);
    }
    if finalize {
        after.push(stop_resolving(engine, object));
    }
    payment_after.append(&mut mutations);
    Ok(BoundaryPlan {
        lifelink: None,
        reveal_grants,
        payment_prefix: Vec::new(),
        before,
        before_zone_change_batches: source_plan.zone_change_batches,
        middle,
        middle_zone_change_batches: (!payment_zone_changes.is_empty())
            .then_some(payment_zone_changes)
            .into_iter()
            .collect(),
        post_middle: payment_after,
        conditional_zone_moves,
        library_edits: Vec::new(),
        ordered_draws: Vec::new(),
        draws,
        random_discards,
        zone_change_batches,
        post_zone_change_library_edits: library_edits,
        after,
        mana_activations: source_plan.mana_activations,
    })
}

/// Program selection shared by live trigger enqueue and independent construction.
pub(in crate::game) fn resolution_program(
    ability: &AbilityDefinition,
) -> vizier_content_magic::ProgramId {
    ability
        .programs
        .resolution
        .or(ability.programs.event_body)
        .unwrap_or(CORE_SPELL_PROGRAM)
}
