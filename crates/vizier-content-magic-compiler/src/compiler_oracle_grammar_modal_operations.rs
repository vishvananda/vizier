//! Targeted and ordered operations supported inside an announced mode.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject, DamageSourceSpec,
    EffectPrimitive, EffectRecipient, EffectSpec, ModeSpec, NumberExpr, NumberVariable,
    PhasingReturn, PreventedDamageKind, TargetSpecPredicate, ability_spec::one,
};

use super::super::{
    Source, creature_permanent, first_target, single_operation, single_target, target_domain,
    tokens, unannounced,
};
use ir::{
    Expr, Instruction::Effect, ObjectFilter as Filter, ObjectKind, ObjectRef, Operation, PlayerRef,
    PlayerSet, TargetSlot,
};

#[path = "compiler_oracle_grammar_mode_actions.rs"]
mod actions;

pub(super) fn commander_both(count: &ir::ModeCount) -> bool {
    let ir::ModeCount {
        minimum: Expr::Constant(1),
        maximum:
            Expr::Conditional {
                condition,
                then,
                otherwise,
            },
    } = count
    else {
        return false;
    };
    matches!(
        control_count(condition),
        Some((
            PlayerRef::AbilityController,
            Filter::State(ir::ObjectState::Commander),
            1
        ))
    ) && matches!(then.as_ref(), Expr::Constant(2))
        && matches!(otherwise.as_ref(), Expr::Constant(1))
}

pub(super) fn mode(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<ModeSpec> {
    if unannounced(announcement) {
        return draw_then_food(body, source).or_else(|| actions::untargeted(body));
    }
    if revealed_spells::opponent_reveals_instant_or_sorcery(announcement, body) {
        return Some(ModeSpec {
            targets: vec![one(TargetSpecPredicate::OpponentPlayer)],
            effects: vec![EffectSpec::RevealHandSpellDiscard {
                filter: vizier_rules::RevealedHandSpellTypes::InstantOrSorcery,
            }],
            duration: None,
        });
    }
    // Preserve both ordered proposals and the mode's own player target. This
    // matcher rejects unequal amounts, reversed operations, and other players.
    if let Some((predicate, amount)) =
        super::super::spell_program::fixed_targeted_drain(announcement, body)
    {
        return Some(ModeSpec {
            targets: vec![one(predicate)],
            effects: vec![
                EffectSpec::LoseLife {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::Primitive(EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            duration: None,
        });
    }
    let operation = single_operation(body)?;
    // The counter-set mode targets a player. `single_target` deliberately
    // excludes player targets, so examine the full announced slot first.
    if let Some(target) = super::super::single_announced_target(announcement)
        && let Some(mode) = target_player_creature_counters(target, operation)
    {
        return Some(mode);
    }
    let target = single_target(announcement)?;
    let (predicate, effect) = match operation {
        Operation::Keyword {
            actor: PlayerSet::One(PlayerRef::AbilityController),
            action:
                ir::KeywordAction::TurnFaceUp {
                    object:
                        ObjectRef::Target {
                            slot: TargetSlot(0),
                            index: 0,
                        },
                },
        } if super::super::face_down_creature_target(target) => (
            TargetSpecPredicate::FaceDownCreature,
            EffectSpec::TurnSourceFaceUp {
                subject: crate::ability_spec::FaceUpSubject::Target,
            },
        ),
        Operation::Keyword {
            actor: PlayerSet::One(PlayerRef::AbilityController),
            action:
                ir::KeywordAction::Airbend {
                    object:
                        ObjectRef::Target {
                            slot: TargetSlot(0),
                            index: 0,
                        },
                },
        } => (
            super::spell_program::creature_filter(target)?,
            EffectSpec::Airbend { optional: false },
        ),
        Operation::Keyword {
            actor: PlayerSet::One(PlayerRef::AbilityController),
            action:
                ir::KeywordAction::PhaseOut {
                    object:
                        ObjectRef::Target {
                            slot: TargetSlot(0),
                            index: 0,
                        },
                },
        } if creature_permanent(target) => (
            super::super::creature_target(),
            EffectSpec::Phasing {
                recipient: crate::PhasingSubject::Individual(EffectRecipient::Target),
                return_condition: PhasingReturn::NextUntap,
            },
        ),
        Operation::Counter {
            objects,
            destination: ir::MovementDestination::OwnersGraveyard(arrival),
            destination_when: None,
        } if first_target(objects)
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
            && target_domain(target, &ObjectKind::Ability, ir::EventZone::Stack)
            && activated_or_triggered(&target.filter) =>
        {
            (
                TargetSpecPredicate::ActivatedOrTriggeredAbility,
                EffectSpec::CounterTarget(crate::EffectRecipient::Target),
            )
        }
        Operation::CreateReplacement {
            event: ir::ReplacementEvent::Damage(event),
            duration: ir::Duration::EndOfTurn,
            limit: ir::ReplacementLimit::TotalDamage(Expr::AnnouncedX),
            body,
        } if matches!(target.kind, ir::TargetKind::DamageRecipient)
            && matches!(target.filter, Filter::Any)
            && prevents_damage_to_target(event)
            && matches!(
                single_operation(body),
                Some(Operation::ModifyEvent {
                    change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
                })
            ) =>
        {
            (
                TargetSpecPredicate::Any,
                EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::Next(NumberExpr::Variable(
                        NumberVariable::ChosenX,
                    )),
                    subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
                    source: DamageSourceSpec::Any,
                    kind: PreventedDamageKind::Any,
                    rider: DamagePreventionRider::None,
                }),
            )
        }
        _ => return None,
    };
    Some(ModeSpec {
        targets: vec![one(predicate)],
        effects: vec![effect],
        duration: None,
    })
}

fn prevents_damage_to_target(event: &ir::DamageEvent) -> bool {
    matches!(
        event,
        ir::DamageEvent {
            source_kind: ObjectKind::Any,
            sources: Filter::Any,
            recipients: ir::DamageRecipients::Target {
                slot: TargetSlot(0),
                index: 0
            },
            kind: ir::DamageKind::Any,
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Recipient,
        }
    )
}

fn activated_or_triggered(filter: &Filter) -> bool {
    use ir::StackTrait::{Activated, Triggered};

    let Filter::AnyOf(types) = filter else {
        return false;
    };
    matches!(
        types.as_slice(),
        [Filter::OnStack(Activated), Filter::OnStack(Triggered)]
            | [Filter::OnStack(Triggered), Filter::OnStack(Activated)]
    )
}

fn draw_then_food(body: &ir::Program, source: Source<'_>) -> Option<ModeSpec> {
    let [
        Effect {
            operation: draw, ..
        },
        Effect {
            operation: create, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (token, tokens::Recipe::Food, _) = tokens::creation(create, source.clause)? else {
        return None;
    };
    let count = super::spell_program::branches::draw_count(draw)?;
    Some(ModeSpec {
        targets: Vec::new(),
        effects: vec![super::spell_program::branches::draw(count), token],
        duration: None,
    })
}

// Each creature controlled by the locked target player, not by the spell's controller.
fn target_player_creature_counters(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
) -> Option<ModeSpec> {
    if super::super::activation_targets::player_target(target)? != TargetSpecPredicate::Player {
        return None;
    }
    let (objects, counter, amount) = super::super::counters::placement(operation)?;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let controlled = |f: &Filter| {
        matches!(
            f,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::Target {
                slot: TargetSlot(0),
                index: 0
            }))
        )
    };
    if !matches!(filters.as_slice(), [Filter::CardType(CardType::Creature), x] if controlled(x))
        && !matches!(filters.as_slice(), [x, Filter::CardType(CardType::Creature)] if controlled(x))
    {
        return None;
    }
    let selection =
        crate::compiler_object_set::creature_selector(None, Some(EffectRecipient::Target));
    Some(ModeSpec {
        targets: vec![one(TargetSpecPredicate::Player)],
        effects: vec![EffectSpec::Primitive(EffectPrimitive::PlaceCountersOnSet {
            counter,
            amount,
            selection: selection.into(),
        })],
        duration: None,
    })
}

#[path = "compiler_oracle_grammar_modal_revealed_spells.rs"]
mod revealed_spells;
