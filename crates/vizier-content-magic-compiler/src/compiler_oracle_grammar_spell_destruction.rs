//! Bind announced targets to their destruction or exile and the ordered rider.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    PermanentType, TargetSpecPredicate,
    compiler_destruction::{self, DestructionValueRider},
};

use super::super::{
    Lowered, Source, chosen_characteristics::controlled_choice, color, first_target,
    lone_target_slot, single_target, target_domain, target_move, tokens, unannounced,
};
use super::player_spells::poison_placement;
use ir::{
    Count, Expr, Instruction::Effect, ObjectFilter as Filter, ObjectRef, ObjectSet, Operation,
    PlayerRef, PlayerSet, Recipients, TargetSlot,
};

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if unannounced(announcement) {
        return choose_destruction_filter(body).or_else(|| destroyed_land_payment(body));
    }
    let target = lone_target_slot(announcement)?;
    if target.players.is_some()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let instructions = body.instructions.as_slice();
    match target.count {
        Count::Exactly(Expr::Constant(2)) => exile_pair_and_damage(&target.filter, instructions),
        Count::Exactly(Expr::Constant(1)) => {
            let [
                Effect {
                    operation:
                        Operation::Destroy {
                            objects,
                            regeneration,
                        },
                    ..
                },
                Effect {
                    operation: rider, ..
                },
            ] = instructions
            else {
                return None;
            };
            first_target(objects).then_some(())?;
            if *regeneration
                && let Some((players, amount)) = poison_placement(rider)
                && target_controller(players)
            {
                return Some(crate::compiler_player_counters::destroy_then_poison(
                    super::creature_filter(single_target(announcement)?)?,
                    amount,
                ));
            }
            if let Some((food, tokens::Recipe::Food, _)) = tokens::creation(rider, source.clause) {
                let predicate = target_move::destruction_filter(&target.filter)
                    .or_else(|| super::creature_filter(target))?;
                return Some(crate::compiler_food::destroy_then_create_food(
                    predicate,
                    *regeneration,
                    food,
                ));
            }
            if *regeneration
                && let Some((effect, tokens::Recipe::Creature, _)) =
                    tokens::creation(rider, source.clause)
                && matches!(&effect, crate::EffectSpec::CreateToken { token, .. } if token.entry_mode == crate::TokenEntryMode::Standard)
            {
                let predicate = target_move::destruction_filter(&target.filter)
                    .or_else(|| super::creature_filter(target))?;
                return Some(crate::compiler_food::destroy_then_create_creature_token(
                    predicate, effect,
                ));
            }
            if let Operation::LoseLife {
                players,
                amount: Expr::Constant(amount),
            } = rider
                && *amount > 0
                && target_controller(players)
            {
                let predicate = target_move::destruction_filter(&target.filter)
                    .or_else(|| super::creature_filter(target))?;
                return Some(compiler_destruction::destroy_then_controller_loss(
                    predicate,
                    *regeneration,
                    *amount,
                ));
            }
            (!regeneration)
                .then(|| destruction_value_rider(&target.filter, rider))
                .flatten()
        }
        _ => None,
    }
}

pub(in super::super) fn destroy_then_gain_life(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects,
                    regeneration,
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Constant(amount),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !first_target(objects) || *amount <= 0 {
        return None;
    }
    let predicate = target_move::destruction_filter(&target.filter)
        .or_else(|| super::creature_filter(target))?;
    Some(compiler_destruction::destroy_then_gain_life(
        predicate,
        *regeneration,
        *amount,
    ))
}

pub(in crate::compiler) fn destroy_then_pump_creatures(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Spell { announcement, body } = super::super::without_presentation(ability)
    else {
        return None;
    };
    let target = super::creature_filter(single_target(announcement)?)?;
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects,
                    regeneration,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(affected),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !first_target(objects)
        || !matches!(
            affected.battlefield_filter()?,
            Filter::CardType(CardType::Creature)
        )
    {
        return None;
    }
    let [
        ir::Change::Pump {
            power: Expr::Constant(power),
            toughness: Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let (crate::AbilityAst::SpellEffects(mut spec), syntax, mechanic) =
        crate::compiler_temporary_pump::object_set_spell(
            crate::MagicCharacteristicSetSelection {
                color: None,
                attacking: false,
                blocking: false,
                exclude_source: false,
                relation: crate::MagicCharacteristicSetRelation::Any,
                selector: None,
            },
            [
                crate::NumberExpr::Constant(*power),
                crate::NumberExpr::Constant(*toughness),
            ],
            None,
        )
    else {
        return None;
    };
    spec.targets.push(crate::ability_spec::one(target));
    spec.effects.insert(
        0,
        crate::EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Target,
            regeneration_allowed: *regeneration,
        },
    );
    Some((crate::AbilityAst::SpellEffects(spec), syntax, mechanic))
}

fn destroyed_land_payment(body: &ir::Program) -> Option<Lowered> {
    use ir::{CostPart, Instruction, ManaSymbol, ObjectPhase};
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects:
                        ObjectSet::Zone {
                            kind: ir::ObjectKind::Permanent,
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            filter: Filter::Subtype(land),
                        },
                    regeneration: true,
                },
            result: destroyed,
        },
        Effect {
            operation:
                Operation::AllocateObjectPayments {
                    players: PlayerSet::All,
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: Filter::CardType(CardType::Land),
                        },
                    cost,
                    controllers_only: true,
                },
            result: payments,
        },
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::Transition {
        phase: ObjectPhase::Before,
        result,
    } if result.0 == destroyed.0)
    {
        return None;
    }
    let land_type = super::super::mechanics::basic_land_label(land)
        .and_then(crate::compiler_clause_parts::basic_land_subtype)?;
    let [CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    let [ManaSymbol::Generic(payment)] = symbols.as_slice() else {
        return None;
    };
    let Operation::DealDamage {
        source: ObjectRef::Source,
        recipients: Recipients::Players(PlayerSet::One(PlayerRef::Bound(recipient))),
        amount: Expr::Multiply(damage, count),
        preventable: true,
        rider: None,
        additional,
    } = super::super::single_operation(body)?
    else {
        return None;
    };
    let (Expr::Constant(damage), Expr::CountObjects(unpaid)) = (damage.as_ref(), count.as_ref())
    else {
        return None;
    };
    if recipient.0 != binding.0
        || !additional.is_empty()
        || !matches!(unpaid.as_ref(), ObjectSet::Matching {
            objects,
            filter: Filter::ControlledBy(PlayerSet::One(PlayerRef::Bound(controller))),
        } if controller.0 == binding.0
            && matches!(objects.as_ref(), ObjectSet::Unpaid(receipt) if receipt.0 == payments.0))
    {
        return None;
    }
    let damage = u16::try_from(*damage).ok().filter(|damage| *damage > 0)?;
    if *payment == 0 {
        return None;
    }
    Some(compiler_destruction::destroy_land_payment(
        land_type, damage, *payment,
    ))
}

fn choose_destruction_filter(body: &ir::Program) -> Option<Lowered> {
    use ir::{EventZone::Battlefield, ObjectKind::Permanent, Operand::Objects, ZoneScope::Shared};
    let (
        ir::ValueKind::Filter,
        terms,
        Operation::Destroy {
            objects:
                ObjectSet::Zone {
                    scope: Shared(Battlefield),
                    kind: Permanent,
                    filter: Filter::ChosenFilter,
                },
            regeneration: true,
        },
    ) = controlled_choice(body)?
    else {
        return None;
    };
    if terms.ordered || !matches!(terms.count, ir::ChoiceCount::Exactly(Expr::Constant(1))) {
        return None;
    }
    let [
        Objects(ObjectSet::Zone {
            scope: Shared(Battlefield),
            kind: Permanent,
            filter: Filter::CardType(all),
        }),
        Objects(ObjectSet::Zone {
            scope: Shared(Battlefield),
            kind: Permanent,
            filter: Filter::AllOf(filters),
        }),
    ] = terms.options.as_slice()
    else {
        return None;
    };
    let ([Filter::CardType(restricted), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::CardType(restricted)]) = filters.as_slice()
    else {
        return None;
    };
    let all = target_move::permanent_type(all)?;
    if target_move::permanent_type(restricted)? != all {
        return None;
    }
    let Filter::Color(excluded) = excluded.as_ref() else {
        return None;
    };
    let excluded = color(excluded).filter(|color| *color != crate::ManaColor::Colorless)?;
    Some(crate::compiler_modal::destroy_all_or_without_color(
        all, excluded,
    ))
}

fn exile_pair_and_damage(filter: &Filter, instructions: &[ir::Instruction]) -> Option<Lowered> {
    let Filter::AllOf(parts) = filter else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]) = parts.as_slice()
    else {
        return None;
    };
    (matches!(excluded.as_ref(), Filter::CardType(CardType::Artifact))
        && matches!(
            instructions,
            [
                Effect {
                    operation: Operation::Move {
                        objects: ObjectSet::Targets(TargetSlot(0)),
                        destination: ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                        qualifiers,
                    },
                    ..
                },
                Effect {
                    operation: Operation::DealDamage {
                        source: ObjectRef::Source,
                        recipients: Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
                        amount: Expr::Constant(5),
                        preventable: true,
                        rider: None,
                        additional: additional_damage,
                    },
                    ..
                },
            ] if additional_damage.is_empty() && qualifiers.is_empty() && arrival.counters.is_empty() && arrival.states.is_empty()
        ))
    .then(crate::compiler_damage::exile_two_then_damage_controller)
}

fn destruction_value_rider(filter: &Filter, operation: &Operation) -> Option<Lowered> {
    let (amount, rider) = match operation {
        Operation::GainLife { players, amount } if target_controller(players) => {
            (amount, DestructionValueRider::Life)
        }
        Operation::DealDamage {
            source: ObjectRef::Source,
            recipients: Recipients::Players(players),
            amount,
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty() && target_controller(players) => {
            (amount, DestructionValueRider::Damage)
        }
        _ => return None,
    };
    let predicate = match (amount, &rider) {
        (
            Expr::ObjectProperty {
                object:
                    ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0,
                    },
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
            DestructionValueRider::Life,
        ) => match filter {
            Filter::CardType(CardType::Artifact) => {
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact])
            }
            _ => return None,
        },
        (
            Expr::ObjectProperty {
                object:
                    ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0,
                    },
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
            DestructionValueRider::Damage,
        ) if matches!(filter, Filter::Subtype(_)) => target_move::destruction_filter(filter)?,
        (Expr::AnnouncedX, DestructionValueRider::Damage) => {
            return Some(compiler_destruction::destroy_mana_value_x_then_damage(
                mana_value_x_filter(filter)?,
            ));
        }
        _ => return None,
    };
    Some(compiler_destruction::destroy_then_mana_value(
        predicate, rider,
    ))
}

fn mana_value_x_filter(filter: &Filter) -> Option<PermanentType> {
    let Filter::AllOf(parts) = filter else {
        return None;
    };
    let ([kind, property @ Filter::Property { .. }] | [property @ Filter::Property { .. }, kind]) =
        parts.as_slice()
    else {
        return None;
    };
    matches!(
        property,
        Filter::Property {
            property: ir::Property::ManaValue,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: Expr::AnnouncedX,
            },
        }
    )
    .then_some(())?;
    target_move::type_filter(kind)
}

fn target_controller(players: &PlayerSet) -> bool {
    matches!(
        players,
        PlayerSet::One(PlayerRef::ControllerOf(object)) if matches!(
            object.as_ref(), ObjectRef::Target { slot: TargetSlot(0), index: 0 }
        )
    )
}
