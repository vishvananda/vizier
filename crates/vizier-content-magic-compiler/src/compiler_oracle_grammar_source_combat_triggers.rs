//! Combat triggers whose source can be the original permanent or an ability holder.

use oracle_ir_grammar::model::{
    ir::{
        self, Condition, EventSpec, Expr, Instruction, ObjectFilter, ObjectRef, ObjectSet,
        Operation, PlayerRef, PlayerSet,
    },
    mtg_types::CardType,
};

use crate::compiler_triggers;

use super::{Lowered, Source, color, damage, single_operation};

pub(super) fn target_mill(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::is_source_attack(event) {
        return None;
    }
    let target = super::single_announced_target(announcement)?;
    if !super::spell_program::plain_player(target) {
        return None;
    }
    let effect = super::object_count::target_mill(single_operation(body)?)?;
    let mut ast = crate::ability_spec::trigger_ast(
        compiler_triggers::source_attack_draw::source_attack_trigger(),
        vec![effect],
    );
    let crate::AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(crate::ability_spec::one(crate::TargetSpecPredicate::Player));
    Some((
        ast,
        "trigger.source_attacks_target_player_mill",
        "zone.mill_target_player",
    ))
}

pub(super) fn lower(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    if let Some(lowered) = super::prevention::source_blocks(event, body) {
        return Some(lowered);
    }
    if damage::source_combat_player(event) {
        return combat_mana(single_operation(body)?);
    }
    if !matches!(
        event,
        EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        }
    ) {
        return None;
    }
    if single_operation(body).is_some_and(draw_one) {
        return Some(compiler_triggers::source_attack_draw::attack_draw());
    }
    if let Some(Operation::Mill {
        players: PlayerSet::One(PlayerRef::DefendingPlayerOf(source)),
        amount: Expr::Constant(count),
    }) = single_operation(body)
        && matches!(source.as_ref(), ObjectRef::Source)
        && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count)
    {
        return Some((
            crate::ability_spec::trigger_ast(
                compiler_triggers::source_attack_draw::source_attack_trigger(),
                vec![crate::EffectSpec::Primitive(crate::EffectPrimitive::Mill {
                    count: crate::NumberExpr::Constant(*count),
                    recipient: crate::EffectRecipient::TriggerEventPlayer,
                })],
            ),
            "trigger.source_attacks_defending_player_mill",
            "trigger.source_attacks_defending_player_mill",
        ));
    }
    double_then_draw(body)
}

pub(super) fn battalion_event(event: &EventSpec) -> bool {
    use ObjectFilter::{AnyOf, CardType as Type, SameObject};
    matches!(event, EventSpec::Batch {
        event,
        per: ir::BatchPer::Whole,
        count: Some((ir::Comparison::GreaterOrEqual, Expr::Constant(3))),
        including: Some(ObjectRef::Source),
    } if matches!(event.as_ref(), EventSpec::Attack {
        attackers: AnyOf(filters),
        by: None,
        defenders: ir::AttackDefenders::Any,
    } if matches!(filters.as_slice(),
        [Type(CardType::Creature), SameObject(ObjectRef::Source)]
        | [SameObject(ObjectRef::Source), Type(CardType::Creature)]
    )))
}

pub(super) fn battalion_labels(source: Source<'_>) -> (&'static str, &'static str) {
    let labelled = source.label == Some("Battalion");
    let subject = source
        .body_for("Battalion")
        .and_then(|text| text.split_once(' '))
        .filter(|(intro, _)| *intro == "Whenever")
        .map_or("", |(_, subject)| subject);
    let syntax = if subject.starts_with("this creature") || subject.is_empty() {
        "trigger.source_with_two_other_attackers"
    } else if subject.starts_with(source.name) {
        "trigger.source_with_two_other_attackers_named"
    } else {
        "trigger.source_with_two_other_attackers_short_named"
    };
    let mechanic = if labelled {
        "trigger.battalion"
    } else {
        "trigger.source_with_two_other_attackers"
    };
    (syntax, mechanic)
}

fn draw_one(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Draw {
            players: PlayerSet::One(PlayerRef::AbilityController),
            amount: Expr::Constant(1),
        }
    )
}

fn combat_mana(operation: &Operation) -> Option<Lowered> {
    let Operation::AddMana {
        players: PlayerSet::One(PlayerRef::AbilityController),
        mana:
            ir::ManaProduction::Repeat {
                amount: Expr::EventAmount,
                choice: ir::ManaChoiceTiming::Once,
                production,
            },
        restriction: Some(ir::ManaUse::Persists(ir::Duration::EndOfTurn)),
    } = operation
    else {
        return None;
    };
    let ir::ManaProduction::Amount {
        amount: Expr::Constant(1),
        color: mana,
    } = production.as_ref()
    else {
        return None;
    };
    Some(compiler_triggers::attached_combat_mana::captured_mana(
        color(mana)?,
    ))
}

fn double_then_draw(body: &ir::Program) -> Option<Lowered> {
    use oracle_ir::counter::CounterKind;
    let [
        Instruction::Effect {
            operation:
                Operation::DoubleCounters {
                    objects: ObjectSet::One(ObjectRef::Source),
                    kind: Some(CounterKind::PowerToughness(1, 1)),
                },
            ..
        },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: ObjectRef::Source,
                    filter:
                        ObjectFilter::Property {
                            property: ir::Property::Power,
                            test:
                                ir::NumberTest::Compare {
                                    comparison: ir::Comparison::GreaterOrEqual,
                                    value: Expr::Constant(minimum),
                                },
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (u32::try_from(*minimum).is_ok()
        && otherwise.instructions.is_empty()
        && draw_one(single_operation(then)?))
    .then(|| compiler_triggers::source_attack_double_counter::double_then_draw(*minimum))
}
