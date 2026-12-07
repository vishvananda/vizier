//! Ordinary fixed-cost activations used by the Oracle Grammar frontend.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{activated_effects, one};
use crate::compiler_activated::object_set_pump::object_set_pump;
use crate::{
    AbilityAst, ActivationCondition, ActivationConditionValue, ActivationSourceDisposition,
    ActivationSpec, ActivationTracking, AdditionalCostSpec, EffectDuration, EffectPrimitive,
    EffectRecipient, EffectSpec, GrantedKeyword, NumberExpr, PermanentType, TargetSpecPredicate,
};

use super::{
    Lowered, Source, activated_keywords, aura, creature_permanent, damage, first_target,
    lone_target_slot, single_operation, single_target, spell_program, target_domain, target_move,
    unannounced, unrestricted_activation,
};

#[path = "compiler_oracle_grammar_activation_branches.rs"]
pub(super) mod branches;
#[path = "compiler_oracle_grammar_card_sequence_activations.rs"]
mod ordered_sequences;
pub(super) use ordered_sequences::{draw_discard, draw_discard_counts, lower as ordered_card_flow};

#[path = "compiler_oracle_grammar_coordinated_selection.rs"]
mod coordinated_selection;
pub(super) use coordinated_selection::activated as coordinated_land_selection;

use super::activation_costs::mana_and_tap;
pub(super) use super::activation_costs::{
    creature_power_condition, creature_power_floor, fixed_activation, fixed_activation_parts,
    fixed_additional_cost, fixed_cost, graveyard_source_exile, hand_source_discard,
};
pub(super) use super::activation_targets::controlled_creatures;
use super::activation_targets::{attached_is_selected, source_is_selected, typed_target};
pub(super) use super::activation_variable::chosen_x_activation;
use super::activation_variable::{
    battlefield_target_slot, chosen_x_tap_state, chosen_x_unblockable,
};

pub(super) fn crew(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{CostPart, ObjectFilter, ObjectRef, ObjectSet};

    if !unrestricted_activation(limits) || !unannounced(announcement) {
        return None;
    }
    let [CostPart::Constrained { constraints, part }] = cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::SelectionConstraint::TotalProperty {
            property: ir::Property::Power,
            comparison: ir::Comparison::GreaterOrEqual,
            amount: ir::Expr::Constant(power),
        },
    ] = constraints.as_slice()
    else {
        return None;
    };
    let CostPart::ChangeTapState {
        selections,
        symbol: false,
        tapped: true,
    } = part.as_ref()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::AnyNumber),
            objects:
                ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ObjectFilter::AllOf(filters),
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    let [
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ObjectFilter::Not(other),
        ObjectFilter::Not(untapped),
    ] = filters.as_slice()
    else {
        return None;
    };
    if !matches!(other.as_ref(), ObjectFilter::SameObject(ObjectRef::Source))
        || !matches!(untapped.as_ref(), ObjectFilter::Tapped)
    {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(body)?
    else {
        return None;
    };
    if !matches!(
        changes.as_slice(),
        [
            ir::Change::AddCardType(CardType::Artifact),
            ir::Change::AddCardType(CardType::Creature)
        ]
    ) {
        return None;
    }
    let power = u16::try_from(*power).ok().filter(|power| *power > 0)?;
    Some(crate::compiler_crew::crew(power))
}

pub(super) fn cycling(ability: &ir::Ability) -> Option<Lowered> {
    use crate::compiler_activated::cycling::{cycling, hand_discard};

    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Cycling { search },
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let [
        mana @ ir::CostPart::Mana(_),
        ir::CostPart::Discard {
            count: ir::Expr::Constant(1),
            filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            random: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !unrestricted_activation(limits) || !unannounced(announcement) {
        return None;
    }
    let activation = hand_discard(mana_and_tap(std::slice::from_ref(mana))?);
    if let Some(filter) = search {
        return super::search::typecycling(filter, body, activation);
    }
    matches!(
        single_operation(body)?,
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(1),
        }
    )
    .then(|| cycling(activation))
}

pub(super) fn graveyard_return(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let ir::Operation::Move {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        destination,
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    let return_to_hand = matches!(destination, ir::MovementDestination::OwnersHand(arrival)
        if arrival.counters.is_empty() && arrival.states.is_empty());
    if !return_to_hand && !returned_to_battlefield(destination) {
        return None;
    }
    if !matches!(limits, ir::ActivationLimits {
        once: false,
        once_each_turn: false,
        activators: None,
        keyword: None,
        modifiers,
        ..
    } if modifiers.is_empty())
    {
        return None;
    }
    let mut limits = limits.clone();
    let mut ordered_condition = None;
    if let Some(ir::Condition::AllOf(conditions)) = limits.condition.as_ref() {
        let [first, second] = conditions.as_slice() else {
            return None;
        };
        let (upkeep, ordered) = if own_upkeep(first) {
            (first, second)
        } else {
            (second, first)
        };
        if !own_upkeep(upkeep) || return_to_hand {
            return None;
        }
        ordered_condition = Some(ActivationCondition {
            value: ActivationConditionValue::CreatureCardsAboveSource,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: creatures_above_source(ordered)?,
        });
        limits.condition = Some(upkeep.clone());
    }
    let (mut activation, additional) = fixed_cost(cost, &limits)?;
    if activation.taps_source
        || activation.source_counter_cost.is_some()
        || activation.source_disposition != ActivationSourceDisposition::None
        || activation.loyalty_cost.is_some()
    {
        return None;
    }
    activation.conditions.extend(ordered_condition);
    let additional = additional.into_iter().collect();
    Some(if return_to_hand {
        crate::compiler_zone_move::graveyard_source_return(activation, additional)
    } else {
        crate::compiler_ordered_zones::activated_graveyard_return(activation, additional)
    })
}

fn own_upkeep(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::PlayerState {
            player: ir::PlayerRef::AbilityController,
            state: ir::PlayerState::InTheirUpkeep,
        }
    )
}

fn creatures_above_source(condition: &ir::Condition) -> Option<i64> {
    let ir::Condition::GraveyardPosition {
        player: ir::PlayerRef::AbilityController,
        card: ir::ObjectRef::Source,
        above: ir::ObjectFilter::CardType(CardType::Creature),
        comparison: ir::Comparison::GreaterOrEqual,
        amount: ir::Expr::Constant(amount),
    } = condition
    else {
        return None;
    };
    (*amount > 0).then_some(*amount)
}

pub(super) fn returned_to_battlefield(destination: &ir::MovementDestination) -> bool {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return false;
    };
    matches!(
        controller,
        ir::EntryController::Player(ir::PlayerRef::AbilityController)
    ) && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
}

pub(super) fn ordered_graveyard_upkeep(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point: ir::TurnPoint::UpkeepBegins,
            },
        intervening_if: Some(condition),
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
    if !unannounced(announcement) || creatures_above_source(condition)? != 3 {
        return None;
    }
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::Operation::Move {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        destination,
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    (qualifiers.is_empty() && returned_to_battlefield(destination)).then(|| {
        (
            crate::compiler_ordered_zones::ordered_graveyard_return_ast(),
            "trigger.upkeep_graveyard_three_creatures_above_may_return",
            "zone.ordered_graveyard_optional_return",
        )
    })
}

pub(super) fn loyalty(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let activation = fixed_activation(cost, limits)?;
    if activation.loyalty_cost.is_none() || activation.tracking != ActivationTracking::OnceEachTurn
    {
        return None;
    }
    if unannounced(announcement)
        && let Some(lowered) =
            super::attached_grants::lifecycle_tokens(activation.clone(), body, source.clause)
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(offset) =
            super::hand_shuffle_receipt::controller_discard_hand_then_draw_offset(body)
    {
        let bonus_draws = u16::try_from(offset).ok()?;
        return Some((
            crate::ability_spec::activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::ResetHands {
                    players: crate::HandShufflePlayers::AbilityController,
                    movement: crate::HandResetMovement::Discard,
                    draw: crate::HandResetDraw::MovedFromHandPlus(bonus_draws),
                }],
                None,
            ),
            "hand.controller_discard_then_draw_receipt",
            "hand.reset",
        ));
    }
    if let Some(lowered) = super::emblem::activated(&activation, announcement, body) {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = single_operation(body).and_then(|operation| {
            super::tokens::activated_effect(activation.clone(), operation, false, source.clause)
                .or_else(|| counted_draw(operation, activation.clone()))
                .or_else(|| super::mass_damage::activated(activation.clone(), None, operation))
        })
    {
        return Some(lowered);
    }
    let (ast, syntax, mechanic) = spell_program::lower(announcement, body, false, source)?;
    let AbilityAst::SpellEffects(spell) = &ast else {
        return None;
    };
    if !matches!(
        spell.effects.as_slice(),
        [EffectSpec::Primitive(
            EffectPrimitive::ModifyCharacteristicsOfSet { .. }
                | EffectPrimitive::ProduceResources { .. }
        ) | EffectSpec::CreateToken { .. }]
            | [
                EffectSpec::Pump { .. },
                EffectSpec::GrantKeyword { .. },
                EffectSpec::ReorderRegionTop { .. }
            ]
            | [
                EffectSpec::SetController { .. },
                EffectSpec::SetTapped { .. },
                EffectSpec::GrantKeyword { .. }
            ]
    ) && !matches!(
        syntax,
        "spell.resource_payment"
            | "spell.target_draw_then_lose_life"
            | "spell.each_player_draw"
            | "spell.targeted_draw"
            | "spell.target_player_mill"
    ) {
        return None;
    }
    Some((
        crate::compiler_activated::loyalty::activate_spell(activation, ast)?,
        syntax,
        mechanic,
    ))
}

fn counted_draw(operation: &ir::Operation, activation: ActivationSpec) -> Option<Lowered> {
    let effect = super::object_count::draw(operation)?;
    Some((
        crate::ability_spec::activated_effects(activation, Vec::new(), vec![effect], None),
        "activated.draw_counted_objects",
        "draw.controller_numeric",
    ))
}

pub(super) fn ordinary(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    if let Some(lowered) = chosen_x_tap_state(cost, limits, announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = chosen_x_unblockable(cost, limits, announcement, operation) {
        return Some(lowered);
    }
    if unannounced(announcement)
        && matches!(
            super::damage::from_source(operation),
            Some((_, ir::Expr::AnnouncedX))
        )
        && let Some(activation) = chosen_x_activation(cost, limits)
    {
        return super::mass_damage::activated(activation, None, operation);
    }
    let (activation, additional) = fixed_cost(cost, limits).or_else(|| {
        if !matches!(operation, ir::Operation::CreateRegenerationShields { .. }) {
            return None;
        }
        let (activation, cost) = super::activation_costs::fixed_permanent_sacrifice(cost, limits)?;
        Some((activation, Some(cost)))
    })?;
    ordinary_effect(activation, additional, announcement, operation, aura_host)
}

pub(super) fn remove_counters_to_tap(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Count, Expr, ObjectFilter as Filter, ObjectRef, ObjectSet, PlayerRef, Recipients};
    let target = lone_target_slot(announcement)?;
    let Filter::CardType(kind) = &target.filter else {
        return None;
    };
    if target.players.is_some()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || !matches!(target.count, Count::Exactly(Expr::AnnouncedX))
        || !matches!(
            operation,
            ir::Operation::SetTapped {
                objects: ObjectSet::Targets(ir::TargetSlot(0)),
                tapped: true
            }
        )
    {
        return None;
    }
    let [prior @ .., ir::CostPart::RemoveCounters { removals }] = cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: PlayerRef::AbilityController,
            recipients: Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
            kind: Some(counter),
            amount: ir::CounterAmount::Count(Count::Exactly(Expr::AnnouncedX)),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let activation = if prior.is_empty() {
        fixed_activation_parts(
            &[ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(0)])],
            limits,
        )?
    } else {
        fixed_activation_parts(prior, limits)?
    };
    Some(
        crate::compiler_activated::counter_targets::tap_with_removed_counters(
            activation,
            AdditionalCostSpec::RemoveSourceCounters {
                counter: super::permanents::counter(counter)?,
                count: NumberExpr::Variable(crate::NumberVariable::ChosenX),
            },
            target_move::permanent_type(kind)?,
        ),
    )
}

pub(super) fn ordinary_effect(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    if aura_host.is_some_and(aura::Host::creature)
        && unannounced(announcement)
        && let Some(lowered) =
            super::attached_activations::lower(&activation, additional.as_ref(), operation)
    {
        return Some(lowered);
    }
    if matches!(operation, ir::Operation::CreateContinuousEffect { .. })
        && let Some(lowered) = super::land_types::activated(
            activation.clone(),
            additional.clone(),
            announcement,
            operation,
        )
    {
        return Some(lowered);
    }
    if matches!(operation, ir::Operation::CreateContinuousEffect { .. })
        && let Some(lowered) = super::animations::lower(
            activation.clone(),
            additional.clone(),
            announcement,
            operation,
            aura_host,
        )
    {
        return Some(lowered);
    }
    if matches!(operation, ir::Operation::CreateContinuousEffect { .. })
        && additional.is_none()
        && let Some(lowered) =
            super::activation_pump::creature_count_pump(activation.clone(), announcement, operation)
                .or_else(|| super::control::activated(activation.clone(), announcement, operation))
    {
        return Some(lowered);
    }
    match operation {
        ir::Operation::KeywordEach {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            action: ir::ObjectKeywordAction::Suspect,
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        } if unannounced(announcement) => Some(crate::compiler_suspect::source_activation(
            activation, additional,
        )),
        ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            action:
                ir::KeywordAction::Explore {
                    object:
                        ir::ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    times: None,
                },
        } => {
            let target = single_target(announcement)?;
            if !target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            ) || !controlled_creatures(&target.filter)
            {
                return None;
            }
            Some(crate::compiler_explore_target::targeted(
                activation,
                additional.into_iter().collect(),
            ))
        }
        ir::Operation::Attach {
            attachments: ir::ObjectSet::One(ir::ObjectRef::Source),
            host:
                ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
        } if aura_host.is_some_and(|host| host.creature() || host.artifact())
            && additional.is_none() =>
        {
            reattach_creature(activation, single_target(announcement)?)
        }
        ir::Operation::DealDamage { .. } if unannounced(announcement) => {
            super::mass_damage::activated(activation, additional, operation)
        }
        ir::Operation::DealDamage { .. } => {
            damage::activated(activation, additional, announcement, operation)
        }
        ir::Operation::Move { .. } => {
            target_move::activated(activation, additional, announcement, operation)
        }
        ir::Operation::Scry {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } if unannounced(announcement) => Some((
            library_selection(
                activation,
                additional,
                crate::compiler_ordered_zones::scry_effect(spell_program::bounded_count(*count)?),
            ),
            "activated.scry",
            "zone.scry",
        )),
        ir::Operation::Surveil {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } if unannounced(announcement) => Some((
            library_selection(
                activation,
                additional,
                crate::compiler_ordered_zones::surveil::effect(spell_program::bounded_count(
                    *count,
                )?),
            ),
            "activated.surveil",
            "zone.surveil",
        )),
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
            duration: ir::Duration::EndOfCombat,
            evaluation: ir::EffectEvaluation::Snapshot,
        } if first_target(objects) => {
            let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
                return None;
            };
            let lowered = activated_keywords::target_grant(
                activation,
                announcement,
                super::super::keywords::granted_flag(keyword)?,
                EffectDuration::UntilEndOfCombat,
            )?;
            if let Some(cost) = additional {
                add_continuous_cost(lowered, cost)
            } else {
                Some(lowered)
            }
        }
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } => {
            if matches!(
                changes.as_slice(),
                [ir::Change::SetController(ir::PlayerRef::AbilityController)]
            ) && first_target(objects)
                && single_target(announcement).is_some_and(creature_permanent)
            {
                return Some(crate::compiler_activated_aura_control::temporary_control(
                    activation,
                    additional.into_iter().collect(),
                ));
            }
            let lowered = continuous(activation, announcement, objects, changes, aura_host)?;
            if let Some(cost) = additional {
                add_continuous_cost(lowered, cost)
            } else {
                Some(lowered)
            }
        }
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } => temporary_rule(
            activation,
            additional,
            announcement,
            objects,
            changes,
            aura_host,
        ),
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
            duration:
                ir::Duration::WhileMatches {
                    object: ir::ObjectRef::Source,
                    filter,
                },
            evaluation: ir::EffectEvaluation::Snapshot,
        } if additional.is_none()
            && activation.taps_source
            && first_target(objects)
            && matches!(filter, ir::ObjectFilter::Tapped) =>
        {
            let [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
            ] = changes.as_slice()
            else {
                return None;
            };
            let target = spell_program::creature_filter(single_target(announcement)?)?;
            Some((
                activated_effects(
                    activation,
                    vec![one(target)],
                    vec![EffectSpec::Pump {
                        power: NumberExpr::Constant(*power),
                        toughness: NumberExpr::Constant(*toughness),
                        recipient: EffectRecipient::Target,
                    }],
                    Some(EffectDuration::WhileSourceRemainsTapped),
                ),
                "activated.target_pump",
                "continuous.pump_until_end_of_turn",
            ))
        }
        ir::Operation::Draw {
            players: ir::PlayerSet::All,
            amount: ir::Expr::Constant(count),
        } if unannounced(announcement) && additional.is_none() => Some((
            activated_effects(
                activation,
                Vec::new(),
                vec![crate::compiler_draw_each_player::effect(
                    NumberExpr::Constant(i64::from(spell_program::bounded_count(*count)?)),
                )],
                None,
            ),
            "activated.each_player_draw",
            "draw.each_player_numeric",
        )),
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } if unannounced(announcement) => {
            crate::compiler_draw::activated_fixed_count(activation, additional, *count)
        }
        ir::Operation::Draw { .. } if additional.is_none() && unannounced(announcement) => {
            counted_draw(operation, activation)
        }
        ir::Operation::GainLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(amount),
        } if *amount > 0 && unannounced(announcement) => {
            let effect = EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(*amount),
                recipient: EffectRecipient::AbilityController,
            };
            let syntax = match additional {
                None | Some(AdditionalCostSpec::PayLife(_)) => "activated.controller_life_gain",
                Some(_) => "activated.additional_cost_controller_life_gain",
            };
            Some((
                AbilityAst::ActivatedEffects {
                    activation,
                    additional_costs: additional.into_iter().collect(),
                    targets: Vec::new(),
                    mode_choice: None,
                    effects: vec![EffectSpec::Primitive(effect)],
                    duration: None,
                },
                syntax,
                "life.controller_numeric",
            ))
        }
        ir::Operation::Destroy {
            objects,
            regeneration,
        } => target_move::activated_destruction(
            activation,
            additional,
            announcement,
            objects,
            *regeneration,
            aura_host,
        ),
        ir::Operation::Discard { .. } if additional.is_none() => {
            super::discard::activated(activation, announcement, operation)
        }
        ir::Operation::Mill {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } if unannounced(announcement) => Some((
            library_selection(
                activation,
                additional,
                EffectSpec::Primitive(EffectPrimitive::Mill {
                    count: NumberExpr::Constant(i64::from(spell_program::bounded_count(*count)?)),
                    recipient: EffectRecipient::AbilityController,
                }),
            ),
            "activated.controller_mill",
            "zone.mill_controller",
        )),
        ir::Operation::Counter { .. }
        | ir::Operation::Mill { .. }
        | ir::Operation::LoseLife { .. } => {
            super::activation_targets::lower(activation, additional, announcement, operation)
        }
        ir::Operation::CreateRegenerationShields { objects } => {
            regenerate(activation, additional, announcement, objects, aura_host)
        }
        ir::Operation::CopyOnStack { .. } if additional.is_none() => {
            super::scoped_activations::copy_spell(activation, announcement, operation)
        }
        ir::Operation::SetTapped { objects, tapped } => set_tapped(
            activation,
            additional,
            announcement,
            objects,
            *tapped,
            aura_host,
        ),
        _ => None,
    }
}

fn reattach_creature(activation: ActivationSpec, target: &ir::TargetSpec) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef};

    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let (target, syntax, mechanic) = match &target.filter {
        Filter::CardType(CardType::Creature) => (
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            "activated.attach_source_to_target_creature",
            "attachment.attach_source_to_target_creature",
        ),
        Filter::AllOf(filters)
            if matches!(filters.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::Not(excluded)] |
            [Filter::Not(excluded), Filter::CardType(CardType::Creature)]
            if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::AttachedTo(aura))
                if matches!(aura.as_ref(), ObjectRef::Source))) =>
        {
            (
                TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                    PermanentType::Creature,
                ]),
                "activated.attach_aura_to_other_creature",
                "attachment.attach_aura_to_other_creature",
            )
        }
        _ => return None,
    };
    Some((
        activated_effects(
            activation,
            vec![one(target)],
            vec![EffectSpec::AttachSourceToTarget { optional: false }],
            None,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn attached_phasing(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action:
            ir::KeywordAction::PhaseOut {
                object: ir::ObjectRef::AttachedToCurrentOrLastKnown(source),
            },
    } = operation
    else {
        return None;
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source)
        || !aura_host.is_some_and(aura::Host::creature)
        || !unannounced(announcement)
        || !unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(_)])
    {
        return None;
    }
    Some(crate::compiler_phasing::attached::phasing(
        fixed_activation(cost, limits)?,
    ))
}

fn library_selection(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    effect: EffectSpec,
) -> AbilityAst {
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: additional.into_iter().collect(),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}

fn temporary_rule(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{Change, ObjectAction, ObjectFilter, ObjectRef, RuleChange};

    if aura_host.is_some_and(aura::Host::creature)
        && unannounced(announcement)
        && matches!(objects, ir::ObjectSet::One(ObjectRef::AttachedToCurrentOrLastKnown(source)) if matches!(source.as_ref(), ObjectRef::Source))
        && matches!(
            changes,
            [Change::Rule(RuleChange::RequireCombat {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            })]
        )
    {
        return Some(crate::compiler_activated::attached_attack::attack_if_able(
            activation,
            additional.into_iter().collect(),
        ));
    }
    if let Some(effect) =
        super::activation_targets::source_unblockable(announcement, objects, changes)
    {
        return Some(crate::compiler_self_temporary::source_effect(
            activation,
            additional.into_iter().collect(),
            effect,
            "combat.cant_be_blocked_until_end_of_turn",
        ));
    }
    let [Change::Rule(RuleChange::Prohibit(prohibition))] = changes else {
        return None;
    };
    if !first_target(objects) {
        return None;
    }
    let target = single_target(announcement)?;
    match prohibition {
        ObjectAction::Block(filter) if creature_permanent(target) => {
            let only_source = match filter {
                ObjectFilter::Any => false,
                ObjectFilter::SameObject(ObjectRef::Source) => true,
                _ => return None,
            };
            Some(
                crate::compiler_activated::target_block_restriction::block_restriction(
                    activation,
                    additional.into_iter().collect(),
                    only_source,
                ),
            )
        }
        ObjectAction::BeBlocked(ObjectFilter::Any)
            if additional.is_none()
                && target_domain(
                    target,
                    &ir::ObjectKind::Permanent,
                    ir::EventZone::Battlefield,
                ) =>
        {
            let ObjectFilter::AllOf(filters) = &target.filter else {
                return None;
            };
            let [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::Property {
                    property: ir::Property::Power,
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::LessOrEqual,
                            value: ir::Expr::Constant(power),
                        },
                },
            ] = filters.as_slice()
            else {
                return None;
            };
            (*power >= 0)
                .then(|| crate::compiler_activated::low_power_unblockable(activation, *power))
        }
        ObjectAction::BeBlocked(ObjectFilter::Subtype(subtype))
            if additional.is_none()
                && creature_permanent(target)
                && target_move::permanent_subtype(subtype).as_deref() == Some("Wall") =>
        {
            Some((
                activated_effects(
                    activation,
                    vec![one(TargetSpecPredicate::PermanentTypes(vec![
                        PermanentType::Creature,
                    ]))],
                    vec![EffectSpec::WallEvasionUntilEndOfTurn],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "activated.target_cant_be_blocked_by_walls_eot",
                "combat.cant_be_blocked_by_walls_until_end_of_turn",
            ))
        }
        ObjectAction::Regenerate if additional.is_none() => Some((
            activated_effects(
                activation,
                vec![one(spell_program::creature_filter(target)?)],
                vec![EffectSpec::CantBeRegeneratedUntilEndOfTurn],
                Some(EffectDuration::UntilEndOfTurn),
            ),
            "activated.target_cant_be_regenerated_eot",
            "destruction.cant_be_regenerated_until_end_of_turn",
        )),
        _ => None,
    }
}

fn continuous(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let controlled_set = unannounced(announcement)
        && matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            } if controlled_creatures(filter)
        );
    match changes {
        [
            ir::Change::GrantKeyword(first),
            ir::Change::GrantKeyword(second),
        ] if controlled_set => {
            let keywords = [
                super::super::keywords::granted_flag(first)?,
                super::super::keywords::granted_flag(second)?,
            ];
            Some((
                activated_effects(
                    activation,
                    Vec::new(),
                    crate::compiler_temporary_pump::controlled_keyword_pair_effects(keywords),
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "activated.object_set_keyword_pair_eot",
                "continuous.object_set_keyword_pair_until_end_of_turn",
            ))
        }
        [ir::Change::GrantKeyword(keyword)] if controlled_set => Some(
            crate::compiler_group_keyword::grant_to_controlled_creatures(
                activation,
                super::super::keywords::granted_flag(keyword)?,
            ),
        ),
        [ir::Change::GrantKeyword(keyword)] => activated_keywords::grant(
            activation,
            announcement,
            objects,
            super::super::keywords::granted_flag(keyword)?,
            aura_host,
        ),
        [ir::Change::GrantAbility(ability)]
            if matches!(
                ability.as_ref(),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Banding,
                    cost: None,
                    amount: None,
                    filter: None,
                }
            ) =>
        {
            activated_keywords::grant(
                activation,
                announcement,
                objects,
                GrantedKeyword::Banding,
                aura_host,
            )
        }
        [ir::Change::LosesAbility(_), ..] => {
            activated_keywords::remove(activation, announcement, objects, changes)
        }
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
        ] => pump(
            activation,
            announcement,
            objects,
            [*power, *toughness],
            aura_host,
        ),
        [ir::Change::Pump { power, toughness }] => {
            let (targets, recipient) = if source_is_selected(announcement, objects) {
                (Vec::new(), EffectRecipient::Source)
            } else if first_target(objects) {
                (
                    vec![one(pump_target(single_target(announcement)?)?)],
                    EffectRecipient::Target,
                )
            } else {
                return None;
            };
            let effect = super::object_count::pump(power, toughness, recipient)?;
            Some((
                activated_effects(
                    activation,
                    targets,
                    vec![effect],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "activated.counted_pump",
                "continuous.counted_pump",
            ))
        }
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
            ir::Change::GrantKeyword(keyword),
        ] => {
            let (targets, recipient, syntax) = if source_is_selected(announcement, objects)
                && !activation.taps_source
                && activation.source_disposition == ActivationSourceDisposition::None
            {
                (
                    Vec::new(),
                    EffectRecipient::Source,
                    "activated.self_pump_and_grant_keyword_eot",
                )
            } else if first_target(objects) && activation.loyalty_cost.is_none() {
                (
                    vec![one(pump_target(single_target(announcement)?)?)],
                    EffectRecipient::Target,
                    "activated.target_pump_and_grant_keyword_eot",
                )
            } else {
                return None;
            };
            Some((
                activated_effects(
                    activation,
                    targets,
                    vec![
                        EffectSpec::Pump {
                            power: NumberExpr::Constant(*power),
                            toughness: NumberExpr::Constant(*toughness),
                            recipient,
                        },
                        EffectSpec::GrantKeyword {
                            keyword: super::super::keywords::granted_flag(keyword)?,
                            recipient,
                        },
                    ],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                syntax,
                "continuous.pump_and_grant_keyword_until_end_of_turn",
            ))
        }
        [
            ir::Change::SetBasePowerToughness {
                power: Some(ir::Expr::Constant(power)),
                toughness: Some(ir::Expr::Constant(toughness)),
            },
        ] if source_is_selected(announcement, objects) => {
            Some(crate::compiler_self_temporary::source_effect(
                activation,
                Vec::new(),
                EffectSpec::Primitive(EffectPrimitive::SetBaseCharacteristics {
                    value: crate::BasePowerToughnessValue::Fixed {
                        power: NumberExpr::Constant(*power),
                        toughness: Some(NumberExpr::Constant(*toughness)),
                    },
                    recipient: EffectRecipient::Source,
                }),
                "continuous.set_base_power_toughness_until_end_of_turn",
            ))
        }
        _ => None,
    }
}

fn add_continuous_cost(
    (mut ast, syntax, mechanic): Lowered,
    cost: AdditionalCostSpec,
) -> Option<Lowered> {
    let syntax = match (&cost, syntax) {
        (AdditionalCostSpec::PayLife(_), _)
        | (_, "activated.target_pump" | "activated.effects")
        | (
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardChosenCard),
            "activated.target_pump_and_grant_keyword_eot",
        )
        | (
            AdditionalCostSpec::Sacrifice(_)
            | AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardChosenCard),
            "activated.object_set_pump_eot",
        )
        | (
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileTopCardOfYourGraveyard,
            ),
            "activated.attached_creature_pump_until_end_of_turn",
        ) => syntax,
        (_, "activated.self_pump_eot") => "activated.additional_sacrifice_source_pump_eot",
        (_, "activated.self_grant_keyword_eot") => {
            "activated.additional_cost_self_grant_keyword_eot"
        }
        _ => return None,
    };
    let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    else {
        return None;
    };
    additional_costs.push(cost);
    Some((ast, syntax, mechanic))
}

fn pump(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    [power, toughness]: [i64; 2],
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let stats = [NumberExpr::Constant(power), NumberExpr::Constant(toughness)];
    if unannounced(announcement)
        && let ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        } = objects
    {
        let (selector, attacking, blocking) = spell_program::global_creatures(filter)?;
        return Some(object_set_pump(
            activation, stats, selector, attacking, blocking,
        ));
    }
    let (targets, recipient, syntax) = if source_is_selected(announcement, objects) {
        (
            Vec::new(),
            EffectRecipient::Source,
            "activated.self_pump_eot",
        )
    } else if attached_is_selected(announcement, objects, aura_host) {
        (
            Vec::new(),
            EffectRecipient::AttachedObject,
            "activated.attached_creature_pump_until_end_of_turn",
        )
    } else if first_target(objects) {
        (
            vec![one(pump_target(single_target(announcement)?)?)],
            EffectRecipient::Target,
            "activated.target_pump",
        )
    } else {
        return None;
    };
    let [power, toughness] = stats;
    Some((
        activated_effects(
            activation,
            targets,
            vec![EffectSpec::Pump {
                power,
                toughness,
                recipient,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        syntax,
        "continuous.pump_until_end_of_turn",
    ))
}

fn pump_target(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{AllOf, Attacking, CardType as Type, HasKeyword, Not, Property};

    if let Some(predicate) = spell_program::creature_filter(target)
        .or_else(|| super::activation_targets::temporary_creature(target))
    {
        return Some(predicate);
    }
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let AllOf(filters) = &target.filter else {
        return None;
    };
    match filters.as_slice() {
        [
            Type(CardType::Creature),
            Property {
                property: ir::Property::Power,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::Equal,
                        value: ir::Expr::Constant(power),
                    },
            },
            Property {
                property: ir::Property::Toughness,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::Equal,
                        value: ir::Expr::Constant(toughness),
                    },
            },
        ] => Some(TargetSpecPredicate::CreaturePowerToughness {
            power: *power,
            toughness: *toughness,
        }),
        [Type(CardType::Creature), Not(keyword), Attacking]
            if matches!(keyword.as_ref(), HasKeyword(ir::Keyword::Flying)) =>
        {
            target_move::destruction_filter(&target.filter)
        }
        _ => None,
    }
}

fn regenerate(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let (targets, recipient, syntax) = if source_is_selected(announcement, objects)
        && !activation.taps_source
        && activation.source_disposition == ActivationSourceDisposition::None
    {
        (
            Vec::new(),
            EffectRecipient::Source,
            if activation.source_counter_cost.is_some() {
                "activated.self_regenerate_removing_source_counter"
            } else {
                "activated.self_regenerate"
            },
        )
    } else if matches!(additional, None | Some(AdditionalCostSpec::PayLife(_)))
        && attached_is_selected(announcement, objects, aura_host)
        && !activation.taps_source
    {
        (
            Vec::new(),
            EffectRecipient::AttachedObject,
            "activated.attached_regenerate",
        )
    } else {
        (
            vec![one(typed_target(announcement, objects)?)],
            EffectRecipient::Target,
            "activated.regenerate_target",
        )
    };
    let mechanic =
        if recipient == EffectRecipient::Source && activation.source_counter_cost.is_some() {
            "replacement.regeneration_counter_cost"
        } else {
            "replacement.regeneration"
        };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![EffectSpec::Regenerate {
                recipient,
                rider: None,
            }],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

fn set_tapped(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    tapped: bool,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let ordinary_syntax = match additional {
        None | Some(AdditionalCostSpec::PayLife(_)) => "activated.set_tapped",
        Some(_) => "activated.additional_cost_set_tapped",
    };
    let (targets, recipient, syntax) = if !tapped && source_is_selected(announcement, objects) {
        (Vec::new(), EffectRecipient::Source, ordinary_syntax)
    } else if (additional.is_none() || matches!(additional, Some(AdditionalCostSpec::Exhaust(_))))
        && attached_is_selected(announcement, objects, aura_host)
    {
        (Vec::new(), EffectRecipient::AttachedObject, ordinary_syntax)
    } else if !tapped && matches!(objects, ir::ObjectSet::Targets(ir::TargetSlot(0))) {
        let target = battlefield_target_slot(announcement)?;
        let ir::Count::Exactly(ir::Expr::Constant(count)) = target.count else {
            return None;
        };
        let count = spell_program::bounded_count(count)?;
        if count < 2 || !matches!(target.filter, ir::ObjectFilter::CardType(CardType::Land)) {
            return None;
        }
        let mut target = one(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Land,
        ]));
        target.minimum = count;
        target.maximum = count;
        (
            vec![target],
            EffectRecipient::Target,
            "activated.untap_lands",
        )
    } else {
        (
            vec![one(typed_target(announcement, objects)?)],
            EffectRecipient::Target,
            ordinary_syntax,
        )
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![EffectSpec::SetTapped { recipient, tapped }],
            duration: None,
        },
        syntax,
        "permanent.set_tapped",
    ))
}

#[cfg(test)]
mod token_lifecycle_loyalty_tests {
    use super::*;

    fn lower(value: serde_json::Value) -> Option<Lowered> {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let ir::Ability::Activated {
            cost,
            limits,
            announcement,
            body,
            ..
        } = ability
        else {
            panic!("printed ability is activated");
        };
        let clause = "+1: Create two 3/1 red Elemental creature tokens with haste. Exile them at the beginning of the next end step.";
        loyalty(
            &cost,
            &limits,
            &announcement,
            &body,
            Source {
                text: clause,
                name: "Chandra, Flamecaller",
                clause: Some(clause),
                label: None,
                entry_choices: &[],
                has_unique_entry_number: false,
            },
        )
    }

    #[test]
    fn printed_flamecaller_plus_one_links_fixed_haste_tokens_to_delayed_exile() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/flamecaller-v240-face.json")).unwrap();
        assert_eq!(face["schema_version"], 240);
        let value = face["readings"][0]["card"]["abilities"][0].clone();
        let (ast, _, _) = lower(value.clone()).expect("exact printed plus one");
        let crate::AbilityAst::ActivatedEffects {
            activation,
            effects,
            targets,
            ..
        } = ast
        else {
            panic!("activated effects");
        };
        assert_eq!(
            activation.loyalty_cost,
            Some(vizier_content_magic::LoyaltyCost::Fixed(1))
        );
        assert!(targets.is_empty());
        assert!(matches!(effects.as_slice(), [
            crate::EffectSpec::CreateToken { count: crate::ResolutionNumberExpression::Constant(2), token },
            crate::EffectSpec::ScheduleEffect { effect: crate::ScheduledPayload::Resolve(delayed), .. },
        ] if token.keywords.contains(&crate::GrantedKeyword::Haste)
            && matches!(delayed.as_ref(), crate::EffectSpec::RelocateTokensCreatedBySource)));
        let mut bad = value.clone();
        bad["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"]["objects"]["args"] = 7.into();
        assert!(
            lower(bad).is_none(),
            "a different creation receipt is not linked"
        );
        let mut bad = value;
        bad["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["tokens"][0]["amount"]
            ["args"] = 0.into();
        assert!(
            lower(bad).is_none(),
            "zero does not produce a fixed positive batch"
        );
    }
}
