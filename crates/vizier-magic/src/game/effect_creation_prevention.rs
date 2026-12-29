fn push_flying_creature_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(super::prevention::flying_creature_shield_event(
        engine,
        effect_id,
        RulesSource::Object(object.clone()),
        ability.controller,
        ability.program,
    ));
    Ok(())
}

fn push_attacking_creatures_without_flying_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(
        super::prevention::attacking_creatures_without_flying_shield_event(
            engine,
            effect_id,
            RulesSource::Object(object.clone()),
            player,
            ability.program,
        ),
    );
    Ok(())
}

fn push_object_damage_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(super::prevention::object_damage_shield_event(
        engine,
        effect_id,
        RulesSource::Object(ability.source.clone()),
        ability.controller,
        ability.program,
        target,
    )?);
    Ok(())
}

fn push_combat_damage_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(super::prevention::stack_ability_combat_damage_shield_event(
        engine, effect_id, ability,
    ));
    Ok(())
}

fn push_source_damage_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ObjectReference::Live(source) = ability.source else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(super::prevention::chosen_source_shield_event(
        engine,
        effect_id,
        RulesSource::Object(ability.source.clone()),
        ability.controller,
        ability.program,
        super::prevention::ChosenSourceShield {
            source: ObjectReference::Live(source),
            predicate: crate::state::CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE,
            extra: None,
            filter: crate::state::ChosenSourceFilter::Any,
        },
    ));
    Ok(())
}

fn push_object_combat_damage_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(
        super::prevention::stack_ability_object_combat_damage_shield_event(
            engine, effect_id, ability, target,
        )?,
    );
    Ok(())
}

fn push_source_combat_damage_prevention<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    // A known source incarnation that has left cannot deal future combat
    // damage. Do not attach its shield to the successor. An unknown object
    // still reaches the normal validation and is rejected.
    if let TargetRef::Object(object) = target
        && engine.object(*object).is_none()
    {
        let mut source = ObjectReference::Live(*object);
        if engine.resume_information_reference(&mut source).is_some()
            && matches!(source, ObjectReference::LastKnown(_))
        {
            return Ok(());
        }
    }
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(
        super::prevention::stack_ability_source_combat_damage_shield_event(
            engine, effect_id, ability, target,
        )?,
    );
    Ok(())
}

fn push_source_combat_damage_payment_permission<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ProgramEffect::CreatePreventionPaymentPermission {
        target,
        cost: generic_cost,
        color: Some(color),
        colored_cost,
        source_only: true,
        amount,
    } = effect
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let payment = super::prevention::SourceCombatDamagePayment {
        target,
        generic_cost,
        color,
        colored_cost,
        amount,
    };
    let engine = engine.into();
    let shield_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(
        super::prevention::stack_ability_source_combat_damage_shield_event(
            engine,
            shield_id,
            ability,
            &payment.target,
        )?,
    );
    let permission_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(
        super::prevention::stack_ability_source_combat_damage_payment_permission_event(
            engine,
            permission_id,
            ability,
            &payment,
        )?,
    );
    Ok(())
}
