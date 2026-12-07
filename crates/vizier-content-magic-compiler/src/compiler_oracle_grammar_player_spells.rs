//! Spell effects and sequences with an announced player or a fixed player group.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate,
};

use super::super::{activation_targets, single_operation, unrestricted_activation};
use super::{
    Lowered, bounded_count, first_player, plain_player, single_announced_target, unannounced,
};

pub(super) fn land_mana_sequence(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    plain_player(single_announced_target(announcement)?).then_some(())?;
    tap_lands_and_empty_mana(&body.instructions)
        .or_else(|| forced_land_mana_transfer(&body.instructions))
}

fn tap_lands_and_empty_mana(instructions: &[ir::Instruction]) -> Option<Lowered> {
    use ir::{Instruction::Effect, Operation};
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: true,
                },
            ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor,
                    action: ir::KeywordAction::LoseUnspentMana,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    (target_controlled_lands(objects) && first_player(actor))
        .then(crate::compiler_target_player::tap_lands_and_empty_mana)
}

fn forced_land_mana_transfer(instructions: &[ir::Instruction]) -> Option<Lowered> {
    use ir::{
        Instruction::Effect, KeywordAction, ManaProduction, ObjectKeywordAction, Operation,
        PlayerRef, PlayerSet,
    };
    let [
        Effect {
            operation:
                Operation::KeywordEach {
                    actor: activator,
                    action: ObjectKeywordAction::ActivateManaAbility,
                    objects,
                },
            ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor: loser,
                    action: KeywordAction::LoseUnspentMana,
                },
            result: lost,
        },
        Effect {
            operation:
                Operation::AddMana {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    mana: ManaProduction::LostThisWay(receipt),
                    restriction: None,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    (first_player(activator)
        && target_controlled_lands(objects)
        && first_player(loser)
        && receipt.0 == lost.0)
        .then(crate::compiler_mana::forced_land_mana_transfer)
}

fn target_controlled_lands(objects: &ir::ObjectSet) -> bool {
    use ir::ObjectFilter as Filter;
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [Filter::CardType(CardType::Land), Filter::ControlledBy(controller)]
            | [Filter::ControlledBy(controller), Filter::CardType(CardType::Land)]
            if first_player(controller)
    )
}

pub(in crate::compiler) fn player_spell(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation};
    if matches!(target.kind, ir::TargetKind::Player)
        && matches!(target.filter, ir::ObjectFilter::Any)
        && matches!(
            target.players,
            Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
        )
        && let Operation::Discard {
            players,
            amount: Constant(count),
            random: false,
        } = operation
        && first_player(players)
    {
        return Some(chosen_discard(
            TargetSpecPredicate::OpponentPlayer,
            bounded_count(*count)?,
        ));
    }
    if !plain_player(target) {
        return None;
    }
    if let Some(effect) = super::super::object_count::target_mill(operation) {
        return Some((
            spell_effects(vec![one(TargetSpecPredicate::Player)], vec![effect], None),
            "spell.target_player_mill",
            "zone.mill_target_player",
        ));
    }
    if let Operation::GainLife { players, amount } = operation
        && let Some(effect) = super::super::object_count::life_gain(players, amount, true)
    {
        let (syntax, mechanic) = if first_player(players) {
            ("spell.targeted_life_gain", "life.targeted_numeric")
        } else {
            ("spell.controller_life_gain", "life.gain_controller")
        };
        return Some((
            spell_effects(vec![one(TargetSpecPredicate::Player)], vec![effect], None),
            syntax,
            mechanic,
        ));
    }
    if inspects_target_hand(operation) {
        return Some(crate::compiler_hand_inspection::look_at_target_hand());
    }
    if let Some((players, amount)) = poison_placement(operation)
        && first_player(players)
    {
        return Some(crate::compiler_player_counters::poison_spell(
            amount,
            crate::PlayerCounterRecipients::Target,
        ));
    }
    if let Operation::LoseLife {
        players,
        amount: Constant(amount),
    } = operation
        && first_player(players)
        && (0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount)
    {
        return Some(crate::compiler_player_life_loss::spell(
            NumberExpr::Constant(*amount),
            false,
        ));
    }
    if let Operation::Discard {
        players,
        amount,
        random,
    } = operation
        && first_player(players)
    {
        if *random {
            return Some(crate::compiler_discard::targeted_random(
                numeric_card_count(amount)?,
            ));
        }
        if let Constant(count) = amount {
            return Some(chosen_discard(
                TargetSpecPredicate::Player,
                bounded_count(*count)?,
            ));
        }
        return None;
    }
    let (effect, syntax, mechanic) = match operation {
        Operation::Draw { players, amount } if first_player(players) => (
            EffectPrimitive::Draw {
                count: numeric_card_count(amount)?,
                recipient: EffectRecipient::Target,
            },
            "spell.targeted_draw",
            "draw.targeted_numeric",
        ),
        Operation::Mill { players, amount } if first_player(players) => (
            EffectPrimitive::Mill {
                count: mill_count(amount)?,
                recipient: EffectRecipient::Target,
            },
            "spell.target_player_mill",
            "zone.mill_target_player",
        ),
        Operation::GainLife { players, amount } if first_player(players) => (
            EffectPrimitive::LifeGain {
                amount: numeric_card_count(amount)?,
                recipient: EffectRecipient::Target,
            },
            "spell.targeted_life_gain",
            "life.targeted_numeric",
        ),
        _ => return None,
    };
    Some((
        spell_effects(
            vec![one(TargetSpecPredicate::Player)],
            vec![EffectSpec::Primitive(effect)],
            None,
        ),
        syntax,
        mechanic,
    ))
}

pub(in crate::compiler::oracle_grammar::lowering) fn activated_hand_inspection(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !plain_player(single_announced_target(announcement)?)
        || !inspects_target_hand(single_operation(body)?)
        || !unrestricted_activation(limits)
    {
        return None;
    }
    let activation = super::activation::fixed_activation(cost, limits)?;
    (!activation.source_disposition.leaves_battlefield())
        .then(|| crate::compiler_hand_inspection::activated(activation))
}

fn inspects_target_hand(operation: &ir::Operation) -> bool {
    matches!(operation, ir::Operation::LookAt {
        player: ir::PlayerRef::AbilityController,
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players { zone: ir::EventZone::Hand, players },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        },
    } if first_player(players))
}

fn numeric_card_count(amount: &ir::Expr) -> Option<NumberExpr> {
    match amount {
        ir::Expr::Constant(count) if *count > 0 => Some(NumberExpr::Constant(*count)),
        ir::Expr::AnnouncedX => Some(NumberExpr::Variable(crate::NumberVariable::ChosenX)),
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar::lowering) fn group_loss_and_gain(
    operation: &ir::Operation,
    life: i64,
) -> Option<Lowered> {
    let ir::Operation::LoseLife { .. } = operation else {
        return None;
    };
    let (AbilityAst::SpellEffects(mut spell), syntax, mechanic) =
        super::unannounced_spell(operation)?
    else {
        return None;
    };
    spell
        .effects
        .push(EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(life),
            recipient: EffectRecipient::AbilityController,
        }));
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}

fn mill_count(amount: &ir::Expr) -> Option<NumberExpr> {
    use ir::Expr::{AnnouncedX, Constant, Multiply};
    Some(match amount {
        Constant(count) if *count > 0 => {
            NumberExpr::Constant(i64::from(u16::try_from(*count).ok()?))
        }
        AnnouncedX => NumberExpr::Variable(crate::NumberVariable::ChosenX),
        Multiply(left, right)
            if matches!(
                (left.as_ref(), right.as_ref()),
                (Constant(2), AnnouncedX) | (AnnouncedX, Constant(2))
            ) =>
        {
            let chosen_x = NumberExpr::Variable(crate::NumberVariable::ChosenX);
            NumberExpr::Add(Box::new(chosen_x.clone()), Box::new(chosen_x))
        }
        _ => return None,
    })
}

fn chosen_discard(target: TargetSpecPredicate, count: u16) -> Lowered {
    (
        spell_effects(
            vec![one(target)],
            vec![EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
                count: NumberExpr::Constant(i64::from(count)),
                player: EffectRecipient::Target,
                chooser: EffectRecipient::Target,
            })],
            None,
        ),
        "spell.targeted_chosen_discard",
        "discard.targeted_chosen",
    )
}

pub(super) fn poison_placement(operation: &ir::Operation) -> Option<(&ir::PlayerSet, i64)> {
    use oracle_ir::counter::{CounterKind, CounterName};

    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Players(players),
            kind: CounterKind::Named(CounterName::PoisonCounter),
            amount: ir::Expr::Constant(amount),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    Some((players, i64::from(bounded_count(*amount)?)))
}

pub(super) fn draw_lose_life_poison(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{Expr::Constant, Instruction::Effect, PlayerRef::AbilityController, PlayerSet};
    let [
        Effect {
            operation:
                ir::Operation::Draw {
                    players: drawing,
                    amount: Constant(draw),
                },
            ..
        },
        Effect {
            operation:
                ir::Operation::LoseLife {
                    players: losing,
                    amount: Constant(life),
                },
            ..
        },
        Effect {
            operation: counters,
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let (poisoned, amount) = poison_placement(counters)?;
    let draw = i64::from(bounded_count(*draw)?);
    if *life <= 0 {
        return None;
    }
    let targeted = if single_announced_target(announcement).is_some_and(plain_player) {
        first_player(drawing).then_some(())?;
        first_player(losing).then_some(())?;
        first_player(poisoned).then_some(())?;
        true
    } else if unannounced(announcement)
        && matches!(drawing, PlayerSet::One(AbilityController))
        && matches!(losing, PlayerSet::One(AbilityController))
        && matches!(poisoned, PlayerSet::OpponentsOf(AbilityController))
    {
        false
    } else {
        return None;
    };
    Some(crate::compiler_player_counters::draw_lose_life_poison(
        draw, *life, amount, targeted,
    ))
}

pub(super) fn targeted_loss_and_gain(
    target: &ir::TargetSpec,
    loss: &ir::Operation,
    gain: &ir::Expr,
) -> Option<Lowered> {
    let ir::Operation::LoseLife { players, amount } = loss else {
        return None;
    };
    if !plain_player(target) || !first_player(players) {
        return None;
    }
    let amount = match (amount, gain) {
        (ir::Expr::Constant(loss), ir::Expr::Constant(gain))
            if loss == gain && *gain <= i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) =>
        {
            NumberExpr::Constant(*gain)
        }
        (ir::Expr::AnnouncedX, ir::Expr::AnnouncedX) => {
            NumberExpr::Variable(crate::NumberVariable::ChosenX)
        }
        _ => return None,
    };
    Some(crate::compiler_player_life_loss::spell(amount, true))
}

pub(in super::super) fn fixed_targeted_drain(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<(TargetSpecPredicate, i64)> {
    use ir::{
        Expr::Constant, Instruction::Effect, Operation, PlayerRef::AbilityController, PlayerSet,
    };

    let [
        Effect {
            operation:
                Operation::LoseLife {
                    players,
                    amount: Constant(loss),
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(AbilityController),
                    amount: Constant(gain),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !first_player(players)
        || loss != gain
        || !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(loss)
    {
        return None;
    }
    let predicate = activation_targets::player_target(single_announced_target(announcement)?)?;
    Some((predicate, *loss))
}
