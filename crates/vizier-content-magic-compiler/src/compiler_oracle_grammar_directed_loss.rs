//! Lower source-bound life restrictions and loss after a mandatory sacrifice.

use oracle_ir_grammar::model::ir::{
    Ability, Change, Comparison, Condition, Count, DamageEvent, DamageGrouping, DamageKind,
    DamageRecipients, DamageSubject, EffectSubjects, EventChange, EventSpec, EventZone, Expr,
    GameLossReason, Instruction, KeywordAction, NumberTest, ObjectFilter, ObjectKind, ObjectPhase,
    ObjectRef, ObjectSet, Operation, PlayerAction, PlayerNumber, PlayerRef, PlayerRule, PlayerSet,
    Program, ReplacedPlayerEvent, ReplacementActive, ReplacementEvent, StaticKind, TriggerLimits,
    ZoneScope,
};

use crate::{
    EffectRecipient, EffectSpec, TriggerSubject,
    ability_spec::static_effect_ast,
    compiler_triggers::{damage_trigger_ast, source_death_trigger_ast},
};

use super::{Lowered, single_operation, unannounced};

pub(super) fn lower(ability: &Ability) -> Option<Lowered> {
    match ability {
        Ability::Replacement {
            active: ReplacementActive::SourceEntering,
            event:
                ReplacementEvent::Enter {
                    objects: ObjectFilter::SameObject(ObjectRef::Source),
                },
            body,
        } if matches!(
            single_operation(body),
            Some(Operation::LoseLife {
                players: PlayerSet::One(PlayerRef::AbilityController),
                amount: Expr::PlayerNumber {
                    player: PlayerRef::AbilityController,
                    number: PlayerNumber::Life,
                },
            })
        ) =>
        {
            Some((
                static_effect_ast(EffectSpec::EntersLoseControllerLifeTotal),
                "replacement.as_enters_lose_controller_life_total",
                "life.entry_loss_equal_to_total",
            ))
        }
        Ability::Static {
            kind: StaticKind::Ordinary,
            affected: EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
            changes,
        } if matches!(
            changes.as_slice(),
            [Change::PlayerRule(PlayerRule::Prohibit(
                PlayerAction::LoseGame {
                    reason: Some(GameLossReason::NonpositiveLife)
                },
            ))]
        ) =>
        {
            Some((
                static_effect_ast(EffectSpec::StaticCantLoseForLifeTotal),
                "permission.cant_lose_for_life_total",
                "loss.life_total_permission",
            ))
        }
        Ability::Replacement {
            active: ReplacementActive::Battlefield,
            event:
                ReplacementEvent::Player {
                    event: ReplacedPlayerEvent::GainLife,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                },
            body,
        } if gain_becomes_draw(body) => Some((
            static_effect_ast(EffectSpec::StaticReplaceLifeGainWithDraw),
            "replacement.life_gain_with_draw",
            "life.gain_to_draw",
        )),
        Ability::Triggered {
            event,
            intervening_if: None,
            limits:
                TriggerLimits {
                    per_turn: None,
                    total: None,
                },
            announcement,
            body,
        } if unannounced(announcement) => trigger(event, body),
        _ => None,
    }
}

fn gain_becomes_draw(body: &Program) -> bool {
    matches!(
        body.instructions.as_slice(),
        [
            Instruction::Effect {
                operation: Operation::ModifyEvent {
                    change: EventChange::Cancel
                },
                ..
            },
            Instruction::Effect {
                operation: Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::EventAmount,
                },
                ..
            },
        ]
    )
}

fn trigger(event: &EventSpec, body: &Program) -> Option<Lowered> {
    match event {
        EventSpec::Damage(DamageEvent {
            source_kind: ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
            kind: DamageKind::Any,
            grouping: DamageGrouping::Recipient,
            subject: DamageSubject::Recipient,
        }) if damage_sacrifice(body) => Some((
            damage_trigger_ast(
                TriggerSubject::DamageRecipientController,
                None,
                EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses,
            ),
            "trigger.controller_dealt_damage_sacrifice_or_lose",
            "sacrifice.damage_amount_or_loss",
        )),
        EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects,
        } if source(objects) && controller_loses(body) => Some((
            source_death_trigger_ast(EffectSpec::PlayerLosesGame {
                recipient: EffectRecipient::AbilityController,
            }),
            "trigger.source_graveyard_controller_loses_game",
            "loss.rule_directed",
        )),
        _ => None,
    }
}

fn source(filter: &ObjectFilter) -> bool {
    fn is_source(filter: &ObjectFilter) -> bool {
        matches!(filter, ObjectFilter::SameObject(ObjectRef::Source))
    }
    fn any_owner(filter: &ObjectFilter) -> bool {
        matches!(filter, ObjectFilter::OwnedBy(PlayerSet::All))
    }
    is_source(filter)
        || matches!(filter, ObjectFilter::AllOf(filters)
            if matches!(filters.as_slice(), [first, second]
                if (is_source(first) && any_owner(second)) || (any_owner(first) && is_source(second))))
}

fn damage_sacrifice(body: &Program) -> bool {
    let [
        Instruction::Effect {
            result: sacrifice,
            operation:
                Operation::Sacrifice {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    objects:
                        ObjectSet::Zone {
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: ObjectFilter::Not(forbidden),
                        },
                    choose: Some(Count::AsManyAsCan(Expr::EventAmount)),
                },
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left: Expr::CountObjects(performed),
                    test:
                        NumberTest::Compare {
                            comparison: Comparison::Less,
                            value: Expr::EventAmount,
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    matches!(forbidden.as_ref(), ObjectFilter::Token)
        && matches!(performed.as_ref(), ObjectSet::Transition { result, phase: ObjectPhase::Before }
            if result.0 == sacrifice.0)
        && otherwise.instructions.is_empty()
        && controller_loses(then)
}

fn controller_loses(body: &Program) -> bool {
    matches!(
        single_operation(body),
        Some(Operation::Keyword {
            actor: PlayerSet::One(PlayerRef::AbilityController),
            action: KeywordAction::LoseGame,
        })
    )
}
