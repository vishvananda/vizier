use super::{ChosenSourceShield, PREVENTION_PAYMENT_ACTION_RULE, PreventionPaymentPermission};
use crate::game::{EngineFault, query::RulesQuery};
use crate::state::{
    ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, COMBAT_DAMAGE_PREVENTION_PREDICATE, Color,
    DAMAGE_PREVENTION_REPLACEMENT_CLASS, DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE, Duration,
    EffectId, EffectKind, EffectState, FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE,
    LOCKED_DAMAGE_PREVENTION_PREDICATE, MagicEventKind, ManaKind, ManaRequirement,
    OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE, OBJECT_DAMAGE_PREVENTION_PREDICATE, ObjectReference,
    PredicateId, PreventionEffect, ReplacementEffect, RuleQueryEffect, RuleQueryKind, RuleTag,
    RulesSource, SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE, StackAbilityState, TargetRef,
    TurnIdRef, TypedValue,
};
use vizier_content_magic::ProgramId;
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

pub(in crate::game) struct SourceCombatDamagePayment {
    pub(in crate::game) target: TargetRef,
    pub(in crate::game) generic_cost: u32,
    pub(in crate::game) color: ManaKind,
    pub(in crate::game) colored_cost: u32,
    pub(in crate::game) amount: i64,
}

pub(in crate::game) fn flying_creature_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(i64::MAX),
        }),
        captured: vec![TypedValue::Player(controller)],
    }))
}

pub(in crate::game) fn attacking_creatures_without_flying_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(i64::MAX),
        }),
        captured: vec![TypedValue::Player(controller)],
    }))
}

pub(in crate::game) fn payment_permission<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
) -> Option<PreventionPaymentPermission> {
    let engine = engine.into();
    let effect = engine.effect(effect_id)?;
    let EffectKind::Query(query) = &effect.kind else {
        return None;
    };
    if query.kind != RuleQueryKind::Permission
        || query.query != PREVENTION_PAYMENT_ACTION_RULE
        || !engine.duration_active(&effect.duration)
    {
        return None;
    }
    let (target, cost, requirements, source_only, amount) = match effect.captured.as_slice() {
        [
            target,
            TypedValue::Integer(cost),
            TypedValue::Integer(amount),
        ] => {
            let cost = u32::try_from(cost.get()).ok().filter(|value| *value > 0)?;
            (
                target,
                cost,
                vec![ManaRequirement::Generic(i64::from(cost).into())],
                false,
                (*amount > CheckedI64::ZERO).then_some(amount.get())?,
            )
        }
        [
            target,
            TypedValue::Integer(generic),
            TypedValue::Integer(color),
            TypedValue::Integer(colored),
            TypedValue::Integer(amount),
            TypedValue::Bool(source_only),
        ] if *source_only => {
            let generic = u32::try_from(generic.get())
                .ok()
                .filter(|value| *value > 0)?;
            let colored_amount = u32::try_from(colored.get())
                .ok()
                .filter(|value| *value > 0)?;
            let color = mana_color(color.get())?;
            let cost = generic.checked_add(colored_amount)?;
            (
                target,
                cost,
                vec![
                    ManaRequirement::Generic(i64::from(generic).into()),
                    ManaRequirement::Colored(color, i64::from(colored_amount).into()),
                ],
                true,
                (*amount > CheckedI64::ZERO).then_some(amount.get())?,
            )
        }
        _ => return None,
    };
    let target = match target {
        TypedValue::Player(player) if engine.player(*player).is_some() => {
            TargetRef::Player(*player)
        }
        TypedValue::Object(ObjectReference::Live(object)) if engine.object(*object).is_some() => {
            TargetRef::Object(*object)
        }
        _ => return None,
    };
    Some(PreventionPaymentPermission {
        source: effect.source.clone(),
        controller: effect.controller?,
        program: effect.program,
        target,
        cost,
        requirements,
        source_only,
        amount,
    })
}

fn mana_color(value: i64) -> Option<Color> {
    match value {
        0 => Some(Color::White),
        1 => Some(Color::Blue),
        2 => Some(Color::Black),
        3 => Some(Color::Red),
        4 => Some(Color::Green),
        _ => None,
    }
}

pub(in crate::game) fn shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectId,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
    amount: i64,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    shield_event_from_source(
        engine,
        id,
        RulesSource::Object(ObjectReference::Live(source)),
        controller,
        program,
        target,
        amount,
    )
}

pub(in crate::game) fn shield_event_from_source<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
    amount: i64,
) -> Result<MagicEventKind, EngineFault> {
    shield_event_from_source_with_rider(
        engine,
        id,
        &ShieldEventRequest {
            source,
            controller,
            program,
            target,
            amount,
            counter_rider: None,
        },
    )
}

pub(in crate::game) struct CounterRiderRequest {
    pub counter_kind: i64,
    pub definition: vizier_content_magic::AbilityDefId,
}

pub(in crate::game) const COUNTER_RIDER_SCHEDULE: RuleTag = RuleTag(603_015);

pub(in crate::game) struct ShieldEventRequest<'a> {
    pub source: RulesSource,
    pub controller: PlayerId,
    pub program: ProgramId,
    pub target: &'a TargetRef,
    pub amount: i64,
    pub counter_rider: Option<CounterRiderRequest>,
}

pub(in crate::game) fn shield_event_from_source_with_rider<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    request: &ShieldEventRequest<'_>,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let captured = locked_target(engine, request.target)?;
    let shield = CheckedI64::from(request.amount);
    if shield <= CheckedI64::ZERO {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: request.source.clone(),
        controller: Some(request.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program: request.program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(LOCKED_DAMAGE_PREVENTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield,
        }),
        captured: vec![captured],
    })))
}

pub(in crate::game) fn counter_rider_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    request: &ShieldEventRequest<'_>,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let rider = request
        .counter_rider
        .as_ref()
        .ok_or(EngineFault::ProgramEvaluation)?;
    super::super::source_counter::kind_id_from_runtime_tag(rider.counter_kind)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let ability = engine
        .pack
        .catalog()
        .linked_ability_pair(rider.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let RulesSource::Object(source) = &request.source else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    };
    let captured = vec![
        locked_target(engine, request.target)?,
        TypedValue::Integer(CheckedI64::ZERO),
    ];
    Ok(super::super::schedule::effect_event(
        engine,
        id,
        super::super::schedule::DelayedTriggerSpec {
            source: source.clone(),
            controller: request.controller,
            program: request.program,
            ability,
            event_kind: COUNTER_RIDER_SCHEDULE,
            captured,
            cancellation_cost: None,
            // The rider waits for the next end step, which is the next turn's
            // when the shield is created during this turn's end step. Its
            // schedule registration removes it once it triggers.
            duration: Duration::Permanent,
        },
    ))
}

pub(in crate::game) fn payment_permission_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
    cost: u32,
    amount: i64,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let captured = locked_target(engine, target)?;
    if cost == 0 || amount <= 0 {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ObjectReference::Live(source)),
        controller: Some(spell.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program: spell.program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: PREVENTION_PAYMENT_ACTION_RULE,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            captured,
            TypedValue::Integer(CheckedI64::from(i64::from(cost))),
            TypedValue::Integer(CheckedI64::from(amount)),
        ],
    })))
}

pub(in crate::game) fn source_combat_damage_payment_permission_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectId,
    spell: &crate::state::SpellState,
    payment: &SourceCombatDamagePayment,
) -> Result<MagicEventKind, EngineFault> {
    source_combat_damage_payment_permission_event_from_source(
        engine,
        id,
        RulesSource::Object(ObjectReference::Live(source)),
        spell.program,
        payment,
    )
}

pub(in crate::game) fn stack_ability_source_combat_damage_payment_permission_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    ability: &StackAbilityState,
    payment: &SourceCombatDamagePayment,
) -> Result<MagicEventKind, EngineFault> {
    source_combat_damage_payment_permission_event_from_source(
        engine,
        id,
        RulesSource::Object(ability.source.clone()),
        ability.program,
        payment,
    )
}

fn source_combat_damage_payment_permission_event_from_source<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    program: ProgramId,
    payment: &SourceCombatDamagePayment,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(target_object) = &payment.target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    let controller = engine
        .controller(*target_object)
        .ok_or(EngineFault::Characteristics)?;
    let captured = locked_target(engine, &payment.target)?;
    if payment.generic_cost == 0
        || payment.colored_cost == 0
        || payment.amount <= 0
        || payment.color == ManaKind::Colorless
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: PREVENTION_PAYMENT_ACTION_RULE,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            captured,
            TypedValue::Integer(CheckedI64::from(i64::from(payment.generic_cost))),
            TypedValue::Integer(CheckedI64::from(i64::from(mana_kind_tag(payment.color)))),
            TypedValue::Integer(CheckedI64::from(i64::from(payment.colored_cost))),
            TypedValue::Integer(CheckedI64::from(payment.amount)),
            TypedValue::Bool(true),
        ],
    })))
}

const fn mana_kind_tag(kind: ManaKind) -> u8 {
    match kind {
        ManaKind::White => 0,
        ManaKind::Blue => 1,
        ManaKind::Black => 2,
        ManaKind::Red => 3,
        ManaKind::Green => 4,
        ManaKind::Colorless => 5,
    }
}

fn locked_target<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
) -> Result<TypedValue, EngineFault> {
    let engine = engine.into();
    match target {
        TargetRef::Player(player) => Ok(TypedValue::Player(*player)),
        TargetRef::Object(object) if engine.object(*object).is_some() => {
            Ok(TypedValue::Object(ObjectReference::Live(*object)))
        }
        TargetRef::Object(_) => Err(EngineFault::Characteristics),
        TargetRef::Team(_) => Err(EngineFault::UnsupportedTeamTarget),
    }
}

pub(in crate::game) fn trigger_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    stack_object: &ObjectReference,
    ability: &StackAbilityState,
    target: &TargetRef,
    amount: i64,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    shield_event_from_source(
        engine,
        effect_id,
        RulesSource::Object(stack_object.clone()),
        ability.controller,
        ability.program,
        target,
        amount,
    )
}

pub(in crate::game) fn trigger_shield_event_with_counter_rider<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    stack_object: &ObjectReference,
    ability: &StackAbilityState,
    target: &TargetRef,
    amount: i64,
    rider: CounterRiderRequest,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let rider_effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let request = ShieldEventRequest {
        source: RulesSource::Object(stack_object.clone()),
        controller: ability.controller,
        program: ability.program,
        target,
        amount,
        counter_rider: Some(rider),
    };
    Ok(vec![
        shield_event_from_source_with_rider(engine, effect_id, &request)?,
        counter_rider_event(engine, rider_effect_id, &request)?,
    ])
}

pub(in crate::game) fn chosen_source_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    rules_source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    selection: ChosenSourceShield,
) -> MagicEventKind {
    let engine = engine.into();
    let mut captured = vec![
        TypedValue::Player(controller),
        TypedValue::Object(selection.source),
    ];
    captured.extend(selection.extra);
    let predicate = if selection.filter == crate::state::ChosenSourceFilter::Any {
        selection.predicate
    } else {
        let (kind, mask) = selection.filter.operands();
        captured.extend([
            TypedValue::Integer(CheckedI64::new(kind)),
            TypedValue::Integer(CheckedI64::new(mask)),
        ]);
        super::FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
    };
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: rules_source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: if predicate == CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE {
            EffectKind::Replacement(ReplacementEffect {
                proposal_kind: ProposalKind::Damage,
                predicate: Some(predicate),
                priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                remaining: Some(CheckedI64::new(1)),
            })
        } else {
            EffectKind::Prevention(PreventionEffect {
                proposal_kind: ProposalKind::Damage,
                predicate: Some(predicate),
                priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                shield: CheckedI64::new(i64::MAX),
            })
        },
        captured,
    }))
}

pub(in crate::game) fn chosen_source_redirection_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    rules_source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    chosen_source: ObjectReference,
    target: ObjectId,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: rules_source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            remaining: Some(CheckedI64::new(1)),
        }),
        captured: vec![
            TypedValue::Player(controller),
            TypedValue::Object(chosen_source),
            TypedValue::Object(ObjectReference::Live(target)),
        ],
    }))
}

pub(in crate::game) fn chosen_source_redirection_to_target_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    rules_source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    chosen_source: ObjectReference,
    target: ObjectId,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: rules_source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            remaining: Some(CheckedI64::new(1)),
        }),
        captured: vec![
            TypedValue::Player(controller),
            TypedValue::Object(chosen_source),
            TypedValue::Object(ObjectReference::Live(target)),
        ],
    }))
}

pub(in crate::game) fn damage_redirection_to_player_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    ability: &StackAbilityState,
    target: &TargetRef,
    player: PlayerId,
    amount: i64,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let target = crate::game::object_target(target)?;
    let target = match &ability.source {
        ObjectReference::LastKnown(id)
            if engine
                .last_known(*id)
                .is_some_and(|snapshot| snapshot.object.id == target) =>
        {
            ability.source.clone()
        }
        _ => ObjectReference::Live(target),
    };
    if amount <= 0 {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ability.source.clone()),
        controller: Some(ability.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program: ability.program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            remaining: Some(CheckedI64::new(amount)),
        }),
        captured: vec![TypedValue::Player(player), TypedValue::Object(target)],
    })))
}

pub(in crate::game) fn combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectId,
    spell: &crate::state::SpellState,
) -> MagicEventKind {
    combat_damage_shield_event_from_source(
        engine,
        id,
        RulesSource::Object(ObjectReference::Live(source)),
        spell.controller,
        spell.program,
    )
}

pub(in crate::game) fn stack_ability_combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    ability: &StackAbilityState,
) -> MagicEventKind {
    combat_damage_shield_event_from_source(
        engine,
        id,
        RulesSource::Object(ability.source.clone()),
        ability.controller,
        ability.program,
    )
}

fn combat_damage_shield_event_from_source<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(COMBAT_DAMAGE_PREVENTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(i64::MAX),
        }),
        captured: Vec::new(),
    }))
}

pub(in crate::game) fn object_combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    captured_combat_damage_shield_event(
        engine,
        id,
        RulesSource::Object(ObjectReference::Live(source)),
        spell.controller,
        spell.program,
        target,
        OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    )
}

pub(in crate::game) fn stack_ability_object_combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    captured_combat_damage_shield_event(
        engine,
        id,
        RulesSource::Object(ability.source.clone()),
        ability.controller,
        ability.program,
        target,
        OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    )
}

pub(in crate::game) fn object_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(target) = *target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    if engine.object(target).is_none() {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(OBJECT_DAMAGE_PREVENTION_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(i64::MAX),
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    })))
}

pub(in crate::game) fn source_combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    source_combat_damage_shield_event_from_source(
        engine,
        id,
        RulesSource::Object(ObjectReference::Live(source)),
        spell.controller,
        spell.program,
        target,
    )
}

pub(in crate::game) fn source_combat_damage_shield_event_from_source<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    captured_combat_damage_shield_event(
        engine,
        id,
        source,
        controller,
        program,
        target,
        SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    )
}

pub(in crate::game) fn stack_ability_source_combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    captured_combat_damage_shield_event(
        engine,
        id,
        RulesSource::Object(ability.source.clone()),
        ability.controller,
        ability.program,
        target,
        SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    )
}

fn captured_combat_damage_shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: RulesSource,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
    predicate: PredicateId,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(target) = *target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    if engine.object(target).is_none() {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source,
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Prevention(PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(predicate),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(i64::MAX),
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    })))
}
