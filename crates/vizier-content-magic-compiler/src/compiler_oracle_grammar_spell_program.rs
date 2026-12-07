//! Lower fixed spell operations and verified sequences in their resolution order.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    TargetSpecPredicate,
};

use super::{
    Lowered, Source, activation, color, counters, creature_target, damage, divided_damage,
    first_target, payment, search, single_announced_target, single_target, spell, target_domain,
    target_move, unannounced,
};

#[path = "compiler_oracle_grammar_global_pump.rs"]
mod global_pump;
use global_pump::global_pump;
pub(super) use global_pump::{controlled_pump_set, global_creatures};

#[path = "compiler_oracle_grammar_investigate_set.rs"]
mod investigate_set;

#[path = "compiler_oracle_grammar_domain_spells.rs"]
mod domain;
use domain::{domain_player_spell, domain_pump};

#[path = "compiler_oracle_grammar_ante_spells.rs"]
mod ante;
pub(super) use ante::ante_top_card;
#[path = "compiler_oracle_grammar_spell_branches.rs"]
pub(crate) mod branches;
#[path = "compiler_oracle_grammar_creature_targets.rs"]
mod creature_targets;
#[path = "compiler_oracle_grammar_draw_sequences.rs"]
mod draw_sequences;
pub(super) use draw_sequences::{bound_draw_count, entry_clash, mana_colors_bound_draw};
#[path = "compiler_oracle_grammar_cast_flash.rs"]
mod cast_flash;
#[path = "compiler_oracle_grammar_library_consultation.rs"]
mod consultation;
#[path = "compiler_oracle_grammar_spell_continuous_sequences.rs"]
mod continuous_sequences;
#[path = "compiler_oracle_grammar_spell_destruction.rs"]
mod destruction;
#[path = "compiler_oracle_grammar_library_receipts.rs"]
mod library_receipts;
#[path = "compiler_oracle_grammar_spell_modifier_tap.rs"]
mod modifier_tap;
pub(super) use destruction::destroy_then_gain_life;
pub(in crate::compiler) use destruction::destroy_then_pump_creatures;
#[path = "compiler_oracle_grammar_spell_followups.rs"]
mod followups;
pub(super) use followups::exile_and_gain_power;
#[path = "compiler_oracle_grammar_hand_spells.rs"]
mod hand;
#[path = "compiler_oracle_grammar_spell_movement.rs"]
mod movement;
pub(super) use movement::cloak_disguise_subset;
#[path = "compiler_oracle_grammar_player_spells.rs"]
mod player_spells;
pub(super) use creature_targets::{characteristic_conjunction, creature_filter};
#[path = "compiler_oracle_grammar_set_spells.rs"]
mod set_spells;
#[path = "compiler_oracle_grammar_staged_search.rs"]
mod staged_search;
use player_spells::{draw_lose_life_poison, poison_placement, targeted_loss_and_gain};
#[path = "compiler_oracle_grammar_repeated_choice.rs"]
mod repeated_choice;
#[path = "compiler_oracle_grammar_resource_sequences.rs"]
mod resource_sequences;
#[path = "compiler_oracle_grammar_subgame.rs"]
mod subgame;
pub(super) use player_spells::{
    activated_hand_inspection, fixed_targeted_drain, group_loss_and_gain, player_spell,
};

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = investigate_set::lower(announcement, body, reminder)
        .or_else(|| cast_flash::lower(announcement, body))
        .or_else(|| counters::distributed_chosen_x(announcement, body))
        .or_else(|| super::counter_doubling::spell(announcement, body))
        .or_else(|| continuous_sequences::separate_target_pumps(announcement, body))
        .or_else(|| modifier_tap::lower(announcement, body, reminder, source))
        .or_else(|| {
            super::fight::fixed_modifier_then_fight(announcement, &body.instructions, source)
        })
        .or_else(|| continuous_sequences::temporary_control(announcement, &body.instructions))
        .or_else(|| continuous_sequences::modifier_then_role(announcement, &body.instructions))
        .or_else(|| continuous_sequences::modifier_then_role_each(announcement, &body.instructions))
        .or_else(|| continuous_sequences::cant_block_then_goad(announcement, &body.instructions))
        .or_else(|| continuous_sequences::any_number_cannot_block(announcement, body))
        .or_else(|| continuous_sequences::colored_pump_pair(announcement, &body.instructions))
        .or_else(|| damage::remove_damaged_keyword(announcement, &body.instructions))
        .or_else(|| super::damage_parts::unpreventable_creature_damage(announcement, body))
        .or_else(|| destruction::lower(announcement, body, source))
        .or_else(|| super::animations::earthbend_spell(announcement, body, reminder))
        .or_else(|| super::actions::airbend_spell(announcement, body))
        .or_else(|| super::actions::prepare_spell(announcement, body))
        .or_else(|| super::actions::connive_then_phase_out(announcement, body))
        .or_else(|| super::chosen_characteristics::chosen_creature_type_pump(announcement, body))
        .or_else(|| consultation::lower(announcement, body))
        .or_else(|| library_receipts::lower(announcement, body))
        .or_else(|| super::library_piles::spell(announcement, body))
        .or_else(|| super::bounded_draws::spell(announcement, body))
        .or_else(|| super::simultaneous_sacrifice::spell(announcement, body))
        .or_else(|| staged_search::lower(announcement, body))
        .or_else(|| movement::lower(announcement, &body.instructions))
        .or_else(|| branches::lower(announcement, body, source))
        .or_else(|| super::combat_owner::reassign_defending_blocker(announcement, body))
        .or_else(|| super::block_reactions::random_piles(announcement, body))
        .or_else(|| repeated_choice::opponent_graveyard(announcement, body))
        .or_else(|| controlled_hand_card_play(announcement, body))
        .or_else(|| subgame::library_subgame_life_loss(announcement, body))
        .or_else(|| super::delayed_events::spell_combat_history(announcement, body))
        .or_else(|| set_spells::lower(announcement, body))
        .or_else(|| resource_sequences::lower(announcement, body))
        .or_else(|| super::voting::lower(None, announcement, body, source))
        .or_else(|| super::turn_damage::spell(announcement, body))
        .or_else(|| ante::lower(announcement, body))
        .or_else(|| super::role_tokens::spell_sequence(announcement, body))
        .or_else(|| followups::damage_scry(announcement, &body.instructions))
        .or_else(|| followups::tap_then_damage_flying(announcement, &body.instructions))
        .or_else(|| followups::matched_counter_targets(announcement, &body.instructions))
        .or_else(|| super::public_selection::spell(announcement, body, reminder, source))
        .or_else(|| draw_sequences::optional_tap_only(announcement, body))
        .or_else(|| followups::cipher(announcement, &body.instructions, reminder, source))
        .or_else(|| followups::graveyard_mana_and_life(announcement, &body.instructions))
        .or_else(|| draw_sequences::lower(announcement, body, reminder, source))
        .or_else(|| super::player_events::ordered_spell(announcement, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) = super::prowl::spell(announcement, body, reminder, source) {
        return Some(lowered);
    }
    if let Some((ir::Instruction::Effect { operation, .. }, prefix)) =
        body.instructions.split_last()
        && next_upkeep_draw(operation)
    {
        if prefix.is_empty() && unannounced(announcement) {
            return Some((
                spell_effects(
                    Vec::new(),
                    vec![crate::compiler_schedule::delayed_draw_effect()],
                    None,
                ),
                "spell.schedule_draw_next_upkeep",
                "turn.schedule_typed_effect",
            ));
        }
        if let [ir::Instruction::Effect { operation, .. }] = prefix
            && let Some(lowered) = followups::haste_untap_and_upkeep_draw(announcement, operation)
        {
            return Some(lowered);
        }
        let immediate = ir::Program {
            instructions: prefix.to_vec(),
        };
        let primary = branches::lower(announcement, &immediate, source)
            .or_else(|| lower_immediate(announcement, &immediate, reminder, source))?;
        return crate::compiler_delayed_draw::append_restriction_draw(primary.clone())
            .or_else(|| crate::compiler_schedule::append_next_upkeep_draw(primary));
    }
    lower_immediate(announcement, body, reminder, source)
        .or_else(|| super::ordered_objects::spell(announcement, body))
        .or_else(|| {
            target_move::return_bounded_targets(announcement, super::single_operation(body)?)
        })
}

fn controlled_hand_card_play(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Count, Expr, HandPick, ObjectFilter, Operation, PlayerRef, PlayerSet, TargetKind,
        TargetSlot,
    };
    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    // TheyPlayIt includes both control intervals and the land mana restrictions.
    matches!(
        super::single_operation(body)?,
        Operation::PickFromHand {
            actor: PlayerSet::One(PlayerRef::AbilityController),
            player: PlayerRef::Target {
                slot: TargetSlot(0),
                index: 0
            },
            filter: ObjectFilter::Any,
            count: Count::Exactly(Expr::Constant(1)),
            then: HandPick::TheyPlayIt,
        }
    )
    .then(crate::compiler_controlled_play::controlled_hand_card_play)
}

fn lower_immediate(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, Operation};
    if let Some(lowered) = draw_lose_life_poison(announcement, &body.instructions) {
        return Some(lowered);
    }
    if let Some((draw, discard)) = activation::draw_discard_counts(announcement, body) {
        return Some((
            spell_effects(
                Vec::new(),
                vec![EffectSpec::Primitive(
                    EffectPrimitive::draw_then_discard_chosen(
                        draw,
                        discard,
                        EffectRecipient::AbilityController,
                    ),
                )],
                None,
            ),
            "spell.draw_then_discard_chosen",
            "card_flow.draw_then_discard_chosen",
        ));
    }
    if let Some((draw, put)) =
        super::library_inspection::draw_then_topdeck_counts(announcement, body)
        && draw > 1
        && put > 1
    {
        return Some(crate::compiler_ordered_zones::card_flow::draw_then_topdeck_spell(draw, put));
    }
    if let Some(lowered) = guarded_destruction(announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = followups::exile_and_gain_power(announcement, &body.instructions) {
        return Some(lowered);
    }
    if let Some(lowered) = super::mass_damage::destruction_count_spell(announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) =
        domain_pump(announcement, body).or_else(|| domain_player_spell(announcement, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) = player_spells::land_mana_sequence(announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = super::library_inspection::spell(announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = super::coin_loop::spell(announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = divided_damage::spell(announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = shared_color(announcement, body, false) {
        return Some(lowered);
    }
    if let Some(lowered) = damage::death_rider(announcement, body)
        .or_else(|| damage::dealt_damage_regeneration(announcement, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) = search::spell(announcement, body).or_else(|| {
        unannounced(announcement)
            .then(|| discard_hands_then_draw(body))
            .flatten()
    }) {
        return Some(lowered);
    }
    if let Some(lowered) = payment::spell(announcement, &body.instructions) {
        return Some(lowered);
    }
    if let Some(lowered) =
        followups::counter_payment_rider(announcement, &body.instructions, source)
    {
        return Some(lowered);
    }
    if let Some(lowered) = payment::group_resource_or_lose_life(announcement, &body.instructions) {
        return Some(lowered);
    }
    if let Some(lowered) = hand::lower(announcement, body, source) {
        return Some(lowered);
    }
    if let Some(lowered) = temporary_control(announcement, &body.instructions) {
        return Some(lowered);
    }
    if let Some(lowered) = support_then_control(announcement, &body.instructions) {
        return Some(lowered);
    }
    if let Some(lowered) = super::prevention::spell_program_interception(announcement, body)
        .or_else(|| super::prevention::untap_prevent_combat(announcement, body))
        .or_else(|| super::untap::spell(announcement, &body.instructions))
    {
        return Some(lowered);
    }
    if let Some((Effect { operation, .. }, prefix)) = body.instructions.split_last()
        && let Some(primary) = super::untap::spell(announcement, prefix)
    {
        return match operation {
            Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(count),
            } => trailing_draw(primary, bounded_count(*count)?, source),
            Operation::Keyword {
                action: ir::KeywordAction::Investigate { times: None },
                ..
            } => {
                let (rider, _, _) = super::actions::spell(operation, source)?;
                crate::compiler_investigate_rider::investigate_rider(primary.0, rider)
            }
            _ => None,
        };
    }
    if let Some((
        Effect {
            operation:
                Operation::Draw {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(count),
                },
            ..
        },
        payment,
    )) = body.instructions.split_last()
        && let Some(lowered) = payment::spell(announcement, payment)
    {
        return trailing_draw(lowered, bounded_count(*count)?, source);
    }
    match body.instructions.as_slice() {
        [Effect { operation, .. }] => super::role_tokens::spell(announcement, operation)
            .or_else(|| spell(announcement, operation, reminder, source)),
        [
            Effect {
                operation: first, ..
            },
            Effect {
                operation: next, ..
            },
        ] => match next {
            Operation::LoseLife {
                players,
                amount: ir::Expr::Constant(loss),
            } if first_player(players) && *loss >= 0 => {
                plain_player(single_announced_target(announcement)?).then_some(())?;
                let effects = super::player_events::draw_and_loss(
                    body,
                    EffectRecipient::Target,
                    0..=i64::MAX,
                )?;
                Some(crate::compiler_target_player::draw_then_lose_life(effects))
            }
            Operation::LoseLife {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::AnnouncedX,
            } if unannounced(announcement)
                && matches!(
                    first,
                    Operation::Draw {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::AnnouncedX,
                    }
                ) =>
            {
                Some(crate::compiler_draw_life::chosen_x())
            }
            Operation::LoseLife {
                players,
                amount: ir::Expr::AnnouncedX,
            } if first_player(players)
                && matches!(
                    first,
                    Operation::Draw { players, amount: ir::Expr::AnnouncedX }
                        if first_player(players)
                ) =>
            {
                plain_player(single_announced_target(announcement)?)
                    .then(crate::compiler_draw_life::targeted_chosen_x)
            }
            Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(count),
            } if *count > 0 => {
                let count = u16::try_from(*count).ok()?;
                trailing_draw(spell(announcement, first, reminder, source)?, count, source)
            }
            Operation::Scry {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(count),
            } if unannounced(announcement)
                && matches!(
                    first,
                    Operation::Draw {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(1),
                    }
                ) =>
            {
                Some(crate::compiler_ordered_zones::scry_spell(
                    bounded_count(*count)?,
                    true,
                ))
            }
            Operation::GainLife {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(life),
            } if *life > 0 => {
                if unannounced(announcement) {
                    return player_spells::group_loss_and_gain(first, *life);
                }
                let target = single_announced_target(announcement)?;
                let amount = ir::Expr::Constant(*life);
                targeted_loss_and_gain(target, first, &amount)
                    .or_else(|| damage_and_life(target, first, &amount, source))
            }
            Operation::GainLife {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: amount @ ir::Expr::AnnouncedX,
            } => {
                let target = single_announced_target(announcement)?;
                targeted_loss_and_gain(target, first, amount).or_else(|| {
                    damage_and_life(single_target(announcement)?, first, amount, source)
                })
            }
            Operation::Surveil {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(count),
            } => followups::surveil(
                spell(announcement, first, reminder, source)?,
                bounded_count(*count)?,
                source,
            ),
            Operation::Scry { .. } | Operation::Keyword { .. } | Operation::CreateTokens { .. }
                if matches!(
                    first,
                    Operation::CreateContinuousEffect { changes, .. }
                        if matches!(changes.as_slice(), [ir::Change::Pump { .. }, ir::Change::GrantKeyword(_)])
                ) =>
            {
                pump_keyword_rider(
                    spell(announcement, first, reminder, source)?,
                    next,
                    reminder,
                    source,
                )
            }
            Operation::Keyword {
                action: ir::KeywordAction::Investigate { times: None },
                ..
            } => {
                let (rider, _, _) = super::actions::spell(next, source)?;
                let (primary, _, _) = spell(announcement, first, reminder, source)?;
                crate::compiler_power_destroy_riders::append_rider(primary.clone(), &rider)
                    .or_else(|| followups::investigate(primary, rider))
            }
            Operation::Scry { .. } => {
                let (rider, _, _) = unannounced_spell(next)?;
                crate::compiler_power_destroy_riders::append_rider(
                    spell(announcement, first, reminder, source)?.0,
                    &rider,
                )
            }
            Operation::Keyword { .. } => {
                let action = super::actions::controller_action(next)?;
                if let ir::KeywordAction::Discover { amount } = action {
                    return followups::discover(announcement, first, amount, reminder, source);
                }
                let primary = spell(announcement, first, reminder, source)?;
                followups::keyword(primary.clone(), action, source)
                    .or_else(|| super::fixed_actions::spell_followup(primary, next, source))
            }
            Operation::CreateDelayedTrigger { .. } => {
                followups::target_power_trample_then_destroy(announcement, first, next)
            }
            _ => None,
        },
        _ => None,
    }
}

fn guarded_destruction(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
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
    if !otherwise.instructions.is_empty()
        || !matches!(
            control_count(condition),
            Some((ir::PlayerRef::AbilityController, _, 1))
        )
    {
        return None;
    }
    let condition @ EffectCondition::ObjectSetNonEmpty(_) = super::conditions::lower(condition)?
    else {
        return None;
    };
    let operation @ ir::Operation::Destroy { .. } = super::single_operation(then)? else {
        return None;
    };
    let (ast, _, _) = target_move::spell(super::single_target(announcement)?, operation)?;
    crate::compiler_permanent_guard::guard_destroy(ast, condition)
}

pub(super) fn shared_color(
    announcement: &ir::Announcement,
    body: &ir::Program,
    labelled: bool,
) -> Option<Lowered> {
    use ir::{EffectSubjects, ObjectRef, Operation, Recipients};

    let target = super::single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let kind = target_move::type_filter(&target.filter)?;
    let predicate = || TargetSpecPredicate::PermanentTypes(vec![kind]);
    let lowered = match super::single_operation(body)? {
        Operation::Destroy {
            objects,
            regeneration: true,
        } if shared_color_objects(objects, kind) => {
            crate::compiler_destruction::spell_target(predicate(), true)?
        }
        Operation::DealDamage {
            source: ObjectRef::Source,
            recipients: Recipients::Objects(objects),
            amount: ir::Expr::Constant(amount),
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty() && *amount > 0 && shared_color_objects(objects, kind) => {
            crate::compiler::numeric_effect::targeted_damage(*amount, predicate(), None)
        }
        Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: EffectSubjects::Objects(objects),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } if shared_color_objects(objects, kind)
            && matches!(
                changes.as_slice(),
                [ir::Change::Pump { .. } | ir::Change::GrantKeyword(_)]
            ) =>
        {
            super::target_modifiers(predicate(), changes)?
        }
        _ => return None,
    };
    let (AbilityAst::SpellEffects(spell), _, mechanic) = lowered else {
        return None;
    };
    crate::compiler_radiance::wrap(spell, labelled, mechanic)
}

fn shared_color_objects(objects: &ir::ObjectSet, kind: crate::PermanentType) -> bool {
    use ir::ObjectFilter::{AllOf, AnyOf, Not, SameObject, Shares};
    use ir::ObjectRef::Target;

    let target = |object: &ir::ObjectRef| {
        matches!(
            object,
            Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: AnyOf(choices),
    } = objects
    else {
        return false;
    };
    let ([AllOf(others), SameObject(selected)] | [SameObject(selected), AllOf(others)]) =
        choices.as_slice()
    else {
        return false;
    };
    if !target(selected) || others.len() != 3 {
        return false;
    }
    others.iter().any(|filter| target_move::type_filter(filter) == Some(kind))
        && others.iter().any(|filter| {
            matches!(filter, Not(excluded) if matches!(excluded.as_ref(), SameObject(object) if target(object)))
        })
        && others.iter().any(|filter| {
            matches!(filter, Shares { property: ir::DistinctProperty::Colors, with } if target(with))
        })
}

pub(super) fn next_upkeep_draw(operation: &ir::Operation) -> bool {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::NextTurn,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::UpkeepBegins,
        }
    ) && matches!(
        super::single_operation(body),
        Some(ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(1),
        })
    )
}

fn pump_keyword_rider(
    (primary, syntax, mechanic): Lowered,
    next: &ir::Operation,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    match next {
        ir::Operation::Scry {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } => crate::compiler_pump_scry::pump_keyword_then_scry(primary, bounded_count(*count)?),
        ir::Operation::Keyword {
            action: ir::KeywordAction::Investigate { times: None },
            ..
        } => {
            let (rider, _, _) = super::actions::spell(next, source)?;
            crate::compiler_investigate_rider::investigate_rider(primary, rider)
        }
        ir::Operation::Keyword {
            action: ir::KeywordAction::Learn,
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => crate::compiler_learn::then_learn((primary, syntax, mechanic)),
        ir::Operation::CreateTokens { .. } => {
            let (rider, _, _) = super::tokens::spell(next, reminder, source.clause)?;
            let spell =
                crate::compiler::composed_temporary_pump::pump_and_treasure(primary, rider)?;
            Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
        }
        _ => None,
    }
}

fn temporary_control(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    control_creature(super::single_target(announcement)?, instructions)
}

fn support_then_control(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    let [support, control] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || support.slot.0 != 0
        || control.slot.0 != 1
        || control.players.is_some()
        || control.distribute.is_some()
        || !control.constraints.is_empty()
        || control.chooser.is_some()
        || !matches!(control.count, ir::Count::Exactly(ir::Expr::Constant(1)))
    {
        return None;
    }
    let (ir::Instruction::Effect { operation, .. }, tail) = instructions.split_first()? else {
        return None;
    };
    let maximum = counters::support_slot_amount(support, operation, false)?;
    let (primary, _, _) = crate::compiler_support::support_spell(maximum);
    let (rider, _, _) = control_creature(control, tail)?;
    let spell = crate::compiler_support_temporary_control::support_and_control(primary, rider)?;
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.support_temporary_control",
        "continuous.temporary_control_untap_haste",
    ))
}

fn control_creature(target: &ir::TargetSpec, instructions: &[ir::Instruction]) -> Option<Lowered> {
    use ir::{
        Duration::EndOfTurn, EffectEvaluation::Snapshot, EffectSubjects::Objects,
        Instruction::Effect, ObjectRef::Source, Operation::CreateContinuousEffect,
    };
    if !super::creature_permanent(target) {
        return None;
    }
    let [
        Effect {
            operation:
                CreateContinuousEffect {
                    source: Source,
                    affected: Objects(controlled),
                    changes: control,
                    duration: EndOfTurn,
                    evaluation: Snapshot,
                },
            ..
        },
        Effect {
            operation:
                ir::Operation::SetTapped {
                    objects: untapped,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation:
                CreateContinuousEffect {
                    source: Source,
                    affected: Objects(haste),
                    changes: grant,
                    duration: EndOfTurn,
                    evaluation: Snapshot,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let selects = |objects: &ir::ObjectSet| matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) if slot.0 == target.slot.0);
    (selects(controlled)
        && selects(untapped)
        && selects(haste)
        && matches!(
            control.as_slice(),
            [ir::Change::SetController(ir::PlayerRef::AbilityController)]
        )
        && matches!(grant.as_slice(), [ir::Change::GrantKeyword(keyword)]
            if super::super::keywords::granted_flag(keyword) == Some(crate::GrantedKeyword::Haste)))
    .then(|| crate::compiler_temporary_control::untap_haste_spell(Vec::new()))
}

fn discard_hands_then_draw(body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr, Instruction, Operation, PlayerRef, PlayerSet};
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body: discard,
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
    let Operation::Discard {
        players: PlayerSet::One(PlayerRef::Bound(actor)),
        amount: Expr::CountObjects(hand),
        random: false,
    } = super::single_operation(discard)?
    else {
        return None;
    };
    if actor.0 != binding.0
        || !matches!(hand.as_ref(), ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope: ir::ZoneScope::Players {
            players: PlayerSet::One(PlayerRef::Bound(owner)),
            zone: ir::EventZone::Hand,
        },
        filter: ir::ObjectFilter::Any,
    } if owner.0 == binding.0)
    {
        return None;
    }
    Some((
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ResetHands {
                players: crate::HandShufflePlayers::All,
                movement: crate::HandResetMovement::Discard,
                draw: crate::HandResetDraw::Fixed(i64::from(bounded_count(*count)?)),
            }],
            None,
        ),
        "hand.each_player_discard_then_draw",
        "hand.reset",
    ))
}

fn trailing_draw(
    (ast, syntax, mechanic): Lowered,
    count: u16,
    source: Source<'_>,
) -> Option<Lowered> {
    let AbilityAst::SpellEffects(first) = ast else {
        return None;
    };
    let (AbilityAst::SpellEffects(draw), _, _) = crate::compiler_draw::controller_draw_spell(count)
    else {
        return None;
    };
    let combined = crate::compiler::spell_cantrip::append_controller_draw(first, draw)?;
    let (syntax, mechanic) = crate::compiler::spell_cantrip::trailing_draw_contract(
        syntax,
        mechanic,
        source
            .clause
            .is_some_and(|clause| clause.contains(". Draw ")),
    );
    Some((AbilityAst::SpellEffects(combined), syntax, mechanic))
}

fn damage_and_life(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
    life: &ir::Expr,
    source: Source<'_>,
) -> Option<Lowered> {
    let ir::Operation::DealDamage {
        amount: damage,
        recipients,
        preventable: true,
        source: ir::ObjectRef::Source,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let predicate = damage::target(target, recipients)?;
    match (predicate, damage, life) {
        (TargetSpecPredicate::Any, ir::Expr::AnnouncedX, ir::Expr::AnnouncedX) => Some(
            crate::compiler::numeric_effect::chosen_x::chosen_x_damage(true),
        ),
        (
            predicate @ (TargetSpecPredicate::Any | TargetSpecPredicate::PlayerOrPlaneswalker),
            ir::Expr::Constant(damage),
            ir::Expr::Constant(life),
        ) if *damage > 0 && *life > 0 => Some(crate::compiler::numeric_effect::damage_life::spell(
            predicate, *damage, *life,
        )),
        (predicate, ir::Expr::Constant(damage), ir::Expr::Constant(life))
            if predicate == creature_target() && *damage > 0 && *life > 0 =>
        {
            let (ability, syntax, mechanic) =
                crate::compiler::numeric_effect::damage_life::spell(predicate, *damage, *life);
            let mechanic = if source
                .clause
                .is_some_and(|clause| clause.contains(". You gain "))
            {
                "damage.targeted_and_controller_life_gain_separate_sentence"
            } else {
                mechanic
            };
            Some((ability, syntax, mechanic))
        }
        _ => None,
    }
}

pub(super) fn bounded_count(count: i64) -> Option<u16> {
    u16::try_from(count)
        .ok()
        .filter(|n| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(n))
}

pub(super) fn unannounced_spell(operation: &ir::Operation) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet};
    match operation {
        Operation::LoseLife { .. } => Some((
            spell_effects(
                Vec::new(),
                vec![super::player_events::group_life_loss(operation)?],
                None,
            ),
            "spell.group_life_loss",
            "life.group_loss",
        )),
        Operation::SetTapped {
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ir::ObjectFilter::AllOf(filters),
                },
            tapped: true,
        } if matches!(
            filters.as_slice(),
            [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(AbilityController)),
            ] | [
                ir::ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(AbilityController)),
                ir::ObjectFilter::CardType(CardType::Creature),
            ]
        ) =>
        {
            Some(crate::compiler_tap::tap_opponents_creatures())
        }
        Operation::SetTapped {
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
            tapped,
        } => set_battlefield_creatures_tapped(filter, *tapped),
        Operation::PutCounters { .. } => {
            if let Some((PlayerSet::OpponentsOf(AbilityController), amount)) =
                poison_placement(operation)
            {
                return Some(crate::compiler_player_counters::poison_spell(
                    amount,
                    crate::PlayerCounterRecipients::EachOpponent,
                ));
            }
            counters::object_set_spell(operation)
        }
        Operation::Scry {
            players: PlayerSet::One(AbilityController),
            amount: Constant(count),
        } => Some(crate::compiler_ordered_zones::scry_spell(
            bounded_count(*count)?,
            false,
        )),
        Operation::Surveil {
            players: PlayerSet::One(AbilityController),
            amount: Constant(count),
        } => Some((
            spell_effects(
                Vec::new(),
                vec![crate::compiler_ordered_zones::surveil::effect(
                    bounded_count(*count)?,
                )],
                None,
            ),
            "spell.surveil",
            "zone.surveil",
        )),
        Operation::Draw {
            players: PlayerSet::All,
            amount,
        } => {
            let count = match amount {
                Constant(count) => NumberExpr::Constant(i64::from(bounded_count(*count)?)),
                ir::Expr::AnnouncedX => NumberExpr::Variable(crate::NumberVariable::ChosenX),
                _ => return None,
            };
            Some((
                spell_effects(
                    Vec::new(),
                    vec![crate::compiler_draw_each_player::effect(count)],
                    None,
                ),
                "spell.each_player_draw",
                "draw.each_player_numeric",
            ))
        }
        Operation::DealDamage {
            source: ir::ObjectRef::Source,
            recipients,
            amount: Constant(amount),
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty() && *amount > 0 => {
            creature_mass_damage(recipients, *amount)
        }
        Operation::Keyword {
            actor: PlayerSet::One(AbilityController),
            action:
                ir::KeywordAction::Proliferate {
                    times: times @ (None | Some(ir::Expr::AnnouncedX)),
                },
        } => Some((
            spell_effects(
                Vec::new(),
                vec![EffectSpec::Proliferate {
                    times: times.as_ref().map_or(NumberExpr::Constant(1), |_| {
                        NumberExpr::Variable(crate::NumberVariable::ChosenX)
                    }),
                }],
                None,
            ),
            "spell.proliferate",
            "counter.proliferate",
        )),
        Operation::Keyword {
            actor: PlayerSet::One(AbilityController),
            action: ir::KeywordAction::TakeExtraTurn { times: None },
        } => Some((
            spell_effects(Vec::new(), vec![EffectSpec::GrantExtraTurn], None),
            "spell.grant_extra_turn",
            "turn.grant_extra",
        )),
        Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected:
                ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                }),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } => global_pump(filter, changes),
        Operation::Destroy {
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
            regeneration,
        } => destroy_battlefield_set(filter, *regeneration),
        _ => None,
    }
}

fn set_battlefield_creatures_tapped(filter: &ir::ObjectFilter, tapped: bool) -> Option<Lowered> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Color};
    if !tapped && activation::controlled_creatures(filter) {
        let selector = crate::compiler_object_set::creature_selector(
            None,
            Some(EffectRecipient::AbilityController),
        );
        return Some(crate::compiler_object_set::untap_controlled_creatures(
            selector,
        ));
    }
    let AllOf(filters) = filter else { return None };
    match filters.as_slice() {
        [Type(CardType::Creature), Color(kind)] | [Color(kind), Type(CardType::Creature)]
            if tapped =>
        {
            Some(crate::compiler_tap::tap_creatures_of_color(color(kind)?))
        }
        _ => None,
    }
}

fn destroy_battlefield_set(filter: &ir::ObjectFilter, regeneration: bool) -> Option<Lowered> {
    use crate::compiler_destruction::{spell_all, spell_object_set};
    use ir::ObjectFilter::{Color, Subtype};
    if let ir::ObjectFilter::AllOf(filters) = filter {
        let ([ir::ObjectFilter::CardType(kind), qualifier]
        | [qualifier, ir::ObjectFilter::CardType(kind)]) = filters.as_slice()
        else {
            return None;
        };
        let ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(maximum),
                },
        } = qualifier
        else {
            return None;
        };
        let permanent_type = target_move::permanent_type(kind)?;
        return Some(spell_all(
            crate::PermanentSelector::CardTypesAtMostManaValue(
                vec![permanent_type],
                u32::try_from(*maximum).ok()?,
            ),
            regeneration,
        ));
    }
    if let Color(kind) = filter {
        return Some(spell_object_set(
            Some(color(kind)?),
            Vec::new(),
            regeneration,
            "spell.destroy_all_color",
        ));
    }
    if let Subtype(kind) = filter {
        if let Some(land) = super::mechanics::land_label(kind)
            .and_then(crate::compiler_clause_parts::basic_land_subtype)
        {
            return Some(spell_all(
                crate::PermanentSelector::BasicLandTypes(vec![land]),
                regeneration,
            ));
        }
        return Some(spell_object_set(
            None,
            vec![target_move::permanent_subtype(kind)?],
            regeneration,
            "spell.destroy_all_subtype",
        ));
    }
    Some(spell_all(
        crate::PermanentSelector::CardTypes(target_move::permanent_type_alternatives(filter)?),
        regeneration,
    ))
}

pub(super) fn creature_mass_damage(recipients: &ir::Recipients, amount: i64) -> Option<Lowered> {
    use ir::{PlayerSet, Recipients};
    let (objects, players) = match recipients {
        Recipients::Objects(objects) => (objects, false),
        Recipients::Union(parts) => match parts.as_slice() {
            [
                Recipients::Objects(objects),
                Recipients::Players(PlayerSet::All),
            ]
            | [
                Recipients::Players(PlayerSet::All),
                Recipients::Objects(objects),
            ] => (objects, true),
            _ => return None,
        },
        _ => return None,
    };
    if !matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    Some((
        spell_effects(
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::MassDamage {
                opponents_only: false,
                exclude_source: false,
                amount: NumberExpr::Constant(amount),
                permanent_types: vec![crate::PermanentType::Creature],
                required_subtypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                keyword: None,
                attacking: false,
                players,
            })],
            None,
        ),
        "spell.mass_damage",
        "damage.mass_numeric_selector",
    ))
}

pub(super) fn plain_player(target: &ir::TargetSpec) -> bool {
    matches!(target.kind, ir::TargetKind::Player)
        && matches!(target.filter, ir::ObjectFilter::Any)
        && matches!(target.players, Some(ir::PlayerSet::All))
}

pub(super) fn first_player(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        })
    )
}

pub(super) fn object_spell(target: &ir::TargetSpec, operation: &ir::Operation) -> Option<Lowered> {
    match operation {
        ir::Operation::Retarget {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            object:
                ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
            targets: ir::NewTargets::Must,
            suppress_triggers: None,
        } if target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
            && matches!(
                target.filter,
                ir::ObjectFilter::OnStack(ir::StackTrait::SingleTarget)
            ) =>
        {
            Some(crate::compiler_copy::redirect_single_target_spell())
        }
        ir::Operation::CopyOnStack {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            object:
                ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
            times: ir::Expr::Constant(1),
            targets: ir::NewTargets::May,
            exceptions,
            card: None,
        } if target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
            && matches!(&target.filter, ir::ObjectFilter::AnyOf(parts) if matches!(parts.as_slice(),
                [ir::ObjectFilter::CardType(CardType::Instant), ir::ObjectFilter::CardType(CardType::Sorcery)]))
            && matches!(exceptions.as_slice(), [ir::CopyException::Colors {
                mode: ir::ChangeMode::Set, colors: ir::CopyColors::Listed(colors),
            }] if matches!(colors.as_slice(), [ir::ManaColor::Red])) =>
        {
            Some(crate::compiler_copy::copy_instant_or_sorcery_in_red())
        }
        ir::Operation::CopyOnStack { .. } => super::stack_copy::spell(target, operation),
        ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controller_of)),
            action:
                ir::KeywordAction::Connive {
                    object:
                        ir::ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    amount,
                },
        } if matches!(
            controller_of.as_ref(),
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }
        ) && super::creature_permanent(target) =>
        {
            let count = match amount {
                None => 1,
                Some(ir::Expr::Constant(count @ 1..=3)) => *count,
                _ => return None,
            };
            Some(crate::compiler_connive::target_creature(count))
        }
        ir::Operation::SetTapped { objects, tapped }
            if first_target(objects)
                && target_domain(
                    target,
                    &ir::ObjectKind::Permanent,
                    ir::EventZone::Battlefield,
                ) =>
        {
            let predicate = match &target.filter {
                ir::ObjectFilter::Any
                | ir::ObjectFilter::CardType(_)
                | ir::ObjectFilter::AnyOf(_) => target_move::destruction_filter(&target.filter)?,
                _ => creature_filter(target)?,
            };
            Some(crate::compiler_tap_target::spell(predicate, *tapped))
        }
        ir::Operation::CreateRegenerationShields { objects }
            if first_target(objects)
                && target_domain(
                    target,
                    &ir::ObjectKind::Permanent,
                    ir::EventZone::Battlefield,
                ) =>
        {
            let predicate = match target.filter {
                ir::ObjectFilter::Any => TargetSpecPredicate::Permanent,
                ir::ObjectFilter::CardType(CardType::Creature) => creature_target(),
                _ => return None,
            };
            Some((
                spell_effects(
                    vec![one(predicate)],
                    vec![EffectSpec::Regenerate {
                        recipient: EffectRecipient::Target,
                        rider: None,
                    }],
                    None,
                ),
                "spell.regenerate_target",
                "replacement.regeneration",
            ))
        }
        _ => None,
    }
}

pub(super) fn counter_filter(
    filter: &ir::ObjectFilter,
) -> Option<(TargetSpecPredicate, &'static str)> {
    use ir::ObjectFilter;
    let predicate = match filter {
        ObjectFilter::Any => return Some((TargetSpecPredicate::Spell, "spell.counter_target")),
        ObjectFilter::Not(inner)
            if matches!(**inner, ObjectFilter::CardType(CardType::Creature)) =>
        {
            TargetSpecPredicate::SpellNoncreature
        }
        ObjectFilter::CardType(CardType::Instant) => {
            TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned()])
        }
        ObjectFilter::CardType(CardType::Sorcery) => {
            TargetSpecPredicate::SpellCardTypes(vec!["Sorcery".to_owned()])
        }
        ObjectFilter::AnyOf(alternatives) if alternatives.len() >= 2 => {
            let mut types = alternatives
                .iter()
                .map(spell_card_type)
                .collect::<Option<Vec<_>>>()?;
            types.sort_unstable();
            types.dedup();
            if types.len() != alternatives.len() {
                return None;
            }
            TargetSpecPredicate::SpellCardTypes(types.into_iter().map(str::to_owned).collect())
        }
        ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Equal,
                    value: ir::Expr::AnnouncedX,
                },
        } => {
            return Some((
                TargetSpecPredicate::ObjectNumericComparison(crate::TargetSpecNumericComparison {
                    role: crate::TargetSpecObjectRole::Spell,
                    required_types: Vec::new(),
                    value: crate::TargetSpecNumericValue::ManaValue,
                    comparison: crate::TargetSpecComparison::Equal,
                    operand: NumberExpr::Variable(crate::NumberVariable::ChosenX),
                }),
                "spell.counter_target",
            ));
        }
        ObjectFilter::CardType(kind) => {
            TargetSpecPredicate::SpellType(target_move::permanent_type(kind)?)
        }
        _ => return None,
    };
    Some((predicate, "spell.counter_target_card_type"))
}

fn spell_card_type(filter: &ir::ObjectFilter) -> Option<&'static str> {
    Some(match filter {
        ir::ObjectFilter::CardType(CardType::Artifact) => "Artifact",
        ir::ObjectFilter::CardType(CardType::Creature) => "Creature",
        ir::ObjectFilter::CardType(CardType::Enchantment) => "Enchantment",
        ir::ObjectFilter::CardType(CardType::Instant) => "Instant",
        ir::ObjectFilter::CardType(CardType::Sorcery) => "Sorcery",
        ir::ObjectFilter::CardType(CardType::Planeswalker) => "Planeswalker",
        _ => return None,
    })
}

pub(super) fn counter_target(
    target: &ir::TargetSpec,
) -> Option<(TargetSpecPredicate, &'static str)> {
    use ir::ObjectFilter::{AbilityOf, AllOf, OnStack};

    if target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack) {
        return counter_filter(&target.filter);
    }
    if !target_domain(target, &ir::ObjectKind::Ability, ir::EventZone::Stack) {
        return None;
    }
    let AllOf(filters) = &target.filter else {
        return None;
    };
    let ([OnStack(ir::StackTrait::Activated), AbilityOf(source)]
    | [AbilityOf(source), OnStack(ir::StackTrait::Activated)]) = filters.as_slice()
    else {
        return None;
    };
    Some((
        TargetSpecPredicate::ActivatedAbilityFromSourceTypes(vec![target_move::type_filter(
            source,
        )?]),
        "spell.counter_target_activated_ability",
    ))
}
