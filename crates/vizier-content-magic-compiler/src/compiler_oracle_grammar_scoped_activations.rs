//! Bind the scoped source zone and its own discard or exile payment.

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, AbilityZone, ActivationSpec, ActivationTiming, ActivationTracking,
    AdditionalCostExtension, AdditionalCostSpec, EffectDuration, EffectSpec, SpellCopySpec,
    TargetSpecPredicate, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerStep,
};

use super::{
    Lowered, Source, activation, counters, player_events, single_operation, tokens, unannounced,
};

pub(super) fn hand(ability: &ir::Ability, reminder: bool, source: Source<'_>) -> Option<Lowered> {
    forecast(ability, source)
        .or_else(|| lower(ability, activation::hand_source_discard, reminder, source))
}

pub(super) fn graveyard(
    ability: &ir::Ability,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    lower(
        ability,
        activation::graveyard_source_exile,
        reminder,
        source,
    )
}

fn lower(
    mut ability: &ir::Ability,
    cost: fn(&ir::Cost, &ir::ActivationLimits) -> Option<ActivationSpec>,
    mut reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    while let ir::Ability::WithPresentation {
        ability: inner,
        reminder: printed,
        ..
    } = ability
    {
        ability = inner;
        reminder |= *printed;
    }
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost: payment,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let activation = cost(payment, limits)?;
    if unannounced(announcement) {
        if let Some(lowered) = draw_then_loss(activation.clone(), body)
            .or_else(|| activation::draw_discard(activation.clone(), announcement, body))
        {
            return Some(lowered);
        }
        let operation = single_operation(body)?;
        if matches!(operation, ir::Operation::CreateTokens { .. }) {
            return tokens::activated_effect(activation, operation, reminder, source.clause);
        }
        if matches!(
            operation,
            ir::Operation::Draw { .. }
                | ir::Operation::GainLife { .. }
                | ir::Operation::Scry { .. }
        ) {
            return activation::ordinary_effect(activation, None, announcement, operation, None);
        }
        return None;
    }
    if let Some(sequence) =
        super::ordered_objects::scoped_activation(activation.clone(), announcement, body)
    {
        return Some(sequence);
    }
    let operation = single_operation(body)?;
    match operation {
        ir::Operation::CopyOnStack { .. } => copy_spell(activation, announcement, operation),
        ir::Operation::Move { .. } => {
            super::target_move::activated(activation, None, announcement, operation)
        }
        ir::Operation::PutCounters { .. } => {
            counters::scoped_target(activation, announcement, operation)
        }
        ir::Operation::CreateContinuousEffect {
            affected: ir::EffectSubjects::Objects(objects),
            ..
        } if super::first_target(objects) => {
            activation::ordinary_effect(activation, None, announcement, operation, None)
        }
        ir::Operation::DealDamage { .. } | ir::Operation::Destroy { .. } => {
            activation::ordinary_effect(activation, None, announcement, operation, None)
        }
        _ => None,
    }
}

fn forecast(mut ability: &ir::Ability, source: Source<'_>) -> Option<Lowered> {
    use ir::{ActivatedKeyword, Condition, CostPart, Count, Expr, ObjectFilter, ObjectRef};
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits:
            ir::ActivationLimits {
                once: false,
                once_each_turn: true,
                sorcery: false,
                activators: None,
                condition:
                    None
                    | Some(Condition::PlayerState {
                        player: ir::PlayerRef::AbilityController,
                        state: ir::PlayerState::InTheirUpkeep,
                    }),
                keyword: Some(ActivatedKeyword::Forecast),
                modifiers,
            },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let [
        CostPart::Mana(symbols),
        CostPart::Reveal {
            count: Count::Exactly(Expr::Constant(1)),
            filter: ObjectFilter::SameObject(ObjectRef::Source),
            random: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !modifiers.is_empty() || symbols.is_empty() {
        return None;
    }
    let mut mana = super::super::casting::parsed_mana_symbols(symbols)?;
    if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(0)]) {
        mana.symbols.clear();
    } else if symbols
        .iter()
        .any(|symbol| matches!(symbol, ir::ManaSymbol::X | ir::ManaSymbol::Generic(0)))
    {
        return None;
    }
    let mut activation = crate::ability_spec::ordinary_activation(mana, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    activation.timing = ActivationTiming::during_step(TriggerStep::Upkeep, true);
    activation.tracking = ActivationTracking::OnceEachTurn;

    let operation = single_operation(body)?;
    let (mut ast, syntax, mechanic) = match operation {
        ir::Operation::CreateTrigger { .. } => {
            forecast_damage(activation, announcement, operation)?
        }
        ir::Operation::SetTapped { .. }
        | ir::Operation::CreateContinuousEffect { .. }
        | ir::Operation::GainLife { .. }
        | ir::Operation::Draw {
            players: ir::PlayerSet::All,
            ..
        } => activation::ordinary_effect(activation, None, announcement, operation, None)?,
        _ => return None,
    };
    let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    else {
        return None;
    };
    let creature_word = source
        .clause
        .and_then(|clause| clause.split_once(": "))
        .is_some_and(|(cost, _)| cost.ends_with("Reveal this creature from your hand"));
    additional_costs.push(AdditionalCostSpec::Extension(
        AdditionalCostExtension::ForecastReveal { creature_word },
    ));
    Some((ast, syntax, mechanic))
}

fn forecast_damage(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, ObjectFilter,
        ObjectKind, ObjectRef, PlayerRef::AbilityController, PlayerSet::One, TargetSlot,
    };
    let ir::Operation::CreateTrigger {
        event,
        intervening_if: None,
        once: false,
        duration: ir::Duration::EndOfTurn,
        announcement: nested,
        body,
    } = operation
    else {
        return None;
    };
    let target = super::single_target(announcement)?;
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Damage(DamageEvent {
            source_kind: ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }),
            recipients: DamageRecipients::Any,
            kind: DamageKind::Any,
            grouping: DamageGrouping::Source,
            subject: DamageSubject::Source,
        })
    ) || !super::creature_permanent(target)
        || !unannounced(nested)
        || !matches!(
            single_operation(body)?,
            ir::Operation::GainLife {
                players: One(AbilityController),
                amount: ir::Expr::EventAmount
            }
        )
    {
        return None;
    }
    Some((
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )],
            vec![EffectSpec::DelayedTrigger {
                event: TriggerEventKind::Damage,
                effect: Box::new(EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::GainLifeEqualToCapturedDamage {
                        player: TriggerPlayer::AbilityController,
                    },
                }),
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.delayed_target_damage_life_gain",
        "trigger.delayed_target_damage_life_gain",
    ))
}

pub(super) fn controlled_copy_spell(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<()> {
    super::stack_copy::target_is_controlled(super::single_target(announcement)?, operation)?
        .then_some(())
}

pub(super) fn copy_spell(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    controlled_copy_spell(announcement, operation)?;
    Some((
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::SpellCardTypesControlledBySourceController(vec![
                    "Instant".into(),
                    "Sorcery".into(),
                ]),
            )],
            vec![EffectSpec::CopyTargetSpell(SpellCopySpec::Target {
                replacement_colors: None,
            })],
            None,
        ),
        "activated.copy_target_controlled_instant_or_sorcery",
        "copy.target_spell_with_optional_new_targets",
    ))
}

fn draw_then_loss(activation: ActivationSpec, body: &ir::Program) -> Option<Lowered> {
    Some(crate::compiler_fixed_draw_life::activated(
        activation,
        Vec::new(),
        player_events::controller_draw_and_loss(body, 0)?,
    ))
}
