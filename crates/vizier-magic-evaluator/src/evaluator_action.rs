//! Core typed action evaluation.
#[path = "evaluator_attachment_choice.rs"]
mod attachment_choice;
#[path = "evaluator_action_attack_player.rs"]
mod attack_player;
#[path = "evaluator_action_copy.rs"]
mod copy;
use copy::{evaluate_copy, is_copy_action};
#[path = "evaluator_class.rs"]
mod class;
#[path = "evaluator_copy_base_stats.rs"]
mod copy_base_stats;
#[path = "evaluator_embalm.rs"]
mod embalm;
#[path = "evaluator_action_game.rs"]
mod game_action;
#[path = "evaluator_action_keyword_cast.rs"]
mod keyword_cast;
#[path = "evaluator_action_perpetual.rs"]
mod perpetual;
#[path = "evaluator_action_relocation.rs"]
pub(super) mod relocation;
#[path = "evaluator_action_target_relation.rs"]
mod target_relation;
#[path = "evaluator_action_win.rs"]
mod win;
use std::collections::BTreeMap;
use target_relation::{evaluate_target_relation, is_target_relation_action};

use crate::payloads::{DamageEffectRequest, DamageOutcome, SideOperand};
use crate::state::{EvaluatedProposal, ObjectReference, TargetRef};
use vizier_content_magic::ColorSet;
use vizier_rules::{
    ActionKind, ChosenSourceFilterKind, DurationKind, HandLibraryTransfer, MAXIMUM_BOUNDED_ITEMS,
    Register, ValueType,
};
use vizier_rules::{
    DamageChange, DamageSideForm, PreventedDamage, PreventionRider, ProtectedPlayers,
};

use super::{
    ChosenSourceFilter, CoreActionEffect, DestroySelection, EvaluationError, ProgramCapture,
    ProgramCaptureValue, ProgramEffect, RegisterFile, RuntimeValue, int_value, mana_kind,
    object_set_value, object_value, player_set_value, player_value, positive_mana_amount,
    region_value, require, subtype_value, target_set_value, target_value,
};
#[path = "evaluator_destruction_payment.rs"]
mod destruction_payment;
use destruction_payment::{
    evaluate_destruction_payment, evaluate_object_set_zone_change,
    evaluate_payment_protected_destruction,
};
#[path = "evaluator_action_amass.rs"]
mod amass;
#[path = "evaluator_action_any_player.rs"]
mod any_player;
#[path = "evaluator_action_attachment_counters.rs"]
mod attachment_counters;
#[path = "evaluator_action_attacking_copy.rs"]
pub mod attacking_copy;
#[path = "evaluator_action_attacking_tokens.rs"]
pub mod attacking_tokens;
#[path = "evaluator_action_awaken.rs"]
mod awaken;
#[path = "evaluator_action_backup.rs"]
pub mod backup;
#[path = "evaluator_action_blight.rs"]
pub mod blight;
#[path = "evaluator_action_card_flow.rs"]
mod card_flow;
#[path = "evaluator_action_chosen_subtype.rs"]
mod chosen_subtype;
#[path = "evaluator_action_combat_payment.rs"]
mod combat_payment;
#[path = "evaluator_action_continuous_capture.rs"]
pub(super) mod continuous_capture;
#[path = "evaluator_action_counter_move.rs"]
mod counter_move;
#[path = "evaluator_action_counter_payment.rs"]
mod counter_payment;
#[path = "evaluator_action_entry_counter_tokens.rs"]
mod entry_counter_tokens;
#[path = "evaluator_action_recruit.rs"]
mod recruit;
#[path = "evaluator_action_remove_all_counters.rs"]
mod remove_all_counters;
#[path = "evaluator_action_return_all_attached_auras.rs"]
mod return_all_attached_auras;

#[path = "evaluator_action_damage.rs"]
mod damage;
#[path = "evaluator_action_damage_router.rs"]
mod damage_router;
#[path = "evaluator_action_discover.rs"]
mod discover;
#[path = "evaluator_action_draw_choose.rs"]
mod draw_choose;
#[path = "evaluator_action_earthbend.rs"]
mod earthbend;
#[path = "evaluator_action_energy_cast.rs"]
mod energy_cast;
#[path = "evaluator_action_explore.rs"]
pub mod explore;
#[path = "evaluator_action_fight.rs"]
mod fight;
#[path = "evaluator_action_hand_discard.rs"]
mod hand_discard;
#[path = "evaluator_action_hideaway.rs"]
mod hideaway;
#[path = "evaluator_action_incubate.rs"]
pub mod incubate;
#[path = "evaluator_action_inspection.rs"]
mod inspection;
#[path = "evaluator_action_job_select.rs"]
mod job_select;
#[path = "evaluator_action_manifest.rs"]
pub mod manifest;
#[path = "evaluator_action_monstrosity.rs"]
mod monstrosity;
#[path = "evaluator_action_mutate.rs"]
mod mutate;
#[path = "evaluator_action_ninjutsu.rs"]
mod ninjutsu;
#[path = "evaluator_action_object.rs"]
mod object;
#[path = "evaluator_action_ownership.rs"]
mod ownership;
#[path = "evaluator_action_player.rs"]
pub mod player;
#[path = "evaluator_action_plot_router.rs"]
mod plot_router;
#[path = "evaluator_action_populate.rs"]
pub mod populate;
#[path = "evaluator_action_prevention.rs"]
mod prevention;
#[path = "evaluator_action_proliferate.rs"]
mod proliferate;
#[path = "evaluator_action_renown.rs"]
mod renown;
use object::evaluate_object_action;
#[path = "evaluator_action_resource.rs"]
mod resource;
use resource::evaluate_resource_action;
#[path = "evaluator_action_delayed_trigger.rs"]
mod delayed_trigger;
#[path = "evaluator_action_relocation_tap.rs"]
mod relocation_tap;
#[path = "evaluator_action_spell_copies.rs"]
mod spell_copies;
#[path = "evaluator_action_token_creation.rs"]
pub mod token_creation;
include!("evaluator_action_clash.rs");
include!("evaluator_action_voting.rs");
use resource_payment::venture;
include!("evaluator_action_random.rs");
#[path = "evaluator_action_players_selection.rs"]
mod players_selection;
#[path = "evaluator_action_simultaneous_sacrifice.rs"]
mod simultaneous_sacrifice;
/// The most turns that one instruction puts on the turn stack.
const MAXIMUM_EXTRA_TURNS: u16 = 1_024;

fn bounded_player_draws(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::BoundedPlayerDraws;
    let [controller, maximum, others, life] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let count = |register: &Register| {
        let value = int_value(registers, register.index)?;
        u16::try_from(value).map_err(|_| EvaluationError::UnsupportedAction(kind))
    };
    let terms = vizier_content_magic::bounded_player_draws::Terms {
        maximum: count(maximum)?,
        other_players_only: bool_value(registers, others.index)?,
        life_per_undrawn_card: count(life)?,
    };
    if !terms.valid() {
        return Err(EvaluationError::UnsupportedAction(kind));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::BoundedPlayerDraws(crate::state::BoundedDrawBatch {
            controller: player_value(registers, controller.index)?,
            terms,
            progress: crate::state::BoundedDrawProgress::default(),
        }),
    ));
    Ok(())
}

/// The actions that another reader of the program carries out: the spell
/// finisher reads the exit (rule 608.2n), and the entry and face-up collectors
/// read the number and act themselves (rules 614.1c and 614.1e).
fn read_from_the_program(kind: ActionKind) -> bool {
    kind.is_resolving_spell_exit()
        || matches!(
            kind,
            ActionKind::PutEntryCounters
                | ActionKind::PutTurnedFaceUpCounters
                | ActionKind::AttachAsTurnedFaceUp
        )
}

fn is_perpetual_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::PerpetualPowerToughness
            | ActionKind::PerpetualKeyword
            | ActionKind::PerpetualCost
            | ActionKind::PerpetualAnyMana
            | ActionKind::PerpetualCharacteristic
            | ActionKind::PerpetualSubtype
            | ActionKind::PerpetualAbility
    )
}

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &std::collections::BTreeSet<u16>,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if read_from_the_program(kind) {
        return Ok(());
    }
    if kind == ActionKind::RecordSourceDirection {
        let [answer] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        let direction =
            vizier_content_magic::SeatDirection::from_option(int_value(registers, answer.index)?)
                .ok_or(EvaluationError::UnsupportedAction(kind))?;
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::RecordSourceDirection(direction),
        ));
        return Ok(());
    }
    if kind == ActionKind::ConductBidding {
        let [player, fixed] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        let request = crate::state::BiddingInstruction {
            controller: player_value(registers, player.index)?,
            fixed_zero: bool_value(registers, fixed.index)?,
            turns: Vec::new(),
        };
        effects.push(ProgramEffect::CoreAction(CoreActionEffect::Bidding(
            Box::new(request),
        )));
        return Ok(());
    }
    if kind == ActionKind::BoundedPlayerDraws {
        return bounded_player_draws(inputs, registers, effects);
    }
    if kind == ActionKind::PlayersObjectSelection {
        return players_selection::evaluate(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::SimultaneousSacrifice {
        return simultaneous_sacrifice::evaluate(inputs, registers, item_bound, effects);
    }
    if is_perpetual_action(kind) {
        return perpetual::evaluate(kind, inputs, registers, effects);
    }
    if matches!(
        kind,
        ActionKind::ConjureCards | ActionKind::DoubleTeam | ActionKind::ConjureDuplicate
    ) {
        return evaluate_conjure(kind, inputs, registers, effects);
    }
    if matches!(
        kind,
        ActionKind::RingTemptation | ActionKind::EmblemCreation
    ) {
        return evaluate_player_mark(kind, inputs, registers, effects);
    }
    if kind == ActionKind::Airbend {
        return airbend(inputs, registers, effects);
    }
    if kind == ActionKind::CreateTokensByChosenSubtype {
        return chosen_subtype::evaluate(inputs, registers, effects);
    }
    if kind == ActionKind::CreateTokensWithEntryCounters {
        return entry_counter_tokens::evaluate(inputs, registers, effects);
    }
    if kind == ActionKind::CreateTokenWithAttachmentCounters {
        return attachment_counters::evaluate(inputs, registers, effects);
    }
    if let Some(result) = attacking_copy::evaluate(kind, inputs, registers, effects) {
        return result;
    }
    if kind == ActionKind::ReturnCraftedSource {
        let [source] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::ReturnCraftedSource {
                source: object_value(registers, source.index)?.clone(),
            },
        ));
        return Ok(());
    }
    if kind == ActionKind::ConditionalEntry {
        return relocation::conditional_entry(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::MoveResolvingSpell {
        return relocation::move_resolving_spell(inputs, registers, effects);
    }
    if let Some(result) = relocation::attached(kind, inputs, registers, item_bound, effects) {
        return result;
    }
    if kind == ActionKind::ReturnCardTransformed {
        return relocation::transformed(inputs, registers, effects);
    }
    if kind == ActionKind::JobSelect {
        return job_select::evaluate(inputs, registers, effects);
    }
    if kind == ActionKind::Backup {
        return backup::evaluate(inputs, registers, effects);
    }
    if let Some(result) = player::evaluate(kind, inputs, registers, effects) {
        return result;
    }
    if is_prevention_action(kind) {
        return evaluate_prevention(kind, inputs, registers, captures, effects);
    }
    if is_public_decision_action(kind) {
        return evaluate_public_decision(kind, inputs, registers, effects);
    }
    if is_copy_action(kind) {
        return evaluate_copy(kind, inputs, registers, item_bound, effects);
    }
    if let Some(result) = evaluate_object_action(kind, inputs, registers, effects) {
        return result;
    }
    if let Some(result) = plot_router::evaluate(kind, inputs, registers, item_bound, effects) {
        return result;
    }
    if let Some(result) = evaluate_resumable_action(kind, inputs, registers, item_bound, effects) {
        return result;
    }
    evaluate_later_action(
        kind,
        inputs,
        registers,
        captures,
        invalid_captures,
        item_bound,
        effects,
    )
}

/// The actions after the resumable ones, down to the basic actions.
fn evaluate_later_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &std::collections::BTreeSet<u16>,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::CreateDyingCreatureExileReplacement {
        return evaluate_dying_creature_exile(inputs, registers, effects);
    }
    if kind == ActionKind::CreateDepartureExileReplacement {
        return evaluate_departure_exile(inputs, registers, effects);
    }
    if kind == ActionKind::MayDrawCards {
        return evaluate_optional_draw(inputs, registers, effects);
    }
    if is_ordered_resolution_action(kind) {
        return evaluate_ordered_resolution_action(kind, inputs, registers, effects);
    }
    if is_combat_assignment_action(kind) {
        return evaluate_combat_assignment(kind, inputs, registers, effects);
    }
    if is_target_relation_action(kind) {
        return evaluate_target_relation(kind, inputs, registers, effects);
    }
    if super::target_state::is_action(kind) {
        return super::target_state::evaluate(kind, inputs, registers, effects, item_bound);
    }
    if kind == ActionKind::CounterTargetUnlessControllerPays {
        return counter_payment::evaluate(inputs, registers, effects);
    }
    if kind == ActionKind::DealTargetDamageUnpreventableIfCreature {
        return damage::evaluate_unpreventable_creature_damage(inputs, registers, effects);
    }
    if kind == ActionKind::DamageEachPlayerUnlessPlayerPays {
        return damage::evaluate_each_player_damage_payment(inputs, registers, effects);
    }
    if matches!(
        kind,
        ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage
            | ActionKind::BatchOptionalSacrificeOrDamage
    ) {
        return any_player::evaluate(kind, inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::CreateLifePaidManaPermission {
        return evaluate_life_paid_mana_permission(inputs, registers, effects);
    }
    if kind == ActionKind::SetObjectTappedIfDamageDealtToTarget {
        return evaluate_damage_result_tap(inputs, registers, effects);
    }
    if kind == ActionKind::BindReanimatedAura {
        let [ability, controller, tapped] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::BindReanimatedAura {
                ability: ability_value(registers, ability.index)?,
                controller: player_value(registers, controller.index)?,
                tapped: bool_value(registers, tapped.index)?,
            },
        ));
        return Ok(());
    }
    if kind == ActionKind::CombatTargetPaymentChoice {
        return combat_payment::evaluate(inputs, registers, item_bound, effects);
    }
    if is_effect_action(kind) {
        return evaluate_effect_action(
            kind,
            inputs,
            registers,
            captures,
            invalid_captures,
            item_bound,
            effects,
        );
    }
    if let Some(result) = evaluate_special_action(kind, inputs, registers, item_bound, effects) {
        return result;
    }
    if is_region_action(kind) {
        return evaluate_region_action(kind, inputs, registers, item_bound, effects);
    }
    if matches!(
        kind,
        ActionKind::TransferCounters
            | ActionKind::TransferChosenCounters
            | ActionKind::RemoveChosenCounters
            | ActionKind::MoveChosenCounters
            | ActionKind::RemoveChosenCountersOfKind
            | ActionKind::MoveChosenCountersOfKind
            | ActionKind::DistributeMovedCounters
    ) {
        return counter_move::evaluate(kind, inputs, registers, effects);
    }
    if kind == ActionKind::AdjustExistingCounters {
        return counter_move::adjust_existing(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::DistributeCopiedCounterKinds {
        return counter_move::copied_kinds(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::DistributeCountersAtResolution {
        return counter_move::distribute(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::GiveAnotherOfEachCounter {
        return counter_move::another_of_each(inputs, registers, effects);
    }
    if kind == ActionKind::DuplicateDepartedCounters {
        return counter_move::duplicate_departed(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::RemoveAllCountersFromObject {
        return remove_all_counters::evaluate(inputs, registers, effects);
    }
    if kind == ActionKind::AuraReturn {
        return return_all_attached_auras::evaluate(inputs, registers, effects);
    }
    if kind == ActionKind::DistributeCounters {
        return evaluate_distribute_counters(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::PayOrTakeDamageForDestroyedObjects {
        return evaluate_destruction_payment(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::DestructionPayment {
        return evaluate_payment_protected_destruction(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::ObjectSetZoneChange {
        return evaluate_object_set_zone_change(inputs, registers, item_bound, effects);
    }
    if let Some(result) = damage_router::evaluate(kind, inputs, registers, item_bound, effects) {
        return result;
    }
    if matches!(
        kind,
        ActionKind::AddResource
            | ActionKind::ProducePhaseMana
            | ActionKind::AddValidatedResource
            | ActionKind::ProduceColoredMana
    ) {
        return evaluate_resource_action(kind, inputs, registers, effects);
    }
    evaluate_basic_action(kind, inputs, registers, item_bound, effects)
}

fn airbend(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Airbend));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Airbend {
        target: target_value(registers, target.index)?.clone(),
    }));
    Ok(())
}

/// The conjure actions make new cards outside the game's deck lists.
fn evaluate_conjure(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::ConjureCards {
        let [player, count, zone] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        let count = int_value(registers, count.index)?.max(0);
        let count = u16::try_from(count)
            .ok()
            .filter(|count| *count <= MAXIMUM_BOUNDED_ITEMS)
            .ok_or(EvaluationError::UnsupportedAction(kind))?;
        let (zone, which) =
            vizier_rules::ConjureZone::from_operand(int_value(registers, zone.index)?)
                .ok_or(EvaluationError::UnsupportedAction(kind))?;
        effects.push(ProgramEffect::CoreAction(CoreActionEffect::ConjureCards {
            player: player_value(registers, player.index)?,
            count,
            zone,
            which,
        }));
        return Ok(());
    }
    if kind == ActionKind::DoubleTeam {
        let [] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::CoreAction(CoreActionEffect::DoubleTeam));
        return Ok(());
    }
    let [player, objects, count, zone] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let count = u16::try_from(int_value(registers, count.index)?.max(0))
        .map_err(|_| EvaluationError::UnsupportedAction(kind))?;
    let zone = vizier_rules::ConjureZone::from_tag(int_value(registers, zone.index)?)
        .ok_or(EvaluationError::UnsupportedAction(kind))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ConjureDuplicate {
            player: player_value(registers, player.index)?,
            objects: object_set_value(registers, objects.index)?.to_vec(),
            count,
            zone,
        },
    ));
    Ok(())
}

/// The Ring tempts a player, or a player gets an emblem.
fn evaluate_player_mark(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::RingTemptation {
        let [player, chosen] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        let chosen = object_set_value(registers, chosen.index)?;
        if chosen.len() > 1 {
            return Err(EvaluationError::UnsupportedAction(kind));
        }
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::RingTemptation {
                player: player_value(registers, player.index)?,
                bearer: chosen.first().cloned(),
            },
        ));
        return Ok(());
    }
    let [player, ability] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::EmblemCreation {
            player: player_value(registers, player.index)?,
            ability: super::ability_value(registers, ability.index)?,
        },
    ));
    Ok(())
}

fn evaluate_basic_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ActionKind::DiscardRandom, [player, count]) => {
            push_random_discard_effect(registers, effects, *player, *count)
        }
        (ActionKind::DiscardChosen, [player, chooser]) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::DiscardChosen {
                player: player_value(registers, player.index)?,
                chooser: player_value(registers, chooser.index)?,
            }));
            Ok(())
        }
        (ActionKind::DrawRevealDiscardUnlessCardTypes, [player, allowed_types]) => {
            evaluate_draw_reveal_discard(registers, effects, *player, *allowed_types)
        }
        (ActionKind::MoveHandsToLibraries, [players, mode, scope @ ..]) if scope.len() <= 1 => {
            let mode = HandLibraryTransfer::from_operand(int_value(registers, mode.index)?)
                .ok_or(EvaluationError::UnsupportedAction(kind))?;
            let mut players = player_set_value(registers, players.index)?.to_vec();
            if let [controller] = scope {
                if mode != HandLibraryTransfer::HandWithRestock {
                    return Err(EvaluationError::UnsupportedAction(kind));
                }
                let controller = player_value(registers, controller.index)?;
                players.retain(|player| *player == controller);
            }
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::MoveHandsToLibraries {
                    players,
                    mode,
                    maximum: item_bound,
                },
            ));
            Ok(())
        }
        (ActionKind::TapTargetForManaValue, [target, player, kind]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::TapTargetForManaValue {
                    target: target_value(registers, target.index)?.clone(),
                    player: player_value(registers, player.index)?,
                    kind: mana_kind(int_value(registers, kind.index)?)?,
                },
            ));
            Ok(())
        }
        (ActionKind::SweepStackObjects, [objects, counter]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::SweepStackObjects {
                    objects: object_set_value(registers, objects.index)?.to_vec(),
                    counter: bool_value(registers, counter.index)?,
                },
            ));
            Ok(())
        }
        (ActionKind::CounterStackObject, [target]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::CounterStackObject {
                    target: target_value(registers, target.index)?.clone(),
                    destination: None,
                },
            ));
            Ok(())
        }
        (ActionKind::CounterStackObjectTo, [target, destination]) => {
            let destination = vizier_rules::CounterDestination::from_operand(int_value(
                registers,
                destination.index,
            )?)
            .ok_or(EvaluationError::UnsupportedAction(kind))?;
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::CounterStackObject {
                    target: target_value(registers, target.index)?.clone(),
                    destination: Some(destination),
                },
            ));
            Ok(())
        }
        (ActionKind::DestroyObject, [target, regeneration_allowed]) => {
            effects.push(ProgramEffect::Destroy {
                selection: DestroySelection::Target(target_value(registers, target.index)?.clone()),
                regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
            });
            Ok(())
        }
        (ActionKind::DestroyObjects, [objects, regeneration_allowed]) => {
            let objects = object_set_value(registers, objects.index)?;
            if objects.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum: item_bound,
                });
            }
            effects.push(ProgramEffect::Destroy {
                selection: DestroySelection::Objects(objects.to_vec()),
                regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
            });
            Ok(())
        }
        (ActionKind::RememberPlayer, [player]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::RememberPlayer {
                    player: player_value(registers, player.index)?,
                },
            ));
            Ok(())
        }
        (ActionKind::RegenerateObject, [target]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::RegenerateObject {
                    target: target_value(registers, target.index)?.clone(),
                },
            ));
            Ok(())
        }
        (ActionKind::GrantExtraTurn, [player]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::GrantExtraTurn {
                    player: player_value(registers, player.index)?,
                },
            ));
            Ok(())
        }
        (ActionKind::GrantExtraTurns, [player, count]) => {
            // Each turn is a separate entry on the turn stack (rule 500.7).
            let count = int_value(registers, count.index)?.max(0);
            if count > i64::from(MAXIMUM_EXTRA_TURNS) {
                return Err(EvaluationError::InvalidActionCount(count));
            }
            let player = player_value(registers, player.index)?;
            effects.extend(
                (0..count).map(|_| {
                    ProgramEffect::CoreAction(CoreActionEffect::GrantExtraTurn { player })
                }),
            );
            Ok(())
        }
        (ActionKind::GrantExtraTurnAfterNext, [player]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::GrantExtraTurnAfterNext {
                    player: player_value(registers, player.index)?,
                },
            ));
            Ok(())
        }
        (
            kind @ (ActionKind::ControlPlayerNextTurn | ActionKind::ControlPlayerNextCombat),
            [controller, player],
        ) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::ControlPlayer {
                controller: player_value(registers, controller.index)?,
                player: player_value(registers, player.index)?,
                span: if kind == ActionKind::ControlPlayerNextCombat {
                    crate::state::ControlSpan::NextCombat
                } else {
                    crate::state::ControlSpan::NextTurn
                },
            }));
            Ok(())
        }
        (ActionKind::LoseGame, [player]) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::LoseGame {
                player: player_value(registers, player.index)?,
            }));
            Ok(())
        }
        (ActionKind::WinIfArtifactNameGroupAtLeast, inputs) => {
            win::evaluate(inputs, registers, effects)
        }
        (ActionKind::WinGame, [player]) => game_action::win(*player, registers, effects),
        (ActionKind::EndCombatPhase, []) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::EndCombatPhase));
            Ok(())
        }
        (ActionKind::PhaseInCreatures, []) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::PhaseInCreatures,
            ));
            Ok(())
        }
        (ActionKind::EndTheTurn, []) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::EndTheTurn));
            Ok(())
        }
        (ActionKind::ExchangeControl, [objects]) => {
            game_action::exchange_control(*objects, registers, effects)
        }
        (ActionKind::PassControl, [objects, players]) => {
            game_action::pass_control([*objects, *players], registers, effects)
        }
        (ActionKind::SkipTurnPart, [player, part, count]) => {
            game_action::skip([*player, *part, *count], registers, effects)
        }
        (ActionKind::AddTurnPhases, [phases, count]) => {
            game_action::add_phases([*phases, *count], registers, effects)
        }
        (ActionKind::Exploit, [target]) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::Exploit {
                target: target_value(registers, target.index)?.clone(),
            }));
            Ok(())
        }
        (ActionKind::SacrificeObject, [target]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::SacrificeObject {
                    target: target_value(registers, target.index)?.clone(),
                },
            ));
            Ok(())
        }
        (kind, _) => Err(EvaluationError::UnsupportedAction(kind)),
    }
}

/// The delayed trigger follows exactly the created tokens. Other captures of
/// the resolution, such as those of a continuous effect, do not travel.
fn created_captures(objects: &[ObjectReference]) -> Result<Vec<ProgramCapture>, EvaluationError> {
    let maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
    if objects.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            maximum,
            actual: objects.len(),
        });
    }
    Ok((0_u16..)
        .zip(objects)
        .map(|(tag, object)| ProgramCapture {
            tag,
            value: ProgramCaptureValue::Object(object.clone()),
        })
        .collect())
}

fn evaluate_sacrificed_creatures_power_damage_and_exile(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, creatures, source] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::DealSacrificedPowerDamageAndExile,
        ));
    };
    let creatures = object_set_value(registers, creatures.index)?;
    if creatures.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: creatures.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::DealSacrificedCreaturesPowerDamageAndExile {
        target: target_value(registers, target.index)?.clone(),
        creatures: creatures.to_vec(),
        source: object_value(registers, source.index)?.clone(),
    });
    Ok(())
}

fn evaluate_draw_reveal_discard(
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
    player: Register,
    allowed_types: Register,
) -> Result<(), EvaluationError> {
    let value = int_value(registers, allowed_types.index)?;
    let mask = u8::try_from(value).map_err(|_| EvaluationError::InvalidActionCount(value))?;
    venture::evaluate_disposition(
        player_value(registers, player.index)?,
        1,
        vizier_rules::RevealedDrawDisposition::DiscardUnlessCardTypes(mask),
        effects,
    )
}

/// Announces each still-legal target's share of a divided counter total.
fn evaluate_distribute_counters(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [targets, counter_kind, total, target_group] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::DistributeCounters,
        ));
    };
    let targets = target_set_value(registers, targets.index)?;
    if targets.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: targets.len(),
            maximum: item_bound,
        });
    }
    let counter_kind = int_value(registers, counter_kind.index)?;
    let total = int_value(registers, total.index)?;
    if total < 0 && !vizier_content_magic::counted_division(total) {
        return Err(EvaluationError::InvalidActionCount(total));
    }
    let group_value = int_value(registers, target_group.index)?;
    let target_group = u32::try_from(group_value)
        .ok()
        .filter(|value| *value != 0)
        .ok_or(EvaluationError::InvalidActionCount(group_value))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DistributeCounters {
            targets: targets.to_vec(),
            counter_kind,
            total,
            target_group,
        },
    ));
    Ok(())
}

include!("evaluator_action_region.rs");

fn evaluate_object_integer_choice(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, chosen, slot, minimum, maximum, optional] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ChooseObjectInteger,
        ));
    };
    let chosen = int_value(registers, chosen.index)?;
    let minimum = int_value(registers, minimum.index)?;
    let maximum = int_value(registers, maximum.index)?;
    let slot_value = int_value(registers, slot.index)?;
    let slot =
        u16::try_from(slot_value).map_err(|_| EvaluationError::InvalidActionCount(slot_value))?;
    let _optional = bool_value(registers, optional.index)?;
    if minimum > maximum || chosen < minimum || chosen > maximum {
        return Err(EvaluationError::InvalidActionCount(chosen));
    }
    effects.push(ProgramEffect::SetStoredInteger {
        target: target_value(registers, target.index)?.clone(),
        slot,
        value: chosen,
    });
    Ok(())
}

fn evaluate_special_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    match (kind, inputs) {
        (ActionKind::Populate, _) => Some(populate::evaluate(inputs, registers, effects)),
        (ActionKind::Proliferate, _) => Some(proliferate::evaluate(inputs, registers, effects)),
        (ActionKind::ResolveRandomBinaryOutcome, [ability, repeating]) => {
            Some(ability_value(registers, ability.index).and_then(|ability| {
                let repeating_life_stakes = bool_value(registers, repeating.index)?;
                effects.push(ProgramEffect::ResolveRandomBinaryOutcome {
                    ability,
                    repeating_life_stakes,
                });
                Ok(())
            }))
        }
        (
            kind @ (ActionKind::FlipCoins | ActionKind::FlipCalledCoins),
            [player, count, calls @ ..],
        ) => {
            Some((|| {
                // The flipper does not change the draws.
                let player = player_value(registers, player.index)?;
                let count = int_value(registers, count.index)?;
                let count = u16::try_from(count)
                    .ok()
                    .filter(|count| *count <= item_bound)
                    .ok_or(EvaluationError::InvalidActionCount(count))?;
                let caller = (kind == ActionKind::FlipCalledCoins).then_some(player);
                // A called flip has one call for each coin, and no other
                // flip has one.
                let expected = if caller.is_some() {
                    usize::from(count)
                } else {
                    0
                };
                if calls.len() != expected {
                    return Err(EvaluationError::InvalidActionCount(i64::from(count)));
                }
                let calls = calls
                    .iter()
                    .map(|call| bool_value(registers, call.index))
                    .collect::<Result<_, _>>()?;
                effects.push(ProgramEffect::FlipCoins {
                    count,
                    caller,
                    calls,
                    until_loss: false,
                });
                Ok(())
            })())
        }
        (ActionKind::FlipUntilLoss, [player]) => Some((|| {
            effects.push(ProgramEffect::FlipCoins {
                count: item_bound,
                caller: Some(player_value(registers, player.index)?),
                calls: Vec::new(),
                until_loss: true,
            });
            Ok(())
        })()),
        (ActionKind::RollDice, [player, sides, dice]) => Some((|| {
            let player = player_value(registers, player.index)?;
            let sides = int_value(registers, sides.index)?;
            let sides = u32::try_from(sides)
                .ok()
                .filter(|sides| *sides > 0)
                .ok_or(EvaluationError::InvalidActionCount(sides))?;
            let dice = int_value(registers, dice.index)?;
            let dice = u16::try_from(dice)
                .ok()
                .filter(|dice| *dice <= item_bound)
                .ok_or(EvaluationError::InvalidActionCount(dice))?;
            effects.push(ProgramEffect::RollDice {
                player,
                sides,
                dice,
            });
            Ok(())
        })()),
        (ActionKind::RollKeepHighest, [player, sides, dice]) => Some((|| {
            let player = player_value(registers, player.index)?;
            let sides = int_value(registers, sides.index)?;
            let sides = u32::try_from(sides)
                .ok()
                .filter(|sides| *sides > 0)
                .ok_or(EvaluationError::InvalidActionCount(sides))?;
            let dice = int_value(registers, dice.index)?;
            let dice = u16::try_from(dice)
                .ok()
                .filter(|dice| *dice <= item_bound)
                .ok_or(EvaluationError::InvalidActionCount(dice))?;
            effects.push(ProgramEffect::RollDie {
                player,
                sides,
                dice,
            });
            Ok(())
        })()),
        (ActionKind::RollDie, [player, sides]) => Some((|| {
            // Only the sides decide the draw. The roll records the roller.
            let player = player_value(registers, player.index)?;
            let sides = int_value(registers, sides.index)?;
            let sides = u32::try_from(sides)
                .ok()
                .filter(|sides| *sides > 0)
                .ok_or(EvaluationError::InvalidActionCount(sides))?;
            effects.push(ProgramEffect::RollDie {
                player,
                sides,
                dice: 1,
            });
            Ok(())
        })()),
        (ActionKind::SampleUncalledCoinsPerObject, [objects, regeneration]) => Some((|| {
            let objects = object_set_value(registers, objects.index)?;
            if objects.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum: item_bound,
                });
            }
            effects.push(ProgramEffect::SampleUncalledCoinsPerObject {
                objects: objects.to_vec(),
                regeneration_allowed: bool_value(registers, regeneration.index)?,
            });
            Ok(())
        })()),
        (ActionKind::OfferCraftedCreatureAttacking, [chooser]) => Some((|| {
            if item_bound != MAXIMUM_BOUNDED_ITEMS {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            let player = player_value(registers, chooser.index)?;
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::OfferCraftedCreatureAttacking { player },
            ));
            Ok(())
        })()),
        (ActionKind::MillAllThenReturnEvenCreature, [chooser, amount]) => Some((|| {
            let player = player_value(registers, chooser.index)?;
            let raw = int_value(registers, amount.index)?;
            let count = u16::try_from(raw)
                .ok()
                .filter(|count| *count != 0 && *count <= item_bound)
                .ok_or(EvaluationError::InvalidActionCount(raw))?;
            if item_bound != MAXIMUM_BOUNDED_ITEMS {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::MillAllThenReturnEvenCreature { player, count },
            ));
            Ok(())
        })()),
        (ActionKind::MillUntilAndReanimate, [target, amount]) => Some((|| {
            let TargetRef::Player(player) = target_value(registers, target.index)? else {
                return Err(EvaluationError::UnsupportedAction(kind));
            };
            let maximum_arrivals = int_value(registers, amount.index)?;
            if maximum_arrivals <= 0 {
                return Err(EvaluationError::InvalidActionCount(maximum_arrivals));
            }
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::MillUntilAndReanimate {
                    player: *player,
                    maximum_arrivals,
                },
            ));
            Ok(())
        })()),
        (ActionKind::ExchangeLifeTotals, [left, right, limit]) => Some((|| {
            let players = [
                player_value(registers, left.index)?,
                player_value(registers, right.index)?,
            ];
            let maximum_difference = match int_value(registers, limit.index)? {
                -1 => None,
                bound => Some(
                    u64::try_from(bound).map_err(|_| EvaluationError::InvalidActionCount(bound))?,
                ),
            };
            effects.push(ProgramEffect::ExchangeLifeTotals {
                players,
                maximum_difference,
            });
            Ok(())
        })()),
        (ActionKind::RequireSourceAttackAtRandomOpponent, []) => {
            effects.push(ProgramEffect::RequireSourceAttackAtRandomOpponent {
                maximum_players: item_bound,
            });
            Some(Ok(()))
        }
        (ActionKind::PlaceRandomMissingCounter, [recipient, whitelist]) => Some((|| {
            use vizier_rules::RandomMissingCounterKinds;

            if item_bound != RandomMissingCounterKinds::MAXIMUM_LEN {
                return Err(EvaluationError::InvalidActionCount(i64::from(item_bound)));
            }
            let operand = int_value(registers, whitelist.index)?;
            let kinds = RandomMissingCounterKinds::decode(operand)
                .ok_or(EvaluationError::InvalidActionCount(operand))?;
            effects.push(ProgramEffect::PlaceRandomMissingCounter {
                recipient: object_value(registers, recipient.index)?.clone(),
                kinds,
            });
            Ok(())
        })()),
        (ActionKind::CoinFlipTargetSacrifice, inputs) => {
            eval_random_target_sacrifice(inputs, registers, effects)
        }
        (ActionKind::RepeatCoinFlipDamage, [controller, opponent]) => Some(
            player_value(registers, controller.index).and_then(|controller| {
                target_value(registers, opponent.index).map(|opponent| {
                    effects.push(ProgramEffect::RepeatCoinFlipDamage {
                        controller,
                        opponent: opponent.clone(),
                    });
                })
            }),
        ),
        (ActionKind::ChangeCombatMembership, [change, objects]) => Some(
            object_set_value(registers, objects.index).and_then(|objects| {
                if objects.len() > usize::from(item_bound) {
                    return Err(EvaluationError::SelectionBoundExceeded {
                        actual: objects.len(),
                        maximum: item_bound,
                    });
                }
                let RuntimeValue::CombatMembership(change) =
                    require(registers, change.index, ValueType::CombatMembership)?
                else {
                    unreachable!("validated combat-membership operand");
                };
                effects.push(ProgramEffect::ChangeCombatMembership {
                    kind: *change,
                    objects: objects.to_vec(),
                });
                Ok(())
            }),
        ),
        (ActionKind::ChooseObjectInteger, _) => {
            Some(evaluate_object_integer_choice(inputs, registers, effects))
        }
        _ => None,
    }
}

const fn is_effect_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::CreateContinuousEffect
            | ActionKind::AttachmentContinuousEffect
            | ActionKind::AttachmentTapState
            | ActionKind::RelocateObject
            | ActionKind::PlaceTargetAtLibraryBottom
            | ActionKind::PlaceTargetInLibraryFromTop
            | ActionKind::Unearth
            | ActionKind::CounteredObjectRelocation
            | ActionKind::CreateReplacementEffect
            | ActionKind::ReplaceNextGameLoss
            | ActionKind::RestrictObjectUntap
            | ActionKind::ScheduleProgram
            | ActionKind::ProgramForObjectControllerSchedule
            | ActionKind::ScheduleCancellableProgram
            | ActionKind::CreateDelayedTriggeredAbility
            | ActionKind::ArmDelayedTriggerAfterTargetDestruction
            | ActionKind::RequireAttackAtPlayer
            | ActionKind::CreateRuleEffect
            | ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient
            | ActionKind::MarkLandWithCounteredBasicLandType
            | ActionKind::CreateMarkedLandCounterCleanup
            | ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount
            | ActionKind::DamageControllerWhenSourceDestroyed
    )
}

const fn is_ordered_resolution_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::PartitionDefendersAndRestrictBlocks
            | ActionKind::CreateRandomPileBlockDeclarationReplacement
            | ActionKind::ControlPlayerToPlayChosenHandCard
            | ActionKind::ForbidDamagePreventionThisTurn
            | ActionKind::ForbidOwnDamagePrevention
    )
}

fn evaluate_ordered_resolution_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ActionKind::PartitionDefendersAndRestrictBlocks, [attacker_controller]) => {
            let _ = player_value(registers, attacker_controller.index)?;
            effects.push(ProgramEffect::PartitionDefendersAndRestrictBlocks);
        }
        (ActionKind::CreateRandomPileBlockDeclarationReplacement, [controller]) => {
            effects.push(ProgramEffect::ReplaceBlockDeclarationWithRandomPiles {
                controller: player_value(registers, controller.index)?,
            });
        }
        (ActionKind::ForbidDamagePreventionThisTurn, [controller]) => {
            let _ = player_value(registers, controller.index)?;
            effects.push(ProgramEffect::ForbidDamagePrevention { own_damage: false });
        }
        (ActionKind::ForbidOwnDamagePrevention, [controller]) => {
            let _ = player_value(registers, controller.index)?;
            effects.push(ProgramEffect::ForbidDamagePrevention { own_damage: true });
        }
        (ActionKind::ControlPlayerToPlayChosenHandCard, [player]) => {
            effects.push(ProgramEffect::ControlPlayerToPlayChosenHandCard {
                player: player_value(registers, player.index)?,
            });
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}

fn evaluate_resource_equalization(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [players] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::EqualizeLandHandCreatureCounts,
        ));
    };
    let players = player_set_value(registers, players.index)?;
    if players.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: players.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::EqualizeLandHandCreatureCounts {
        players: players.to_vec(),
        maximum: item_bound,
    });
    Ok(())
}

fn evaluate_optional_face_down_creature_cast(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::MayCastCreatureCardFaceDown,
        ));
    };
    effects.push(ProgramEffect::MayCastCreatureCardFaceDown {
        player: player_value(registers, player.index)?,
        maximum: item_bound,
    });
    Ok(())
}

fn evaluate_turn_source_face_up(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TurnSourceFaceUp {
            plus_one_counter: kind == ActionKind::TurnSourceFaceUpWithPlusOneCounter,
            target: target_value(registers, target.index)?.clone(),
        },
    ));
    Ok(())
}

fn evaluate_resumable_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    match kind {
        ActionKind::Clash => Some(evaluate_clash(inputs, registers, effects)),
        ActionKind::ConductVote => Some(evaluate_vote(inputs, registers, effects)),
        ActionKind::ObjectSelection | ActionKind::BindLibrarySelection => Some(
            evaluate_object_selection(kind, inputs, registers, item_bound, effects),
        ),
        ActionKind::BatchSacrifice => Some(evaluate_sacrifice_set(inputs, registers, effects)),
        ActionKind::RevealedDraw => Some(venture::evaluate_draw_cast(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::PayResourceOrLoseLife => Some(resource_payment::evaluate(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::VentureIntoDungeon | ActionKind::VentureIntoUndercity => {
            Some(venture::evaluate(kind, inputs, registers, effects))
        }
        ActionKind::Explore => Some(explore::evaluate(inputs, registers, effects)),
        ActionKind::Recruit => Some(recruit::evaluate(inputs, registers, effects)),
        ActionKind::Connive => Some(card_flow::evaluate_connive(inputs, registers, effects)),
        ActionKind::SubsetPhaseOut => Some(card_flow::evaluate_may_phase_out_targets(
            inputs, registers, effects,
        )),
        ActionKind::PhaseOutObjects => Some(card_flow::evaluate_phase_out_objects(
            inputs, registers, effects,
        )),
        ActionKind::PhaseInObjects => Some(card_flow::evaluate_phase_in_objects(
            inputs, registers, effects,
        )),
        ActionKind::TurnExiledCardsFaceUp => Some(card_flow::evaluate_turn_exiled_face_up(
            inputs, registers, effects,
        )),
        ActionKind::GainSuspend => {
            Some(card_flow::evaluate_gain_suspend(inputs, registers, effects))
        }
        ActionKind::PlotExiledCards => {
            Some(card_flow::evaluate_plot_exiled(inputs, registers, effects))
        }
        ActionKind::PhaseOutControlledPermanents => Some(card_flow::evaluate_phase_out_controlled(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::DrawThenDiscardChosen => Some(card_flow::evaluate_draw_then_discard_chosen(
            inputs, registers, effects,
        )),
        ActionKind::LibraryTopChoiceAfterDraw => Some(
            card_flow::evaluate_draw_then_put_chosen_on_library(inputs, registers, effects),
        ),
        ActionKind::ThisTurnDrawnCardsLifeSettlement => {
            Some(draw_choose::evaluate(inputs, registers, effects))
        }
        ActionKind::RevealHandDiscardByChooser
        | ActionKind::RevealHandSpellDiscardByChooser
        | ActionKind::TargetHandDiscardByChooser
        | ActionKind::TargetHandOptionalNonlandDiscardByChooser => {
            Some(hand_discard::evaluate(kind, inputs, registers, effects))
        }
        ActionKind::LoseLifeDiscardAndSacrificeFraction => Some(
            card_flow::evaluate_lose_life_discard_and_sacrifice_fraction(
                inputs, registers, item_bound, effects,
            ),
        ),
        ActionKind::MayDrawCards => Some(evaluate_optional_draw(inputs, registers, effects)),
        ActionKind::OptionalLifeGain => {
            Some(evaluate_optional_life_gain(inputs, registers, effects))
        }
        ActionKind::RandomHandProcedure => Some(ownership::evaluate_random_hand_procedure(
            inputs, registers, effects,
        )),
        ActionKind::EachPlayerResourceSequence => {
            Some(card_flow::evaluate_each_player_resource_sequence(
                inputs, registers, item_bound, effects,
            ))
        }
        ActionKind::MayMoveObject => Some(evaluate_optional_move(inputs, registers, effects)),
        ActionKind::ChooseAndDestroyOneObject => Some(evaluate_choose_and_destroy_one_object(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::MayAttachObject | ActionKind::GraveyardAttachmentChoice => Some(
            attachment_choice::evaluate(kind, inputs, registers, item_bound, effects),
        ),
        ActionKind::MayCastCreatureCardFaceDown => Some(evaluate_optional_face_down_creature_cast(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::Cascade => Some(if inputs.is_empty() {
            effects.push(ProgramEffect::ResolveCascade);
            Ok(())
        } else {
            Err(EvaluationError::UnsupportedAction(kind))
        }),
        ActionKind::Discover | ActionKind::DiscoverWithResult => {
            Some(discover::evaluate(inputs, registers, effects))
        }
        ActionKind::EnergyCast => Some(energy_cast::evaluate(inputs, registers, effects)),
        ActionKind::MiracleChoice | ActionKind::MadnessChoice | ActionKind::ReboundChoice => {
            Some(keyword_cast::evaluate(kind, inputs, effects))
        }

        ActionKind::CipherEncode | ActionKind::CipherCastCopy => Some(if inputs.is_empty() {
            effects.push(if kind == ActionKind::CipherEncode {
                ProgramEffect::CipherEncode
            } else {
                ProgramEffect::CipherCastCopy
            });
            Ok(())
        } else {
            Err(EvaluationError::UnsupportedAction(kind))
        }),
        ActionKind::EqualizeLandHandCreatureCounts => Some(evaluate_resource_equalization(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::ForceLandManaAbilitiesAndTransferPool => Some(
            evaluate_forced_land_mana_transfer(inputs, registers, item_bound, effects),
        ),
        ActionKind::ConsultLibraryForNamedCard => Some(evaluate_named_library_consultation(
            inputs, registers, effects,
        )),
        ActionKind::ReturnTargetAndOwnedAurasToOwnersHands => {
            Some(evaluate_target_and_aura_return(inputs, registers, effects))
        }
        _ => None,
    }
}

fn evaluate_named_library_consultation(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, name, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ConsultLibraryForNamedCard,
        ));
    };
    let RuntimeValue::CardName(name) = require(registers, name.index, ValueType::CardName)? else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ConsultLibraryForNamedCard,
        ));
    };
    let count = int_value(registers, count.index)?;
    let initial_exile =
        u64::try_from(count).map_err(|_| EvaluationError::InvalidActionCount(count))?;
    effects.push(ProgramEffect::ConsultLibraryForNamedCard {
        player: player_value(registers, player.index)?,
        name: *name,
        initial_exile,
    });
    Ok(())
}

fn evaluate_target_and_aura_return(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, player, colors] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
        ));
    };
    let mask = int_value(registers, colors.index)?;
    let colors = u8::try_from(mask)
        .ok()
        .filter(|bits| *bits != 0)
        .and_then(|bits| ColorSet::from_bits(bits).ok())
        .ok_or(EvaluationError::InvalidColorMask(mask))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ReturnTargetAndOwnedAurasToOwnersHands {
            target: target_value(registers, target.index)?.clone(),
            player: player_value(registers, player.index)?,
            colors,
        },
    ));
    Ok(())
}

fn evaluate_forced_land_mana_transfer(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ForceLandManaAbilitiesAndTransferPool,
        ));
    };
    effects.push(ProgramEffect::ForcedLandManaTransfer {
        target: target_value(registers, target.index)?.clone(),
        maximum: item_bound,
    });
    Ok(())
}

fn evaluate_choose_and_destroy_one_object(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, candidates, regeneration_allowed, optional] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ChooseAndDestroyOneObject,
        ));
    };
    let candidates = object_set_value(registers, candidates.index)?;
    if candidates.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: candidates.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::ChooseAndDestroyOneObject {
        player: player_value(registers, player.index)?,
        candidates: candidates.to_vec(),
        regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
        optional: bool_value(registers, optional.index)?,
    });
    Ok(())
}

fn evaluate_departure_exile(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [objects] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CreateDepartureExileReplacement,
        ));
    };
    effects.push(ProgramEffect::CreateDepartureExileReplacement {
        objects: object_set_value(registers, objects.index)?.to_vec(),
    });
    Ok(())
}

fn evaluate_dying_creature_exile(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, duration] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CreateDyingCreatureExileReplacement,
        ));
    };
    effects.push(ProgramEffect::CreateDyingCreatureExileReplacement {
        target: target_value(registers, target.index)?.clone(),
        duration: duration_value(registers, duration.index)?,
    });
    Ok(())
}

fn evaluate_optional_draw(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::MayDrawCards));
    };
    let count = int_value(registers, count.index)?;
    if !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(&count) {
        return Err(EvaluationError::InvalidActionCount(count));
    }
    effects.push(ProgramEffect::Proposal(EvaluatedProposal::Draw {
        player: player_value(registers, player.index)?,
        count,
    }));
    Ok(())
}

fn evaluate_optional_life_gain(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::OptionalLifeGain,
        ));
    };
    let amount = int_value(registers, amount.index)?.max(0);
    if amount > 0 {
        effects.push(ProgramEffect::LifeChange {
            player: player_value(registers, player.index)?,
            amount,
        });
    }
    Ok(())
}

fn evaluate_optional_move(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, target, destination, controller] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::MayMoveObject,
        ));
    };
    player_value(registers, player.index)?;
    effects.push(ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(
        crate::state::EvaluatedZoneMove::ordinary(
            target_value(registers, target.index)?.clone(),
            region_value(registers, destination.index)?,
            player_value(registers, controller.index)?,
        ),
    )));
    Ok(())
}

fn evaluate_effect_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &std::collections::BTreeSet<u16>,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (
            ActionKind::RelocateObject
            | ActionKind::CounteredObjectRelocation
            | ActionKind::PlaceTargetAtLibraryBottom
            | ActionKind::PlaceTargetInLibraryFromTop,
            _,
        ) => {
            return relocation::evaluate(kind, inputs, registers, item_bound, effects);
        }
        (ActionKind::Unearth, [_, _, _, _]) => {
            return evaluate_unearth(inputs, registers, effects);
        }
        (ActionKind::ReplaceNextGameLoss, [ability, duration]) => {
            effects.push(ProgramEffect::ReplaceNextGameLoss {
                ability: ability_value(registers, ability.index)?,
                duration: duration_value(registers, duration.index)?,
            });
        }
        (ActionKind::CreateReplacementEffect, [ability, duration, operands @ ..]) => {
            if invalid_captures.is_empty() {
                let (drawer, target) = match operands {
                    [] => (None, None),
                    [drawer] => (Some(player_value(registers, drawer.index)?), None),
                    [drawer, target] => (
                        Some(player_value(registers, drawer.index)?),
                        Some(target_value(registers, target.index)?.clone()),
                    ),
                    [_, _, _, ..] => {
                        return Err(EvaluationError::InvalidActionCount(
                            i64::try_from(operands.len()).unwrap_or(i64::MAX),
                        ));
                    }
                };
                effects.push(ProgramEffect::CreateReplacementEffect {
                    ability: ability_value(registers, ability.index)?,
                    duration: duration_value(registers, duration.index)?,
                    captures: program_captures(captures)?,
                    drawer,
                    target,
                });
            }
        }
        (ActionKind::AttachmentTapState, [tapped]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::AttachmentTapState {
                    tapped: bool_value(registers, tapped.index)?,
                },
            ));
        }
        (ActionKind::RestrictObjectUntap, [target, duration]) => {
            effects.push(ProgramEffect::RestrictObjectUntap {
                target: target_value(registers, target.index)?.clone(),
                duration: duration_value(registers, duration.index)?,
            });
        }
        (ActionKind::ScheduleProgram, [ability, boundary, index]) => {
            // This index names an independent, capture-free payload. No
            // scalar or object of the previous registration is passed on.
            if int_value(registers, index.index)? != 1 {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            if invalid_captures.is_empty() {
                effects.push(ProgramEffect::ScheduleProgram {
                    ability: ability_value(registers, ability.index)?,
                    second: true,
                    boundary: schedule_boundary_value(registers, boundary.index)?,
                    captures: Vec::new(),
                });
            }
        }
        (ActionKind::ScheduleProgram, [ability, boundary]) => {
            if invalid_captures.is_empty() {
                let boundary = schedule_boundary_value(registers, boundary.index)?;
                // A movement receipt is one typed capture, including when no
                // objects arrived. Only scheduling can export this group.
                let turn_player = scheduled_turn_player(kind, boundary, captures)?;
                let mut captures = if let Some(RuntimeValue::ObjectSet(objects)) =
                    captures.get(&vizier_rules::SCHEDULED_SET_CAPTURE)
                {
                    vec![ProgramCapture {
                        tag: vizier_rules::SCHEDULED_SET_CAPTURE,
                        value: ProgramCaptureValue::ObjectSet(objects.clone()),
                    }]
                } else if let Some(RuntimeValue::ObjectSet(objects)) =
                    captures.get(&vizier_rules::CREATED_OBJECTS_CAPTURE)
                {
                    created_captures(objects)?
                } else if captures.len() == 1
                    && let Some((&tag, RuntimeValue::ObjectSet(objects))) =
                        captures.first_key_value()
                {
                    vec![ProgramCapture {
                        tag,
                        value: ProgramCaptureValue::ObjectSet(objects.clone()),
                    }]
                } else {
                    program_captures(captures)?
                };
                captures.extend(turn_player);
                effects.push(ProgramEffect::ScheduleProgram {
                    ability: ability_value(registers, ability.index)?,
                    second: false,
                    boundary,
                    captures,
                });
            }
        }
        (ActionKind::ProgramForObjectControllerSchedule, [ability, boundary, object]) => {
            if invalid_captures.is_empty() {
                effects.push(ProgramEffect::ProgramForObjectControllerSchedule {
                    ability: ability_value(registers, ability.index)?,
                    boundary: schedule_boundary_value(registers, boundary.index)?,
                    object: object_value(registers, object.index)?.clone(),
                    captures: program_captures(captures)?,
                });
            }
        }
        (ActionKind::ScheduleCancellableProgram, [ability, boundary, payer, cost]) => {
            if invalid_captures.is_empty() {
                let cost = int_value(registers, cost.index)?;
                let cost = u32::try_from(cost)
                    .ok()
                    .filter(|cost| *cost > 0)
                    .ok_or(EvaluationError::InvalidActionCount(cost))?;
                effects.push(ProgramEffect::ScheduleCancellableProgram {
                    ability: ability_value(registers, ability.index)?,
                    boundary: schedule_boundary_value(registers, boundary.index)?,
                    payer: player_value(registers, payer.index)?,
                    cost,
                    captures: program_captures(captures)?,
                });
            }
        }
        (ActionKind::CreateDelayedTriggeredAbility, _) => {
            return delayed_trigger::evaluate(
                inputs,
                registers,
                captures,
                invalid_captures,
                effects,
            );
        }
        (
            ActionKind::ArmDelayedTriggerAfterTargetDestruction,
            [target, ability, regeneration_allowed, duration],
        ) => {
            if invalid_captures.is_empty() {
                let Some(RuntimeValue::Object(combatant)) =
                    captures.get(&vizier_content_magic::combat_destruction_followup::COMBATANT)
                else {
                    return Err(EvaluationError::UnsupportedAction(kind));
                };
                effects.push(ProgramEffect::CoreAction(
                    CoreActionEffect::ArmDelayedTriggerAfterTargetDestruction {
                        target: target_value(registers, target.index)?.clone(),
                        combatant: combatant.clone(),
                        ability: ability_value(registers, ability.index)?,
                        regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
                        duration: duration_value(registers, duration.index)?,
                    },
                ));
            }
        }
        (ActionKind::RequireAttackAtPlayer, _) => {
            if invalid_captures.is_empty() {
                attack_player::evaluate(inputs, registers, effects)?;
            }
        }
        (ActionKind::CreateRuleEffect, [rule, target, duration]) => {
            let RuntimeValue::CapturedRule(rule) =
                require(registers, rule.index, ValueType::CapturedRule)?
            else {
                unreachable!("validated captured-rule operand");
            };
            let subject = match target_value(registers, target.index)? {
                TargetRef::Player(player)
                    if matches!(
                        *rule,
                        vizier_rules::CapturedRuleKind::AttackIfAble
                            | vizier_rules::CapturedRuleKind::ControlBlockers
                            | vizier_rules::CapturedRuleKind::ControlOpposingBlockers
                            | vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash
                            | vizier_rules::CapturedRuleKind::PlayerLifeTotalLocked
                            | vizier_rules::CapturedRuleKind::PlayerProtectionFromEverything
                            | vizier_rules::CapturedRuleKind::CantAttack
                            | vizier_rules::CapturedRuleKind::ExileControlledPermanentsUntilEndStep
                            | vizier_rules::CapturedRuleKind::ExileDyingCreatures
                            | vizier_rules::CapturedRuleKind::ExileDyingOpposingCreatures
                            | vizier_rules::CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard
                            | vizier_rules::CapturedRuleKind::PlaneswalkByDieIsChaos
                            | vizier_rules::CapturedRuleKind::BlankPlanarRollsAreChaos
                    ) =>
                {
                    crate::payloads::RuleQuerySubject::Player(*player)
                }
                TargetRef::Object(object) => {
                    crate::payloads::RuleQuerySubject::Object(ObjectReference::Live(*object))
                }
                TargetRef::Player(_) | TargetRef::Team(_) => {
                    return Err(EvaluationError::UnsupportedAction(kind));
                }
            };
            effects.push(ProgramEffect::CreateRuleEffect {
                rule: *rule,
                subject,
                duration: duration_value(registers, duration.index)?,
            });
        }
        (ActionKind::MarkLandWithCounteredBasicLandType, [target, counter_kind, land_type]) => {
            let counter_kind = int_value(registers, counter_kind.index)?;
            let counter_kind = vizier_content_magic::CounterKind::from_runtime_tag(counter_kind)
                .ok_or(EvaluationError::InvalidActionCount(counter_kind))?;
            let land_type = int_value(registers, land_type.index)?;
            let kinds = super::basic_land_types(land_type)?;
            let [land_type] = kinds.as_slice() else {
                return Err(EvaluationError::InvalidBasicLandTypeMask(land_type));
            };
            effects.push(ProgramEffect::MarkLandWithCounterType {
                target: target_value(registers, target.index)?.clone(),
                counter_kind,
                land_type: *land_type,
            });
        }
        (ActionKind::CreateMarkedLandCounterCleanup, [counter_kind]) => {
            let counter_kind = int_value(registers, counter_kind.index)?;
            effects.push(ProgramEffect::ArmCounterCleanup {
                counter_kind: vizier_content_magic::CounterKind::from_runtime_tag(counter_kind)
                    .ok_or(EvaluationError::InvalidActionCount(counter_kind))?,
            });
        }
        (ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount, [targets]) => {
            let targets = target_set_value(registers, targets.index)?;
            if targets.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: targets.len(),
                    maximum: item_bound,
                });
            }
            effects.push(
                ProgramEffect::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount {
                    targets: targets.to_vec(),
                    maximum: item_bound,
                },
            );
        }
        (
            ActionKind::DamageControllerWhenSourceDestroyed,
            [target, controller, regeneration_allowed, damage],
        ) => {
            let target = target_value(registers, target.index)?.clone();
            if !matches!(target, TargetRef::Object(_)) {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            let damage = int_value(registers, damage.index)?;
            if damage <= 0 {
                return Err(EvaluationError::InvalidActionCount(damage));
            }
            effects.push(
                ProgramEffect::DestroySourceThenDamageControllerIfDestroyed {
                    target,
                    controller: player_value(registers, controller.index)?,
                    regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
                    damage,
                },
            );
        }
        (ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient, _) => {
            return evaluate_damage_result_life_gain(inputs, registers, effects);
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}

fn evaluate_life_paid_mana_permission(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, life_cost, mana_kind_register, mana_amount, duration] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CreateLifePaidManaPermission,
        ));
    };
    let life_cost_value = int_value(registers, life_cost.index)?;
    let life_cost = u32::try_from(life_cost_value)
        .ok()
        .filter(|value| *value > 0)
        .ok_or(EvaluationError::InvalidActionCount(life_cost_value))?;
    effects.push(ProgramEffect::CreateLifePaidManaPermission {
        player: player_value(registers, player.index)?,
        life_cost,
        mana_kind: mana_kind(int_value(registers, mana_kind_register.index)?)?,
        mana_amount: positive_mana_amount(int_value(registers, mana_amount.index)?)?,
        duration: duration_value(registers, duration.index)?,
    });
    Ok(())
}

const fn is_combat_assignment_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::ReassignCombatBlocks | ActionKind::ForceTargetBlocksAllAttackers
    )
}

fn evaluate_combat_assignment(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ActionKind::ReassignCombatBlocks, [targets, exchange]) => {
            let targets = target_set_value(registers, targets.index)?;
            match (bool_value(registers, exchange.index)?, targets) {
                (false, [target]) => effects.push(ProgramEffect::ReassignDefendingBlocker {
                    target: target.clone(),
                }),
                (true, [first, second]) => {
                    effects.push(ProgramEffect::ReassignBlocksBetweenAttackers {
                        first: first.clone(),
                        second: second.clone(),
                    });
                }
                // Rechecking targets can leave fewer than the required pair (CR 608.2b).
                (true, [] | [_]) | (false, []) => {}
                _ => return Err(EvaluationError::UnsupportedAction(kind)),
            }
        }
        (ActionKind::ForceTargetBlocksAllAttackers, [target]) => {
            effects.push(ProgramEffect::ForceBlockAllAttackers {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}

const fn is_prevention_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::CreatePreventionShield
            | ActionKind::PreventionShieldWithCounterRider
            | ActionKind::SpecialDamagePrevention
            | ActionKind::InstallObjectDamagePrevention
            | ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention
            | ActionKind::CreateCombatDamagePrevention
            | ActionKind::CreateObjectCombatDamagePrevention
            | ActionKind::MayCreateObjectCombatDamagePrevention
            | ActionKind::CreateDamageRedirectionToPlayer
            | ActionKind::RedirectAttachedDamageToTarget
            | ActionKind::CreateChosenSourceDamagePrevention
            | ActionKind::ShieldObjectFromChosenSource
            | ActionKind::CreateChosenSourceDamageRedirection
            | ActionKind::PreventChosenSourceDamageToTarget
            | ActionKind::CreateChosenSourceDamageReflection
            | ActionKind::CreateUnblockedCombatDamagePrevention
            | ActionKind::CreateDamageEffect
            | ActionKind::ChooseDamageSource
    )
}

const fn is_public_decision_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::ChooseTextWordSubstitution | ActionKind::ChooseTappedState
    )
}

fn evaluate_public_decision(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ActionKind::ChooseTextWordSubstitution, [target, domain]) => {
            let operand = int_value(registers, domain.index)?;
            let ends = vizier_content_magic::TextWordDomain::ENDS_THIS_TURN;
            let until_end_of_turn = operand >= ends;
            let domain = match operand - if until_end_of_turn { ends } else { 0 } {
                0 => vizier_content_magic::TextWordDomain::BasicLandType,
                1 => vizier_content_magic::TextWordDomain::Color,
                2 => vizier_content_magic::TextWordDomain::ColorOrBasicLandType,
                _ => return Err(EvaluationError::InvalidTextWordDomain(operand)),
            };
            effects.push(ProgramEffect::ChangeTextWords {
                target: target_value(registers, target.index)?.clone(),
                domain,
                until_end_of_turn,
            });
        }
        (ActionKind::ChooseTappedState, [target]) => {
            effects.push(ProgramEffect::ChooseTappedState {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        (kind, _) => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}

/// The player whose turn a schedule waits for, when its boundary names one
/// that the program captured.
fn scheduled_turn_player(
    kind: ActionKind,
    boundary: vizier_rules::ScheduleBoundaryKind,
    captures: &BTreeMap<u16, RuntimeValue>,
) -> Result<Option<ProgramCapture>, EvaluationError> {
    if boundary.step != vizier_rules::ScheduleStep::CapturedPlayerNextTurnEnd
        && boundary.player != Some(vizier_rules::DurationPlayer::PermittedPlayer)
    {
        return Ok(None);
    }
    let tag = vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE;
    let Some(RuntimeValue::Target(TargetRef::Player(player))) = captures.get(&tag) else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    Ok(Some(ProgramCapture {
        tag,
        value: ProgramCaptureValue::Target(TargetRef::Player(*player)),
    }))
}

fn program_captures(
    captures: &BTreeMap<u16, RuntimeValue>,
) -> Result<Vec<ProgramCapture>, EvaluationError> {
    captures
        .iter()
        // A set that the resolution named for its schedule belongs to that
        // schedule, and the cards that an instruction chose or passed over
        // belong to it (rule 608.2c). So does the winner of a clash. A later
        // instruction creates its effect without them.
        .filter(|(tag, value)| {
            **tag != vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE
                && **tag != vizier_rules::CLASH_WIN_CAPTURE
                && (!matches!(
                    **tag,
                    vizier_rules::SCHEDULED_SET_CAPTURE
                        | vizier_rules::CREATED_OBJECTS_CAPTURE
                        | vizier_rules::SELECTED_OBJECTS_CAPTURE
                        | vizier_rules::UNSELECTED_OBJECTS_CAPTURE
                ) || value.value_type() != ValueType::ObjectSet)
        })
        .map(|(tag, value)| {
            let value = match value {
                RuntimeValue::Ability(value) => ProgramCaptureValue::Ability(*value),
                RuntimeValue::Color(value) => ProgramCaptureValue::Color(*value),
                RuntimeValue::CardName(value) => ProgramCaptureValue::CardName(*value),
                RuntimeValue::CreatureType(value) => ProgramCaptureValue::CreatureType(*value),
                RuntimeValue::BasicLandType(value) => ProgramCaptureValue::BasicLandType(*value),
                RuntimeValue::Int(value) => ProgramCaptureValue::Int(*value),
                RuntimeValue::Object(value) => ProgramCaptureValue::Object(value.clone()),
                RuntimeValue::Target(value) => ProgramCaptureValue::Target(value.clone()),
                value => return Err(EvaluationError::UnsupportedCaptureValue(value.value_type())),
            };
            Ok(ProgramCapture { tag: *tag, value })
        })
        .collect()
}

fn ability_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<vizier_content_magic::AbilityDefId, EvaluationError> {
    let RuntimeValue::Ability(value) = require(registers, register, ValueType::Ability)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

fn schedule_boundary_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<vizier_rules::ScheduleBoundaryKind, EvaluationError> {
    let RuntimeValue::ScheduleBoundary(value) =
        require(registers, register, ValueType::ScheduleBoundary)?
    else {
        unreachable!("typed schedule-boundary register")
    };
    Ok(*value)
}

include!("evaluator_action_discard_hand.rs");

include!("evaluator_action_value_tail.rs");

include!("evaluator_action_damage_results.rs");

include!("evaluator_action_prevention_effects.rs");

#[cfg(any(test, feature = "test-support"))]
pub fn assert_blight_contract() {
    blight::tests::blight_preserves_payer_and_amount_and_refuses_invalid_operands();
}

include!("evaluator_action_unearth.rs");

#[path = "evaluator_action_attachment_relocation.rs"]
mod attachment_relocation;

#[cfg(test)]
#[path = "evaluator_action_created_receipt_tests.rs"]
mod created_receipt_tests;
