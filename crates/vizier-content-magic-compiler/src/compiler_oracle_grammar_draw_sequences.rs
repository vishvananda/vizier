//! Ordered draws, resolution branches and shared draw-count bindings.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, PermanentType, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
    compiler_draw_life::{DrawLifeCount, bound_spell},
};

use super::super::{
    conditions, observed_pump, resource_triggers, single_announced_target, single_operation,
    target_domain, tokens, unannounced,
};
use super::{
    Lowered, Source, bounded_count,
    branches::{branch, draw, draw_count},
    spell,
};

#[path = "compiler_oracle_grammar_draw_keyword_actions.rs"]
mod keyword_actions;

pub(in crate::compiler::oracle_grammar::lowering) use keyword_actions::entry_clash;

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    ordered_branch(announcement, body, source)
        .or_else(|| life_drain_then_draw(announcement, body, source))
        .or_else(|| optional_tap_then_draw(announcement, body))
        .or_else(|| keyword_actions::lower(announcement, body, source))
        .or_else(|| {
            unannounced(announcement).then_some(())?;
            standalone_paid_scry(body, source)
                .or_else(|| bound_draw_count(body).map(bound_spell))
                .or_else(|| fixed_draw_then_loss(body))
                .or_else(|| draw_then_treasure(body, reminder, source))
                .or_else(|| super::super::hand_shuffle_receipt::spell(body))
                .or_else(|| shuffle_hand_graveyard_then_draw(body))
                .or_else(|| reveal_reward_draw(body, source))
        })
}

fn fixed_draw_then_loss(body: &ir::Program) -> Option<Lowered> {
    Some((
        spell_effects(
            Vec::new(),
            super::super::player_events::controller_draw_and_loss(body, 1)?,
            None,
        ),
        "spell.controller_draw_then_lose_life",
        "card_flow.fixed_draw_then_lose_life",
    ))
}

fn ordered_branch(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation: base, ..
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let rider = single_operation(then)?;
    let (AbilityAst::SpellEffects(mut primary), _, base_mechanic) =
        spell(announcement, base, false, source)?
    else {
        return None;
    };
    let labelled = |label: &str| {
        source
            .text
            .lines()
            .any(|line| line.trim_start().starts_with(label))
    };
    let (condition, rider, syntax, mechanic) = match condition {
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::CastDuringOwnMainPhase),
        } if labelled("Addendum — ") => {
            let effect = if unannounced(announcement) {
                draw_count(base)?;
                observed_pump::controller_life(rider)?
            } else {
                let ir::Operation::Move { .. } = base else {
                    return None;
                };
                draw(draw_count(rider)?)
            };
            (
                EffectCondition::SpellCastDuringOwnMainPhase,
                effect,
                "spell.addendum",
                "addendum.spell",
            )
        }
        _ => guarded_draw_or_scry(condition, base, rider, base_mechanic, labelled)?,
    };
    primary.effects.push(branch(condition, rider, None));
    Some((AbilityAst::SpellEffects(primary), syntax, mechanic))
}

fn guarded_draw_or_scry(
    condition: &ir::Condition,
    base: &ir::Operation,
    rider: &ir::Operation,
    base_mechanic: &'static str,
    labelled: impl Fn(&str) -> bool,
) -> Option<(EffectCondition, EffectSpec, &'static str, &'static str)> {
    match conditions::lower(condition) {
        Some(condition @ EffectCondition::SourceControllerLifeAtMost(_))
            if matches!(base, ir::Operation::Counter { .. }) =>
        {
            return Some((
                condition,
                draw(draw_count(rider)?),
                "spell.controller_life",
                if labelled("Fateful hour — ") {
                    "fateful_hour.spell"
                } else {
                    "controller_life.spell"
                },
            ));
        }
        Some(condition @ EffectCondition::ControllerDistinctCreaturePowersAtLeast(3))
            if labelled("Coven — ") =>
        {
            return Some((
                condition,
                draw(draw_count(rider)?),
                "spell.coven_draw",
                base_mechanic,
            ));
        }
        _ => {}
    }
    draw_count(base)?;
    let (condition, scry) = mana_paid_scry(condition, rider)?;
    Some((
        condition,
        scry,
        "spell.draw_then_paid_scry",
        if labelled("Adamant — ") {
            "adamant.draw_then_scry"
        } else {
            "mana.spent.draw_then_scry"
        },
    ))
}

fn standalone_paid_scry(body: &ir::Program, source: Source<'_>) -> Option<Lowered> {
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    otherwise.instructions.is_empty().then_some(())?;
    let (condition, scry) = mana_paid_scry(condition, single_operation(then)?)?;
    let labelled = source
        .clause
        .is_some_and(|clause| clause.starts_with("Adamant — "));
    Some((
        spell_effects(Vec::new(), vec![branch(condition, scry, None)], None),
        "mana.spent.condition",
        if labelled {
            "adamant.spell"
        } else {
            "mana.spent.spell"
        },
    ))
}

fn mana_paid_scry(
    condition: &ir::Condition,
    rider: &ir::Operation,
) -> Option<(EffectCondition, EffectSpec)> {
    let (color, minimum) = resource_triggers::mana_spent_at_least(condition)?;
    let ir::Operation::Scry {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(count),
    } = rider
    else {
        return None;
    };
    let (AbilityAst::SpellEffects(scry), ..) =
        crate::compiler_ordered_zones::scry_spell(bounded_count(*count)?, false)
    else {
        return None;
    };
    let [scry] = scry.effects.as_slice() else {
        return None;
    };
    Some((
        EffectCondition::SpellManaSpentAtLeast { color, minimum },
        scry.clone(),
    ))
}

fn life_drain_then_draw(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation: loss, ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::GainLife {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(gain),
                },
            ..
        },
        ir::Instruction::Effect {
            operation: cards, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let primary = super::targeted_loss_and_gain(
        single_announced_target(announcement)?,
        loss,
        &ir::Expr::Constant(*gain),
    )?;
    super::trailing_draw(primary, draw_count(cards)?, source)
}

fn optional_tap_then_draw(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let [
        optional,
        ir::Instruction::Effect {
            operation: cards, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let target = optional_tap_target(announcement, optional)?;
    if draw_count(cards)? != 1 {
        return None;
    }
    Some((
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::ChooseTappedState {
                    recipient: EffectRecipient::Target,
                },
                draw(1),
            ],
            None,
        ),
        "spell.targeted_tap_state_choice_then_draw",
        "permanent.choose_tapped_state_then_draw",
    ))
}

pub(super) fn optional_tap_only(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [optional] = body.instructions.as_slice() else {
        return None;
    };
    Some(crate::compiler::choose_target_tap_state(
        optional_tap_target(announcement, optional)?,
    ))
}

fn optional_tap_target(
    announcement: &ir::Announcement,
    instruction: &ir::Instruction,
) -> Option<TargetSpecPredicate> {
    use ir::{Instruction, KeywordAction, ObjectRef, Operation, PlayerRef, PlayerSet};
    let Instruction::Optional {
        decider: PlayerRef::AbilityController,
        body,
    } = instruction
    else {
        return None;
    };
    let Operation::Keyword {
        actor: PlayerSet::One(PlayerRef::AbilityController),
        action:
            KeywordAction::TapOrUntap {
                object:
                    ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0,
                    },
            },
    } = single_operation(body)?
    else {
        return None;
    };
    let target = single_announced_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || target.players.is_some()
    {
        return None;
    }
    Some(TargetSpecPredicate::PermanentTypes(
        super::super::target_move::permanent_type_alternatives(&target.filter)?,
    ))
}

fn draw_then_treasure(body: &ir::Program, reminder: bool, source: Source<'_>) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation: cards, ..
        },
        ir::Instruction::Effect {
            operation: create, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(create, ir::Operation::CreateTokens { entry, .. } if !entry.tapped) {
        return None;
    }
    let (token, tokens::Recipe::Treasure, _) = tokens::creation(create, source.clause)? else {
        return None;
    };
    Some((
        spell_effects(Vec::new(), vec![draw(draw_count(cards)?), token], None),
        "spell.draw_then_create_treasure",
        if reminder {
            "object.draw_then_create_token.treasure_reminder"
        } else {
            "object.draw_then_create_token"
        },
    ))
}

pub(in crate::compiler::oracle_grammar::lowering) fn bound_draw_count(
    body: &ir::Program,
) -> Option<DrawLifeCount> {
    let (prefix, value) = bound_draw_and_loss(body)?;
    match prefix {
        [] => draw_count_source(value),
        [ir::Instruction::Effect { result, operation }] => {
            commander_mana_value(value, result.0, operation)
        }
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar::lowering) fn mana_colors_bound_draw(
    body: &ir::Program,
) -> bool {
    bound_draw_and_loss(body).is_some_and(|(prefix, value)| {
        prefix.is_empty() && super::super::mana_colors::distinct_cast_colors(value)
    })
}

fn bound_draw_and_loss(body: &ir::Program) -> Option<(&[ir::Instruction], &ir::Expr)> {
    use ir::{Expr, Instruction::Effect, Operation, PlayerRef, PlayerSet};
    let [
        prefix @ ..,
        Effect {
            result,
            operation: Operation::BindValue { value },
        },
        Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::BoundValue(cards),
                },
            ..
        },
        Effect {
            operation:
                Operation::LoseLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::BoundValue(life),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (result.0 == cards.0 && result.0 == life.0).then_some((prefix, value))
}

fn draw_count_source(value: &ir::Expr) -> Option<DrawLifeCount> {
    use ir::{Expr, ObjectFilter, ObjectSet, PlayerRef, PlayerSet};
    match value {
        Expr::CountObjects(objects) => {
            let ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter,
            } = objects.as_ref()
            else {
                return None;
            };
            if super::super::activation::controlled_creatures(filter) {
                return Some(DrawLifeCount::Creatures(None));
            }
            let ObjectFilter::AllOf(filters) = filter else {
                return None;
            };
            let ([ObjectFilter::Subtype(subtype), scope] | [scope, ObjectFilter::Subtype(subtype)]) =
                filters.as_slice()
            else {
                return None;
            };
            matches!(
                scope,
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
            .then_some(())?;
            let subtype = super::super::target_move::permanent_subtype(subtype)?;
            Some(DrawLifeCount::Creatures(Some(subtype)))
        }
        Expr::CountManaSymbols { objects, colors }
            if matches!(
                objects.as_ref(),
                ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ObjectFilter::ControlledBy(PlayerSet::One(
                        PlayerRef::AbilityController
                    )),
                }
            ) =>
        {
            let [color] = colors.as_slice() else {
                return None;
            };
            Some(DrawLifeCount::Devotion(
                super::color(color).filter(|v| *v != crate::ManaColor::Colorless)?,
            ))
        }
        _ => None,
    }
}

fn commander_mana_value(
    value: &ir::Expr,
    chosen: u32,
    operation: &ir::Operation,
) -> Option<DrawLifeCount> {
    use ir::{Expr, ObjectSet, PlayerRef};
    let Expr::ObjectProperty {
        information: ir::Information::CurrentOrLastKnown,
        object:
            ir::ObjectRef::Result {
                result,
                phase: ir::ObjectPhase::After,
                index: 0,
            },
        property: ir::Property::ManaValue,
    } = value
    else {
        return None;
    };
    let ir::Operation::ChooseObjects {
        player: PlayerRef::AbilityController,
        objects: ObjectSet::Union(zones),
        count: ir::Count::Exactly(Expr::Constant(1)),
        constraints,
    } = operation
    else {
        return None;
    };
    if result.0 != chosen || !constraints.is_empty() {
        return None;
    }
    let [first, second] = zones.as_slice() else {
        return None;
    };
    let zone = |objects: &ObjectSet| {
        let ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Shared(zone),
            filter,
        } = objects
        else {
            return None;
        };
        conditions::own_commander(filter).then_some(zone.clone())
    };
    matches!(
        (zone(first)?, zone(second)?),
        (ir::EventZone::Battlefield, ir::EventZone::Command)
            | (ir::EventZone::Command, ir::EventZone::Battlefield)
    )
    .then_some(DrawLifeCount::CommanderManaValue)
}

fn shuffle_hand_graveyard_then_draw(body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr, Instruction, ObjectSet, Operation, PlayerRef, PlayerSet};
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body: shuffle,
        },
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::All,
                    amount: Expr::Constant(count),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Union(zones),
                    destination:
                        ir::MovementDestination::Library {
                            position: ir::LibraryPosition::Top,
                            order: ir::MovementOrder::DestinationDefault,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Shuffle {
                    players: PlayerSet::One(PlayerRef::Bound(player)),
                    excluding: None,
                },
            ..
        },
    ] = shuffle.instructions.as_slice()
    else {
        return None;
    };
    if binding.0 != player.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let [first, second] = zones.as_slice() else {
        return None;
    };
    let zone = |objects: &ObjectSet| match objects {
        ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope:
                ir::ZoneScope::Players {
                    players: PlayerSet::One(PlayerRef::Bound(owner)),
                    zone,
                },
            filter: ir::ObjectFilter::Any,
        } if owner.0 == binding.0 => Some(zone.clone()),
        _ => None,
    };
    if !matches!(
        (zone(first)?, zone(second)?),
        (ir::EventZone::Hand, ir::EventZone::Graveyard)
            | (ir::EventZone::Graveyard, ir::EventZone::Hand)
    ) {
        return None;
    }
    Some((
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ResetHands {
                players: crate::HandShufflePlayers::All,
                movement: crate::HandResetMovement::ShuffleIntoLibrary {
                    include_graveyard: true,
                },
                draw: crate::HandResetDraw::Fixed(i64::from(bounded_count(*count)?)),
            }],
            None,
        ),
        "hand.each_player_shuffle_hand_graveyard_then_draw",
        "hand.shuffle_reset",
    ))
}

fn reveal_reward_draw(body: &ir::Program, source: Source<'_>) -> Option<Lowered> {
    use ir::{Expr, Instruction::Effect, ObjectFilter, ObjectSet, Operation, PlayerRef, PlayerSet};
    let [
        Effect {
            operation:
                Operation::Reveal {
                    objects: ObjectSet::LibraryTops(PlayerSet::All),
                },
            result,
        },
        Effect {
            operation:
                Operation::CreateTokens {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    tokens,
                    entry,
                },
            ..
        },
        Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::All,
                    amount: Expr::Constant(1),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if entry.tapped
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return None;
    }
    let [
        ir::TokenSpec {
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(token),
            amount: Expr::CountObjects(counted),
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects,
        filter: ObjectFilter::Not(excluded),
    } = counted.as_ref()
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::Observed(revealed) if revealed.0 == result.0)
        || !matches!(excluded.as_ref(), ObjectFilter::CardType(CardType::Land))
    {
        return None;
    }
    let token = tokens::creature(token, source.clause)?;
    let effect = EffectSpec::Primitive(crate::EffectPrimitive::CountedTopReveal {
        recipient: EffectRecipient::AllPlayers,
        region: vizier_rules::RegionKind::Library,
        excluded_types: vec![PermanentType::Land],
        reward: crate::compiler_parley::RevealReward::Token(Box::new(token)),
    });
    let draw = EffectSpec::Primitive(crate::EffectPrimitive::Draw {
        recipient: EffectRecipient::AllPlayers,
        count: crate::NumberExpr::Constant(1),
    });
    Some((
        spell_effects(Vec::new(), vec![effect, draw], None),
        "card_flow.counted_top_reveal",
        if source
            .clause
            .is_some_and(|clause| clause.starts_with("Parley — "))
        {
            "parley"
        } else {
            "card_flow.counted_top_reveal"
        },
    ))
}
