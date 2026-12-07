//! Life changes bound to their observed event and printed beneficiary.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, SourceTapCondition, TriggerControllerScope, TriggerEffect, TriggerPlayer,
    TriggerStep, TriggerSubject,
};

use super::{
    Lowered, Source, aura, conditions, counter_observers, is_source_entry, observed_pump,
    player_events, single_operation, spell_program, unannounced,
};

pub(super) fn entry_draw_and_loss(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let effect = crate::compiler_draw_life::draw_then_loss(spell_program::bound_draw_count(body)?);
    Some((
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            effect,
        ),
        "card_flow.bound_draw_life",
        "card_flow.bound_draw_life",
    ))
}

pub(super) fn fixed_draw_and_loss(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use crate::{AbilityZone, ability_spec, compiler_triggers};
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef};

    let effects = player_events::controller_draw_and_loss(body, 1)?;
    let ast = match event {
        event if is_source_entry(event) => compiler_triggers::source_zone_change_effects_ast(
            None,
            Some(AbilityZone::Battlefield),
            effects,
        ),
        event if super::zone_triggers::is_source_death(event) => {
            compiler_triggers::source_zone_change_effects_ast(
                Some(AbilityZone::Battlefield),
                Some(AbilityZone::Graveyard),
                effects,
            )
        }
        EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => ability_spec::trigger_ast(
            compiler_triggers::source_attack_draw::source_attack_trigger(),
            effects,
        ),
        _ => {
            let trigger = super::step_player_events::boundary_trigger(event)?;
            if trigger.step != Some(TriggerStep::Upkeep)
                || !matches!(
                    trigger.controller_scope,
                    TriggerControllerScope::SourceController | TriggerControllerScope::Any
                )
            {
                return None;
            }
            ability_spec::trigger_ast(trigger, effects)
        }
    };
    Some((
        ast,
        "trigger.controller_draw_then_lose_life",
        "card_flow.fixed_draw_then_lose_life",
    ))
}

pub(super) fn target_draw_and_loss(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use crate::{AbilityZone, TargetSpecPredicate, ability_spec, compiler_triggers};

    let target = super::single_announced_target(announcement)?;
    if !spell_program::plain_player(target) {
        return None;
    }
    let effects = player_events::draw_and_loss(
        body,
        EffectRecipient::Target,
        1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS),
    )?;
    let mut ast = match event {
        event if is_source_entry(event) => compiler_triggers::source_zone_change_effects_ast(
            None,
            Some(AbilityZone::Battlefield),
            effects,
        ),
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => ability_spec::trigger_ast(
            ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            ),
            effects,
        ),
        _ => return None,
    };
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(ability_spec::one(TargetSpecPredicate::Player));
    Some((
        ast,
        "trigger.target_draw_then_lose_life",
        "card_flow.fixed_draw_then_lose_life",
    ))
}

pub(super) fn source_entry_life_sequence(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Expr::Constant, Instruction::Effect, Operation, PlayerRef::AbilityController, PlayerSet,
    };

    if !is_source_entry(event) || !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation: first, ..
        },
        Effect {
            operation: second, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (effects, mechanic) = match (first, second) {
        (
            Operation::LoseLife {
                players: PlayerSet::OpponentsOf(AbilityController),
                ..
            },
            Operation::GainLife {
                players: PlayerSet::One(AbilityController),
                amount: Constant(gain),
            },
        ) if (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(gain) => {
            let (AbilityAst::SpellEffects(spell), _, _) =
                spell_program::group_loss_and_gain(first, *gain)?
            else {
                return None;
            };
            (spell.effects, "life.source_entry_group_loss")
        }
        (
            Operation::GainLife {
                players: PlayerSet::One(AbilityController),
                amount: Constant(gain),
            },
            Operation::Draw { .. },
        ) if (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(gain) => (
            vec![
                player_events::fixed_effect(first, EffectRecipient::AbilityController)?,
                player_events::fixed_effect(second, EffectRecipient::AbilityController)?,
            ],
            "life.gain_controller_then_draw",
        ),
        _ => return None,
    };
    Some((
        crate::compiler_triggers::source_zone_change_effects_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            effects,
        ),
        "trigger.source_enters",
        mechanic,
    ))
}

pub(super) fn controller_upkeep_group_loss_and_gain(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{EventSpec, Expr::Constant, Instruction::Effect, Operation, PlayerRef, PlayerSet};

    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            }
        )
    {
        return None;
    }
    let [
        Effect {
            operation:
                loss @ Operation::LoseLife {
                    players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                    ..
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Constant(gain),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(gain) {
        return None;
    }
    let (AbilityAst::SpellEffects(spell), ..) = spell_program::group_loss_and_gain(loss, *gain)?
    else {
        return None;
    };
    Some((
        crate::ability_spec::trigger_ast(
            crate::ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            ),
            spell.effects,
        ),
        "trigger.controller_upkeep_group_loss",
        "life.controller_upkeep_group_loss",
    ))
}

pub(super) fn source_entry_drain(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (predicate, amount) = spell_program::fixed_targeted_drain(announcement, body)?;
    Some(crate::compiler_player_life_loss::source_entry(
        predicate, amount,
    ))
}

pub(super) fn controller_draw_drain(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::Draws,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: None,
        }
    ) {
        return None;
    }
    let (predicate, amount) = spell_program::fixed_targeted_drain(announcement, body)?;
    Some(crate::compiler_player_life_loss::controller_draw(
        predicate, amount,
    ))
}

pub(super) fn cast_targeting_life(
    event: &ir::EventSpec,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventSpec, Expr, Instruction::Effect, ObjectFilter, Operation, PlayerRef, PlayerSet};
    let EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells: ObjectFilter::AllOf(filters),
    } = event
    else {
        return None;
    };
    let (
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Constant(gain),
                },
            ..
        },
        preceding,
    ) = body.instructions.split_last()?
    else {
        return None;
    };
    if *gain < 0 {
        return None;
    }
    let permanent_type = observed_pump::targeted_spell_type(filters)?;
    let effects = match preceding {
        [] => vec![EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(*gain),
            recipient: EffectRecipient::AbilityController,
        })],
        [
            Effect {
                operation:
                    loss @ Operation::LoseLife {
                        players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                        ..
                    },
                ..
            },
        ] => {
            let (AbilityAst::SpellEffects(spell), ..) =
                spell_program::group_loss_and_gain(loss, *gain)?
            else {
                return None;
            };
            spell.effects
        }
        _ => return None,
    };
    crate::compiler_triggers::repartee::trigger(
        vec![permanent_type],
        Vec::new(),
        effects,
        None,
        source
            .clause
            .is_some_and(|clause| clause.starts_with("Repartee — ")),
    )
}

pub(super) fn void_end_step_draw_and_loss(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventSpec, Expr, Instruction::Effect, Operation, PlayerRef, PlayerSet};
    if !unannounced(announcement) || !counter_observers::void_history(condition) {
        return None;
    }
    let EventSpec::Turn {
        point: ir::TurnPoint::EndStepBegins,
        players,
    } = event
    else {
        return None;
    };
    let scope = match players {
        PlayerSet::All => TriggerControllerScope::Any,
        PlayerSet::One(PlayerRef::AbilityController) => TriggerControllerScope::SourceController,
        _ => return None,
    };
    let [
        Effect {
            operation: cards, ..
        },
        Effect {
            operation:
                Operation::LoseLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Constant(loss),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if *loss <= 0 {
        return None;
    }
    let effects = vec![
        spell_program::branches::draw(spell_program::branches::draw_count(cards)?),
        EffectSpec::LoseLife {
            amount: NumberExpr::Constant(*loss),
            recipient: EffectRecipient::AbilityController,
        },
    ];
    let trigger =
        crate::ability_spec::step_trigger_spec(TriggerStep::End, scope, SourceTapCondition::Any);
    let ast = crate::ability_spec::trigger_ast(trigger, effects);
    crate::compiler_void::bind_trigger(
        ast,
        source
            .clause
            .is_some_and(|clause| clause.starts_with("Void — ")),
    )
}

pub(super) fn observed_loss(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    use ir::{
        AttackDefenders, EventSpec, Expr, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef,
        PlayerSet,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;

    let ir::Operation::LoseLife { players, amount } = operation else {
        return None;
    };
    if super::damage::source_combat_player(event)
        && let Some(effect) = combat_life_fraction(players, amount)
    {
        return Some(effect);
    }
    match (event, players, amount) {
        (
            EventSpec::Object {
                event: ObjectEvent::LeavesBattlefield,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            PlayerSet::One(PlayerRef::AbilityController),
            Expr::Constant(amount),
        ) if *amount > 0 => Some(crate::compiler_triggers::source_life::leave_loss(*amount)),
        (
            EventSpec::Attack {
                attackers: ObjectFilter::CardType(CardType::Creature),
                by: None,
                defenders:
                    AttackDefenders::PlayersAndPlaneswalkers(PlayerSet::One(
                        PlayerRef::AbilityController,
                    )),
            },
            PlayerSet::One(PlayerRef::ControllerOf(object)),
            Expr::Constant(amount),
        ) if matches!(object.as_ref(), ObjectRef::EventSubject) && *amount > 0 => {
            Some(crate::compiler_triggers::attacked_controller::attacker_loses_life(*amount))
        }
        (
            EventSpec::Damage(ir::DamageEvent {
                source_kind: ir::ObjectKind::Permanent,
                sources: ObjectFilter::SameObject(ObjectRef::Source),
                recipients: ir::DamageRecipients::Players(PlayerSet::All),
                kind: ir::DamageKind::Combat,
                grouping: ir::DamageGrouping::SourceRecipient,
                subject: ir::DamageSubject::Source,
            }),
            players,
            Expr::CountObjects(objects),
        ) if source_type == Some(PermanentType::Creature)
            && super::discard::damaged_player(players) =>
        {
            let ir::ObjectSet::Zone {
                scope:
                    ir::ZoneScope::Players {
                        players: PlayerSet::One(PlayerRef::AbilityController),
                        zone: ir::EventZone::Graveyard,
                    },
                kind: ir::ObjectKind::Card,
                filter: ObjectFilter::CardType(CardType::Creature),
            } = objects.as_ref()
            else {
                return None;
            };
            Some(
                crate::compiler_triggers::graveyard_damage::graveyard_life_loss(
                    PermanentType::Creature,
                ),
            )
        }
        _ => None,
    }
}

fn combat_life_fraction(players: &ir::PlayerSet, amount: &ir::Expr) -> Option<Lowered> {
    let ir::PlayerSet::One(ir::PlayerRef::EventSubject) = players else {
        return None;
    };
    let ir::Expr::Divide {
        numerator,
        denominator,
        rounding,
    } = amount
    else {
        return None;
    };
    if !matches!(
        numerator.as_ref(),
        ir::Expr::PlayerNumber {
            player: ir::PlayerRef::EventSubject,
            number: ir::PlayerNumber::Life
        }
    ) {
        return None;
    }
    let ir::Expr::Constant(divisor) = denominator.as_ref() else {
        return None;
    };
    let divisor = u16::try_from(*divisor).ok()?;
    let rounding = super::object_count::lower_rounding(rounding);
    vizier_content_magic::life_fraction_phrase(divisor, rounding)?;
    Some((
        crate::compiler_triggers::damage_trigger_ast(
            crate::TriggerSubject::SourceCombatDamage,
            Some(crate::TargetSpecPredicate::Player),
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DamagedPlayerLosesLifeFraction { divisor, rounding },
            },
        ),
        "trigger.source_combat_damage_player_life_fraction",
        "trigger.combat_damage_player_life_fraction",
    ))
}

pub(super) fn sacrifice_unless_discard(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        CostPart, Count, Expr, Instruction, ObjectFilter as Filter, ObjectRef, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::LosesLife,
                objects: None,
                players: One(AbilityController),
            }
        )
    {
        return None;
    }
    let [
        Instruction::RepeatableWithLimit {
            amount: Expr::EventAmount,
            body: repeated,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        payment @ ..,
        Instruction::Effect {
            operation: Operation::RepeatProcess,
            ..
        },
    ] = repeated.instructions.as_slice()
    else {
        return None;
    };
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Declined, branch) =
        super::payment::optional_payment(payment)?
    else {
        return None;
    };
    if !matches!(
        cost.parts.as_slice(),
        [CostPart::Discard {
            count: Expr::Constant(1),
            filter: Filter::Any,
            random: false,
        }]
    ) {
        return None;
    }
    let Operation::Sacrifice {
        players: One(AbilityController),
        objects,
        choose: Some(Count::AsManyAsCan(Expr::Constant(1))),
    } = single_operation(branch)?
    else {
        return None;
    };
    matches!(objects.battlefield_filter(), Some(Filter::Not(source))
        if matches!(source.as_ref(), Filter::SameObject(ObjectRef::Source)))
    .then(crate::compiler_triggers::life_loss_sacrifice_unless_discard)
}

pub(super) fn upkeep(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Condition, EventSpec, Instruction, ObjectFilter, PlayerRef, PlayerSet, TurnPoint};

    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                point: TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            }
        )
    {
        return None;
    }
    let (operation, condition) = match body.instructions.as_slice() {
        [Instruction::Effect { operation, .. }] => (operation, None),
        [
            Instruction::If {
                condition: Condition::Not(positive),
                then,
                otherwise,
            },
        ] if otherwise.instructions.is_empty()
            && matches!(
                control_count(positive),
                Some((PlayerRef::AbilityController, ObjectFilter::Subtype(_), 1))
            ) =>
        {
            let condition = conditions::lower(positive)?;
            (
                single_operation(then)?,
                Some(EffectCondition::Not(Box::new(condition))),
            )
        }
        _ => return None,
    };
    let ir::Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount: ir::Expr::Constant(amount),
    } = operation
    else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    let effect = EffectSpec::TriggerPlayerChange {
        effect: TriggerEffect::LoseLife {
            player: TriggerPlayer::AbilityController,
            amount: *amount,
        },
    };
    let effect = match condition {
        Some(condition) => EffectSpec::Conditional {
            condition,
            effect: Box::new(effect),
            otherwise: None,
        },
        None => effect,
    };
    Some((
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            effect,
        ),
        "trigger.upkeep_controller_life_loss",
        "trigger.upkeep_controller_life_loss",
    ))
}

pub(super) fn attached_loss(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};

    let ir::Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::ControllerOf(controller)),
        amount: ir::Expr::Constant(amount),
    } = operation
    else {
        return None;
    };
    if *amount <= 0 || !matches!(controller.as_ref(), ObjectRef::EventSubject) {
        return None;
    }
    let attached = |objects: &ObjectFilter| {
        matches!(objects, ObjectFilter::SameObject(ObjectRef::AttachedTo(source))
            if matches!(source.as_ref(), ObjectRef::Source))
    };
    match event {
        EventSpec::Object {
            event: ObjectEvent::BecomesTapped,
            objects,
        } if matches!(
            host?,
            aura::Host::Land | aura::Host::ControlledLand | aura::Host::ControlledBasicLand
        ) && attached(objects) =>
        {
            Some(crate::compiler_triggers::attached_tap_life_loss::trigger(
                *amount,
            ))
        }
        EventSpec::AnyOf(events) if host?.creature() => {
            let ([
                EventSpec::Object {
                    event: ObjectEvent::Attacks,
                    objects: attacker,
                },
                EventSpec::Object {
                    event: ObjectEvent::Blocks,
                    objects: blocker,
                },
            ]
            | [
                EventSpec::Object {
                    event: ObjectEvent::Blocks,
                    objects: blocker,
                },
                EventSpec::Object {
                    event: ObjectEvent::Attacks,
                    objects: attacker,
                },
            ]) = events.as_slice()
            else {
                return None;
            };
            (attached(attacker) && attached(blocker))
                .then(|| crate::compiler_triggers::attached_combat_life_loss::trigger(*amount))
        }
        _ => None,
    }
}

pub(super) fn attached_combat_double_life(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{Expr, ObjectRef, PlayerRef, PlayerSet};
    if !host.is_some_and(aura::Host::creature)
        || !matches!(event,
        ir::EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ir::ObjectFilter::SameObject(ObjectRef::AttachedTo(source)),
            recipients: ir::DamageRecipients::Players(PlayerSet::All),
            kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
        }) if matches!(source.as_ref(), ObjectRef::Source))
    {
        return None;
    }
    let ir::Operation::SetLifeTotal {
        players: PlayerSet::One(PlayerRef::ControllerOf(player)),
        amount: Expr::Multiply(left, right),
    } = operation
    else {
        return None;
    };
    if !matches!(player.as_ref(), ObjectRef::EventSubject) {
        return None;
    }
    let ((Expr::Constant(2), value) | (value, Expr::Constant(2))) = (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    matches!(value, Expr::PlayerNumber {
        player: PlayerRef::ControllerOf(measured),
        number: ir::PlayerNumber::Life,
    } if matches!(measured.as_ref(), ObjectRef::EventSubject))
    .then(crate::compiler_triggers::attached_combat_life::double_life)
}

pub(super) fn damage(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{ObjectRef, PlayerRef};
    let ir::Operation::GainLife {
        players: ir::PlayerSet::One(player),
        amount: ir::Expr::EventAmount,
    } = operation
    else {
        return None;
    };
    if let ir::EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(recipient)),
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::Recipient,
        subject: ir::DamageSubject::Recipient,
    }) = event
        && super::attachment_damage::attached(recipient)
        && aura_host.is_some_and(aura::Host::creature)
        && matches!(player, PlayerRef::AbilityController)
    {
        return Some(
            crate::compiler_triggers::attached_damage_received_life::received_damage_life_gain(),
        );
    }
    let ir::EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        sources: ir::ObjectFilter::SameObject(dealer),
        recipients: ir::DamageRecipients::Any,
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::Source,
        subject: ir::DamageSubject::Source,
    }) = event
    else {
        return None;
    };
    let (subject, player, syntax, mechanic) = match dealer {
        ObjectRef::Source if source_type == Some(PermanentType::Creature) => (
            TriggerSubject::Source,
            match player {
                PlayerRef::AbilityController => TriggerPlayer::AbilityController,
                PlayerRef::ControllerOf(object)
                    if matches!(object.as_ref(), ObjectRef::EventSubject | ObjectRef::Source) =>
                {
                    TriggerPlayer::SubjectController
                }
                _ => return None,
            },
            "trigger.source_deals_damage_gain_that_much_life",
            "trigger.damage_amount_controller_life",
        ),
        ObjectRef::AttachedTo(host)
            if matches!(host.as_ref(), ObjectRef::Source)
                && aura_host.is_some_and(aura::Host::creature)
                && matches!(player, PlayerRef::AbilityController) =>
        {
            (
                TriggerSubject::AttachedObject,
                TriggerPlayer::AbilityController,
                "trigger.attached_creature_deals_damage_gain_life",
                "trigger.attached_damage_life_gain",
            )
        }
        _ => return None,
    };
    Some((
        crate::compiler_triggers::damage_trigger_ast(
            subject,
            None,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLifeEqualToCapturedDamage { player },
            },
        ),
        syntax,
        mechanic,
    ))
}

/// Observe a controller's matching permanent dying and use the source's
/// current or last-known power for a targeted life loss.
pub(super) fn source_power_on_controlled_death(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EventSpec, EventZone, Expr, ObjectFilter, ObjectRef, Operation, PlayerRef, PlayerSet,
        TargetKind,
    };
    let EventSpec::ZoneChange {
        objects: ObjectFilter::AllOf(filters),
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
    } = event
    else {
        return None;
    };
    let mut permanent_type = None;
    let mut controlled = false;
    let mut any_owner = false;
    for filter in filters {
        match filter {
            ObjectFilter::CardType(kind) if permanent_type.is_none() => {
                permanent_type = Some(super::target_move::permanent_type(kind)?);
            }
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                if !controlled =>
            {
                controlled = true;
            }
            ObjectFilter::OwnedBy(PlayerSet::All) if !any_owner => any_owner = true,
            _ => return None,
        }
    }
    if !controlled {
        return None;
    }
    let permanent_type = permanent_type?;
    let target = super::single_announced_target(announcement)?;
    if !matches!(
        (&target.kind, &target.filter, &target.players),
        (
            TargetKind::Player,
            ObjectFilter::Any,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    ) {
        return None;
    }
    let Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::Target { slot, index: 0 }),
        amount:
            Expr::ObjectProperty {
                object: ObjectRef::Source,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            },
    } = single_operation(body)?
    else {
        return None;
    };
    if slot.0 != 0 {
        return None;
    }
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            permanent_type,
        ])),
        vec![EffectSpec::LoseLife {
            amount: NumberExpr::Variable(crate::NumberVariable::Star),
            recipient: EffectRecipient::Target,
        }],
    );
    let AbilityAst::TriggeredEffects {
        trigger, targets, ..
    } = &mut ast
    else {
        return None;
    };
    trigger.from_zone = Some(crate::AbilityZone::Battlefield);
    trigger.to_zone = Some(crate::AbilityZone::Graveyard);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.subject = TriggerSubject::Any;
    *targets = vec![crate::ability_spec::one(
        crate::TargetSpecPredicate::OpponentPlayer,
    )];
    Some((
        ast,
        "trigger.controlled_permanent_death_target_life_loss_source_power",
        "trigger.controlled_permanent_death_target_life_loss_source_power",
    ))
}

#[cfg(test)]
mod upkeep_group_loss_tests {
    use crate::{AbilityAst, AbilityZone, TriggerControllerScope, TriggerStep};
    use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind};

    #[test]
    fn controller_upkeep_group_loss_roundtrips_with_one_gain_after_all_opponents() {
        const ORACLE: &str =
            "At the beginning of your upkeep, each opponent loses 1 life and you gain 1 life.";
        // The isolated clause tests the typed program independently from the
        // front face's distinct sacrifice trigger and Craft payment.
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f137",
            "name": "Generic Upkeep Drain",
            "layout": "normal",
            "type_line": "Artifact",
            "oracle_text": ORACLE,
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_json_line(&source, &rules).expect("upkeep drain");
        let [ability] = card.abilities.as_slice() else {
            panic!("expected one trigger");
        };
        assert!(matches!(
            &ability.ast,
            AbilityAst::TriggeredEffects { trigger, active_zones, targets, .. }
                if trigger.step == Some(TriggerStep::Upkeep)
                    && trigger.controller_scope == TriggerControllerScope::SourceController
                    && active_zones == &[AbilityZone::Battlefield]
                    && targets.is_empty()
        ));
        let program = &ability.program;
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::ConstInt { value: -1, .. },
                Operation::Select { .. },
                Operation::ForEach { operations, .. },
                Operation::ConstInt { value: 1, .. },
                Operation::ProposeEvent { kind: ProposalKind::LifeChange, .. },
                Operation::Return
            ] if matches!(operations.as_slice(), [
                Operation::Query { kind: QueryKind::PlayersAreOpponents, .. },
                Operation::If { .. },
            ])
        ));
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("roundtrip");
        crate::catalog_ability_shapes(&pack.catalog).expect("typed trigger");
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).expect("rules text"),
            ORACLE
        );
    }
}
