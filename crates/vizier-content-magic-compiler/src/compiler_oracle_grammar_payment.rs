//! Optional resolution payments bound to their own branch and payer.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    CounterPaymentSpec, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    ResolutionPaymentCostSpec, ResolutionPaymentOutcome, ResolutionPaymentRepetition,
    ResolutionPaymentSpec, TargetSpecPredicate, TriggerControllerScope, TriggerEffect,
    TriggerPlayer, ZoneChangeReasonFilter,
    ability_spec::{activated_effects, one, spell_effects},
};

use super::{
    Lowered, activation, first_target, mechanics, single_operation, single_target,
    spell_program::bounded_count, target_domain, unannounced,
};

pub(super) fn source_cast_sacrifice(ability: &ir::Ability) -> Option<Lowered> {
    use ir::{
        ObjectFilter, ObjectRef::Source, ObjectSet, Operation, PlayerRef::AbilityController,
        PlayerSet::One,
    };
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: One(AbilityController),
                spells: ObjectFilter::SameObject(Source),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let (AbilityController, cost, ResolutionPaymentOutcome::Declined, unpaid) =
        optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::Sacrifice {
            objects,
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let Operation::Counter {
        objects: ObjectSet::One(Source),
        destination: ir::MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = single_operation(unpaid)?
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    Some(crate::compiler_triggers::source_cast_counter_unless_sacrifice(battlefield_type(objects)?))
}

pub(super) fn mandatory_upkeep(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{PlayerRef, PlayerSet};
    let ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players,
    } = event
    else {
        return None;
    };
    let ir::Operation::Sacrifice {
        players: PlayerSet::One(chooser),
        objects,
        choose: Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1))),
    } = operation
    else {
        return None;
    };
    let kind = battlefield_type(objects)?;
    match (players, chooser) {
        (PlayerSet::All, PlayerRef::EventSubject) => Some(
            crate::compiler_triggers::active_player_sacrifice_upkeep(kind),
        ),
        (PlayerSet::One(PlayerRef::AbilityController), PlayerRef::AbilityController)
            if kind == crate::PermanentType::Creature =>
        {
            Some(crate::compiler_triggers::controller_sacrifices_creature())
        }
        _ => None,
    }
}

pub(super) fn battlefield_type(objects: &ir::ObjectSet) -> Option<crate::PermanentType> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::CardType(kind),
    } = objects
    else {
        return None;
    };
    super::target_move::permanent_type(kind)
}

pub(super) fn selected_sacrifice(cost: &ir::Cost) -> Option<(u16, &ir::ObjectSet)> {
    let [
        ir::CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    Some((bounded_count(*count)?, objects))
}

pub(super) fn basic_land_sacrifice(cost: &ir::Cost) -> Option<(u16, &'static str)> {
    let (
        count,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::Subtype(kind),
        },
    ) = selected_sacrifice(cost)?
    else {
        return None;
    };
    Some((count, mechanics::basic_land_label(kind)?))
}

pub(super) fn upkeep(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ResolutionPaymentOutcome::{Declined, Paid};
    use ir::{
        Expr::Constant, ObjectRef::Source, ObjectSet, Operation, PlayerRef::AbilityController,
        PlayerSet::One,
    };
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: One(AbilityController),
            }
        )
    {
        return None;
    }
    if let Some(lowered) = required_upkeep_sacrifice(body) {
        return Some(lowered);
    }
    if let Some(lowered) = any_player_upkeep(body) {
        return Some(lowered);
    }
    let (AbilityController, cost, outcome, branch) = optional_payment(&body.instructions)? else {
        return None;
    };
    if outcome == Declined && opponent_chosen_land_after_tap(branch) {
        let cost = super::mechanics::fixed_mana(cost)?;
        return Some(crate::compiler_triggers::upkeep_pay_or_opponent_chosen_land(cost));
    }
    let mana_mechanic = "trigger.resolution_optional_mana_payment";
    let (cost, effect, syntax, mechanic) = match (outcome, single_operation(branch)?) {
        (
            Declined,
            Operation::Destroy {
                objects: ObjectSet::One(Source),
                regeneration: true,
            },
        ) => {
            let (count, subtype) = basic_land_sacrifice(cost)?;
            return Some(crate::compiler_upkeep::destroy_unless_sacrifices_lands(
                count, subtype,
            ));
        }
        (
            Declined,
            Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(Source),
                choose: None,
            },
        ) => match cost.parts.as_slice() {
            [
                ir::CostPart::Discard {
                    count: Constant(1),
                    filter: ir::ObjectFilter::Any,
                    random: false,
                },
            ] => (
                ResolutionPaymentCostSpec::DiscardCards { count: 1 },
                EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
                "trigger.upkeep_controller_discard_or_sacrifice_source",
                "trigger.resolution_discard_or_sacrifice_source",
            ),
            [ir::CostPart::Life(Constant(amount))] => (
                ResolutionPaymentCostSpec::Life {
                    amount: u16::try_from(*amount).ok().filter(|n| *n > 0)?,
                },
                EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
                "trigger.upkeep_controller_pay_life_or",
                "trigger.resolution_optional_life_payment",
            ),
            _ => (
                fixed_mana(cost)?,
                EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
                "trigger.upkeep_controller_pay_or",
                mana_mechanic,
            ),
        },
        (
            Declined,
            Operation::DealDamage {
                source: Source,
                amount: Constant(amount),
                recipients: ir::Recipients::Players(One(AbilityController)),
                preventable: true,
                rider: None,
                additional: additional_damage,
            },
        ) if additional_damage.is_empty() && *amount > 0 => (
            fixed_mana(cost)?,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: *amount,
                },
            },
            "trigger.upkeep_controller_pay_or",
            mana_mechanic,
        ),
        (
            Paid,
            Operation::GainLife {
                players: One(AbilityController),
                amount: Constant(amount),
            },
        ) if *amount > 0 => {
            if let [ir::CostPart::RemoveCounters { removals }] = cost.parts.as_slice() {
                let paid = super::counters::paid_source_counters(removals)?;
                return crate::compiler_source_counters::payment::pay_for_effect(
                    crate::TriggerStep::Upkeep,
                    TriggerControllerScope::SourceController,
                    ResolutionPaymentCostSpec::SourceCounters {
                        counter: paid.counter,
                        amount: crate::ResolutionNumberExpression::Constant(i64::from(paid.count)),
                    },
                    EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::GainLife {
                            player: TriggerPlayer::AbilityController,
                            amount: *amount,
                        },
                    },
                );
            }
            return Some(crate::compiler_triggers::upkeep_payment::upkeep_gain_life(
                super::mechanics::fixed_mana(cost)?,
                *amount,
            ));
        }
        (
            Paid,
            Operation::SetTapped {
                objects: ObjectSet::One(Source),
                tapped: false,
            },
        ) => (
            fixed_mana(cost)?,
            EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Source,
            },
            "trigger.upkeep_controller_may_pay_untap_source",
            mana_mechanic,
        ),
        _ => return None,
    };
    Some((
        crate::compiler_triggers::step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            Some(ResolutionPaymentSpec {
                cost,
                payer: TriggerPlayer::AbilityController,
                effect_on: outcome,
                repetition: ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            }),
            None,
            effect,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn source_attack(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{ObjectEvent, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            }
        )
    {
        return None;
    }
    let (PlayerRef::AbilityController, cost, ResolutionPaymentOutcome::Declined, branch) =
        optional_payment(&body.instructions)?
    else {
        return None;
    };
    let (
        ir::Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
        ir::Expr::Constant(amount),
    ) = super::damage::from_source(single_operation(branch)?)?
    else {
        return None;
    };
    (*amount > 0).then_some(())?;
    Some((
        crate::compiler_triggers::attack_pay_or_damage(
            super::mechanics::fixed_mana(cost)?,
            *amount,
        ),
        "trigger.source_attacks_pay_or_damage",
        "trigger.resolution_optional_mana_payment",
    ))
}

pub(super) fn death(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    death_payment(event, announcement, body, ZoneChangeReasonFilter::Any)
}

pub(super) fn non_sacrifice_death(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let ir::Condition::Not(cause) = condition else {
        return None;
    };
    if !matches!(cause.as_ref(), ir::Condition::EventWasSacrifice) {
        return None;
    }
    death_payment(
        event,
        announcement,
        body,
        ZoneChangeReasonFilter::NotSacrifice,
    )
}

fn death_payment(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reason: ZoneChangeReasonFilter,
) -> Option<Lowered> {
    use ir::{EventZone, ObjectFilter, PlayerRef, PlayerSet};
    if !unannounced(announcement) {
        return None;
    }
    let ir::EventSpec::ZoneChange {
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
        objects,
    } = event
    else {
        return None;
    };
    let (kind, scope) = match objects {
        ObjectFilter::CardType(kind) => (kind, TriggerControllerScope::Any),
        ObjectFilter::AllOf(filters) => {
            let mut kind = None;
            let mut controlled = false;
            let mut owned_by_any = false;
            for filter in filters {
                match filter {
                    ObjectFilter::CardType(value) if kind.is_none() => kind = Some(value),
                    ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                        if !controlled =>
                    {
                        controlled = true;
                    }
                    ObjectFilter::OwnedBy(PlayerSet::All) if !owned_by_any => owned_by_any = true,
                    _ => return None,
                }
            }
            let scope = if controlled {
                TriggerControllerScope::SourceController
            } else {
                TriggerControllerScope::Any
            };
            (kind?, scope)
        }
        _ => return None,
    };
    let (PlayerRef::AbilityController, cost, ResolutionPaymentOutcome::Paid, branch) =
        optional_payment(&body.instructions)?
    else {
        return None;
    };
    Some((
        crate::compiler_triggers::zone_change_payment::death_payment(
            super::target_move::permanent_type(kind)?,
            scope,
            reason,
            super::mechanics::fixed_mana(cost)?,
            controller_gain_or_draw(single_operation(branch)?)?,
        ),
        "trigger.permanent_zone_change_may_pay_effect",
        "trigger.resolution_optional_mana_payment",
    ))
}

fn required_upkeep_sacrifice(body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Expr::Constant, ObjectFilter, ObjectRef::Source, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, Recipients,
    };
    let (AbilityController, cost, ResolutionPaymentOutcome::Declined, branch) =
        payment_branch(&body.instructions, false)?
    else {
        return None;
    };
    let [
        ir::CostPart::Sacrifice {
            objects:
                ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter,
                },
            choose: Some(ir::Count::Exactly(Constant(count))),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|count| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count))?;
    match (filter, single_operation(branch)?) {
        (
            ObjectFilter::AllOf(filters),
            Operation::DealDamage {
                source: Source,
                recipients: Recipients::Players(One(AbilityController)),
                amount: Constant(amount),
                preventable: true,
                rider: None,
                additional: additional_damage,
            },
        ) if additional_damage.is_empty() && count == 1 && *amount > 0 => {
            let ([
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::Not(other),
            ]
            | [
                ObjectFilter::Not(other),
                ObjectFilter::CardType(CardType::Creature),
            ]) = filters.as_slice()
            else {
                return None;
            };
            matches!(other.as_ref(), ObjectFilter::SameObject(Source)).then(|| {
                crate::compiler_triggers::upkeep_sacrifice_another_creature_or_damage(*amount)
            })
        }
        (
            ObjectFilter::Subtype(subtype),
            Operation::Destroy {
                objects: ObjectSet::One(Source),
                regeneration: true,
            },
        ) => Some(
            crate::compiler_upkeep::destroy_after_unavailable_land_sacrifice(
                count,
                super::mechanics::basic_land_label(subtype)?,
            ),
        ),
        _ => None,
    }
}

fn opponent_chosen_land_after_tap(branch: &ir::Program) -> bool {
    use ir::{
        Expr::Constant, Instruction::Effect, ObjectRef::Source, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet, SelectionChooser, SelectionStep,
    };
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::One(Source),
                    tapped: true,
                },
            ..
        },
        Effect {
            operation: Operation::WithSelections { steps, action },
            ..
        },
    ] = branch.instructions.as_slice()
    else {
        return false;
    };
    let [
        SelectionStep {
            binding,
            chooser: SelectionChooser::Players(PlayerSet::OpponentsOf(AbilityController)),
            objects: ObjectSet::Matching { objects, filter },
            count: ir::Count::Exactly(Constant(1)),
            constraints,
        },
    ] = steps.as_slice()
    else {
        return false;
    };
    constraints.is_empty()
        && battlefield_type(objects.as_ref()) == Some(crate::PermanentType::Land)
        && matches!(
            filter,
            ir::ObjectFilter::ControlledBy(PlayerSet::One(AbilityController))
        )
        && matches!(
            action.as_ref(),
            Operation::Sacrifice {
                players: PlayerSet::One(AbilityController),
                objects: ObjectSet::Prepared(selected),
                choose: None,
            } if selected.0 == binding.0
        )
}

pub(super) fn controller_gain_or_draw(operation: &ir::Operation) -> Option<EffectSpec> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet::One};
    match operation {
        Operation::GainLife {
            players: One(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 => Some(EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife {
                player: TriggerPlayer::AbilityController,
                amount: *amount,
            },
        }),
        Operation::Draw {
            players: One(AbilityController),
            amount: Constant(1),
        } => Some(EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count: 1,
        }),
        _ => None,
    }
}

fn fixed_mana(cost: &ir::Cost) -> Option<ResolutionPaymentCostSpec> {
    Some(ResolutionPaymentCostSpec::Fixed(
        super::mechanics::fixed_mana(cost)?,
    ))
}

fn any_player_upkeep(body: &ir::Program) -> Option<Lowered> {
    let ir::Operation::AnyPlayerMayPay {
        players: ir::PlayerSet::All,
        mana,
        unpaid,
        paid,
    } = single_operation(body)?
    else {
        return None;
    };
    let ([ir::Operand::Program(unpaid)], [ir::Operand::Program(paid)]) =
        (unpaid.as_slice(), paid.as_slice())
    else {
        return None;
    };
    if !paid.instructions.is_empty()
        || !matches!(
            single_operation(unpaid)?,
            ir::Operation::Sacrifice {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            }
        )
        || mana.is_empty()
    {
        return None;
    }
    let symbols = mana
        .iter()
        .map(|symbol| match symbol {
            ir::Operand::Term {
                family,
                form,
                operands,
            } if family == "ManaSymbol" && form == "ManaCostGeneric" => {
                let [ir::Operand::Integer(amount)] = operands.as_slice() else {
                    return None;
                };
                Some(crate::ManaSymbol::Generic(u32::try_from(*amount).ok()?))
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((
        crate::compiler_triggers::step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr { symbols }),
                payer: TriggerPlayer::AnyPlayer,
                effect_on: ResolutionPaymentOutcome::Declined,
                repetition: ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            }),
            None,
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
        "trigger.upkeep_any_player_pay_or_sacrifice_source",
        "trigger.resolution_any_player_payment",
    ))
}

pub(super) fn optional_payment(
    instructions: &[ir::Instruction],
) -> Option<(
    &ir::PlayerRef,
    &ir::Cost,
    ResolutionPaymentOutcome,
    &ir::Program,
)> {
    payment_branch(instructions, true)
}

pub(super) fn payment_branch(
    instructions: &[ir::Instruction],
    optional: bool,
) -> Option<(
    &ir::PlayerRef,
    &ir::Cost,
    ResolutionPaymentOutcome,
    &ir::Program,
)> {
    let (player, cost, outcome, then, otherwise) = payment_parts(instructions, optional)?;
    otherwise
        .instructions
        .is_empty()
        .then_some((player, cost, outcome, then))
}

pub(super) fn optional_payment_branches(
    instructions: &[ir::Instruction],
) -> Option<(&ir::PlayerRef, &ir::Cost, &ir::Program, &ir::Program)> {
    let (player, cost, outcome, then, otherwise) = payment_parts(instructions, true)?;
    if then.instructions.is_empty() || otherwise.instructions.is_empty() {
        return None;
    }
    let (paid, declined) = match outcome {
        ResolutionPaymentOutcome::Paid => (then, otherwise),
        ResolutionPaymentOutcome::Declined => (otherwise, then),
    };
    Some((player, cost, paid, declined))
}

type PaymentParts<'a> = (
    &'a ir::PlayerRef,
    &'a ir::Cost,
    ResolutionPaymentOutcome,
    &'a ir::Program,
    &'a ir::Program,
);

fn payment_parts(instructions: &[ir::Instruction], optional: bool) -> Option<PaymentParts<'_>> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player,
                    cost,
                    optional: parsed_optional,
                },
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    if *parsed_optional != optional {
        return None;
    }
    let outcome = match condition {
        ir::Condition::PaymentChosen(paid) if paid.0 == result.0 => ResolutionPaymentOutcome::Paid,
        ir::Condition::Not(condition) if matches!(condition.as_ref(), ir::Condition::PaymentChosen(paid) if paid.0 == result.0) => {
            ResolutionPaymentOutcome::Declined
        }
        _ => return None,
    };
    Some((player, cost, outcome, then, otherwise))
}

pub(super) fn spell(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    if let Some(lowered) = tap_target_for_mana_value(announcement, instructions)
        .or_else(|| destroy_unless_life_toughness(announcement, instructions))
    {
        return Some(lowered);
    }
    let target = single_target(announcement)?;
    if let Some((predicate, payment)) = counter_payment_alternatives(target, instructions) {
        return Some((
            spell_effects(vec![one(predicate)], vec![payment], None),
            "spell.counter_unless_target_controller_pays_alternatives",
            "stack.counter_unless_payment_alternatives",
        ));
    }
    counter_spell(target, instructions)
}

pub(super) fn counter_spell(
    target: &ir::TargetSpec,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    let (payment, unpaid_mana) = counter_payment_target(target, instructions, true)?;
    Some((
        spell_effects(vec![one(TargetSpecPredicate::Spell)], vec![payment], None),
        if unpaid_mana {
            "spell.counter_unless_target_controller_pays_chosen_x"
        } else {
            "spell.counter_unless_target_controller_pays"
        },
        if unpaid_mana {
            "stack.counter_unless_payment_and_mana.empty"
        } else {
            "stack.counter_unless_payment"
        },
    ))
}

fn tap_target_for_mana_value(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Expr, Information, ManaChoiceTiming, ManaProduction, ObjectFilter as Filter, ObjectRef,
        ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One, Property, TargetSlot,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;

    let target = super::single_target(announcement)?;
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !super::target_domain(target, &ir::ObjectKind::Permanent, ir::EventZone::Battlefield)
        || filters.len() != 3
        || !filters.iter().any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters.iter().any(|filter| matches!(filter, Filter::ControlledBy(One(AbilityController))))
        || !filters.iter().any(|filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Tapped)))
    {
        return None;
    }
    let (AbilityController, cost, ResolutionPaymentOutcome::Paid, paid) =
        payment_branch(instructions, false)?
    else {
        return None;
    };
    let [
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            tapped: true,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !matches!(
        selections.as_slice(),
        [ir::CostObjectSelection {
            choose: None,
            objects: ObjectSet::One(ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }),
        }]
    ) {
        return None;
    }
    let Operation::AddMana {
        players: One(AbilityController),
        mana:
            ManaProduction::Repeat {
                amount:
                    Expr::ObjectProperty {
                        information: Information::CurrentOrLastKnown,
                        object:
                            ObjectRef::Target {
                                slot: TargetSlot(0),
                                index: 0,
                            },
                        property: Property::ManaValue,
                    },
                choice: ManaChoiceTiming::Once,
                production,
            },
        restriction: None,
    } = super::single_operation(paid)?
    else {
        return None;
    };
    Some(crate::compiler_tap::tap_target_for_mana_value(
        super::mana::fixed_mana_unit(production)?,
    ))
}

fn destroy_unless_life_toughness(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Expr, Information, ObjectFilter, ObjectRef, Operation, PlayerRef, Property, TargetSlot,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;

    let target = super::single_target(announcement)?;
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(target.filter, ObjectFilter::CardType(CardType::Creature))
    {
        return None;
    }
    let (PlayerRef::ControllerOf(payer), cost, ResolutionPaymentOutcome::Declined, declined) =
        optional_payment(instructions)?
    else {
        return None;
    };
    let first = |object: &ObjectRef| {
        matches!(
            object,
            ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }
        )
    };
    if !first(payer)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Life(Expr::ObjectProperty {
            information: Information::CurrentOrLastKnown, object, property: Property::Toughness,
        })] if first(object))
        || !matches!(super::single_operation(declined)?, Operation::Destroy {
            objects, regeneration: false,
        } if super::first_target(objects))
    {
        return None;
    }
    Some(crate::compiler_destruction::destroy_unless_controller_pays_toughness())
}

pub(super) fn group_resource_or_lose_life(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Expr::Constant, Instruction, ObjectFilter, ObjectSet, Operation, PlayerRef, PlayerSet,
    };
    if !unannounced(announcement) {
        return None;
    }
    let (
        Instruction::ForEachPlayer {
            players,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
        remaining,
    ) = instructions.split_first()?
    else {
        return None;
    };
    let recipient = match players {
        PlayerSet::OpponentsOf(PlayerRef::AbilityController) => {
            EffectRecipient::OpponentsOfAbilityController
        }
        PlayerSet::All => EffectRecipient::AllPlayers,
        _ => return None,
    };
    let (PlayerRef::Bound(payer), cost, ResolutionPaymentOutcome::Declined, unpaid) =
        optional_payment(&body.instructions)?
    else {
        return None;
    };
    let resource = match cost.parts.as_slice() {
        [
            ir::CostPart::Discard {
                count: Constant(1),
                filter: ObjectFilter::Any,
                random: false,
            },
        ] => vizier_rules::ResourcePaymentKind::DiscardCard,
        [
            ir::CostPart::Sacrifice {
                objects:
                    ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        filter: ObjectFilter::AnyOf(filters),
                    },
                choose: Some(ir::Count::Exactly(Constant(1))),
            },
        ] if artifact_creature_land(filters) => {
            vizier_rules::ResourcePaymentKind::SacrificeArtifactCreatureOrLand
        }
        _ => return None,
    };
    let Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::Bound(life_loser)),
        amount: Constant(loss),
    } = single_operation(unpaid)?
    else {
        return None;
    };
    if payer.0 != binding.0 || life_loser.0 != binding.0 || *loss < 0 {
        return None;
    }
    let mut effects = vec![EffectSpec::Primitive(
        crate::EffectPrimitive::ResourcePayment {
            resource,
            life_loss: *loss,
            optional: true,
            recipient,
        },
    )];
    match remaining {
        [] => {}
        [rider] => effects.push(controlled_subtype_life_gain(rider)?),
        _ => return None,
    }
    Some(crate::compiler_resource_payment::payment_spell(effects))
}

pub(super) fn artifact_creature_land(filters: &[ir::ObjectFilter]) -> bool {
    use crate::PermanentType::{Artifact, Creature, Land};
    use ir::ObjectFilter::CardType as Type;

    filters.len() == 3
        && [Artifact, Creature, Land].into_iter().all(|kind| {
            filters
                .iter()
                .any(|filter| matches!(filter, Type(found) if super::target_move::permanent_type(found) == Some(kind)))
        })
}

fn controlled_subtype_life_gain(instruction: &ir::Instruction) -> Option<EffectSpec> {
    use ir::{
        Expr::Constant, ObjectFilter, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    let Some((AbilityController, filter, 1)) = control_count(condition) else {
        return None;
    };
    let Operation::GainLife {
        players: One(AbilityController),
        amount: Constant(amount),
    } = single_operation(then)?
    else {
        return None;
    };
    if *amount < 0 || !otherwise.instructions.is_empty() {
        return None;
    }
    let filters = match filter {
        ObjectFilter::AnyOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let subtypes = filters
        .iter()
        .map(|filter| match filter {
            ObjectFilter::Subtype(subtype) => {
                super::tokens::creature_subtype(subtype).map(str::to_owned)
            }
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    crate::compiler_resource_payment::controlled_subtype_gain(
        subtypes,
        &NumberExpr::Constant(*amount),
    )
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if let Some((predicate, payment)) = counter_payment_alternatives(target, &body.instructions) {
        return Some((
            activated_effects(
                activation::fixed_activation(cost, limits)?,
                vec![one(predicate)],
                vec![payment],
                None,
            ),
            "activated.counter_unless_target_controller_pays_alternatives",
            "stack.counter_unless_payment_alternatives",
        ));
    }
    let (payment, _) = counter_payment_target(target, &body.instructions, false)?;
    Some((
        activated_effects(
            activation::fixed_activation(cost, limits)?,
            vec![one(TargetSpecPredicate::Spell)],
            vec![payment],
            None,
        ),
        "activated.counter_unless_target_controller_pays",
        "activated.counter_unless_target_controller_pays",
    ))
}

fn counter_payment_alternatives(
    target: &ir::TargetSpec,
    instructions: &[ir::Instruction],
) -> Option<(TargetSpecPredicate, EffectSpec)> {
    let ir::ObjectFilter::Color(target_color) = &target.filter else {
        return None;
    };
    if !target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack) {
        return None;
    }
    let (player, payment, ResolutionPaymentOutcome::Declined, then) =
        optional_payment(instructions)?
    else {
        return None;
    };
    let ir::Operation::Counter {
        objects,
        destination: ir::MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = single_operation(then)?
    else {
        return None;
    };
    if !target_spell_controller(player)
        || !first_target(objects)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let [ir::CostPart::Choice(choices)] = payment.parts.as_slice() else {
        return None;
    };
    let [colored, fixed] = choices.as_slice() else {
        return None;
    };
    let ([ir::CostPart::Mana(colored)], [ir::CostPart::Mana(fixed)]) =
        (colored.parts.as_slice(), fixed.parts.as_slice())
    else {
        return None;
    };
    let ([ir::ManaSymbol::Color(pay_color)], [ir::ManaSymbol::Generic(amount)]) =
        (colored.as_slice(), fixed.as_slice())
    else {
        return None;
    };
    let color = super::color(target_color)?;
    if color != super::color(pay_color)? || *amount == 0 {
        return None;
    }
    Some((
        TargetSpecPredicate::SpellColor(color),
        EffectSpec::CounterTargetUnlessControllerPays(CounterPaymentSpec::mana_alternatives(
            color,
            i64::from(*amount),
        )),
    ))
}

fn counter_payment_target(
    target: &ir::TargetSpec,
    instructions: &[ir::Instruction],
    can_use_cast_x: bool,
) -> Option<(EffectSpec, bool)> {
    if !target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || target.slot.0 != 0
        || target.chooser.is_some()
        || target.players.is_some()
        || target.distribute.is_some()
        || !target.constraints.is_empty()
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
    {
        return None;
    }
    let (player, cost, ResolutionPaymentOutcome::Declined, then) = optional_payment(instructions)?
    else {
        return None;
    };
    if !target_spell_controller(player) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Counter {
                    objects,
                    destination: ir::MovementDestination::OwnersGraveyard(arrival),
                    destination_when: None,
                },
            ..
        },
        consequences @ ..,
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !first_target(objects) || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [ir::CostPart::Mana(mana)] = cost.parts.as_slice() else {
        return None;
    };
    let amount = match mana.as_slice() {
        [ir::ManaSymbol::Generic(amount)] => NumberExpr::Constant(i64::from(*amount)),
        [ir::ManaSymbol::X] if can_use_cast_x => NumberExpr::Variable(NumberVariable::ChosenX),
        _ => return None,
    };
    let unpaid_mana = !consequences.is_empty();
    if unpaid_mana
        && (!matches!(amount, NumberExpr::Variable(NumberVariable::ChosenX))
            || !unpaid_mana_consequences(consequences))
    {
        return None;
    }
    Some((
        EffectSpec::CounterTargetUnlessControllerPays(CounterPaymentSpec::mana(
            amount,
            unpaid_mana,
            unpaid_mana,
        )),
        unpaid_mana,
    ))
}

fn target_spell_controller(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::ControllerOf(object)
        if matches!(object.as_ref(), ir::ObjectRef::Target { slot: ir::TargetSlot(0), index: 0 }))
}

fn unpaid_mana_consequences(consequences: &[ir::Instruction]) -> bool {
    use ir::{Instruction::Effect, ObjectFilter as Filter, Operation};
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects:
                        ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ir::ObjectKind::Permanent,
                            filter: Filter::AllOf(filters),
                        },
                    tapped: true,
                },
            ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor: ir::PlayerSet::One(affected),
                    action: ir::KeywordAction::LoseUnspentMana,
                },
            ..
        },
    ] = consequences
    else {
        return false;
    };
    target_spell_controller(affected)
        && matches!(filters.as_slice(),
        [Filter::CardType(CardType::Land), Filter::HasActivatedAbility(ir::ActivationFilter::Mana),
         Filter::ControlledBy(ir::PlayerSet::One(controller))]
        if target_spell_controller(controller))
}
