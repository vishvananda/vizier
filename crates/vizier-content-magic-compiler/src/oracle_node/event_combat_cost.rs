//! Optional player actions paid by a combatant or its Aura's controller.
//! The payment and the accepted branch must name the same attacker.
use super::{
    context::{Lowered, Lowering, NodeCapability},
    frame::NodeBody,
    trigger::NodeTrigger,
};
use crate::{TriggerControllerScope, TriggerEventKind as Event, TriggerSubject};
use ir::{ObjectRef::EventSubject, Operation, PlayerRef::AbilityController};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn applies(trigger: &NodeTrigger, body: &ir::Program) -> bool {
    if trigger.spec.subject == TriggerSubject::Source {
        return trigger.spec.event == Event::AttackerUnblocked
            && action(body).is_some_and(|(_, payment, _)| damage(payment, true).is_some());
    }
    trigger.spec.subject == TriggerSubject::AttachedObject
        // A body without a payment reads the creature that becomes blocked
        // as an ordinary trigger does.
        && (trigger.spec.event == Event::AttackerUnblocked
            || trigger.spec.event == Event::BecomesBlocked && action(body).is_some())
}

enum Payer {
    Controller,
    AttackerController,
}

fn action(body: &ir::Program) -> Option<(Payer, &Operation, &Operation)> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player,
                    cost,
                    optional: true,
                },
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
    if super::flow::tests_payment(condition, result) != Some(false)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let [
        ir::CostPart::PlayerAction {
            player: actor,
            body: cost,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let payer = if matches!((player, actor), (AbilityController, AbilityController)) {
        Payer::Controller
    } else if matches!((player,actor),(ir::PlayerRef::ControllerOf(a),ir::PlayerRef::ControllerOf(b)) if matches!((a.as_ref(),b.as_ref()),(EventSubject,EventSubject)))
    {
        Payer::AttackerController
    } else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: payment, ..
        },
    ] = cost.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: paid, ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    Some((payer, payment, paid))
}

fn no_assignment(operation: &Operation, source: bool) -> bool {
    matches!(operation,Operation::CreateContinuousEffect{
        source:ir::ObjectRef::Source,
        affected:ir::EffectSubjects::Objects(ir::ObjectSet::One(subject)),
        changes,duration:ir::Duration::EndOfTurn,evaluation:ir::EffectEvaluation::LiveObjects
    } if matches!((source,subject),(true,ir::ObjectRef::Source)|(false,EventSubject)) && matches!(changes.as_slice(),[ir::Change::Rule(ir::RuleChange::CombatDamage(ir::CombatDamageRule::NoAssignment))]))
}

/// Only the all-combat-damage shield for this exact source and turn.
fn source_combat_prevention(operation: &Operation) -> bool {
    let Operation::CreateReplacement {
        event: ir::ReplacementEvent::Damage(damage),
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::EndOfTurn,
        body,
    } = operation
    else {
        return false;
    };
    matches!(damage.source_kind, ir::ObjectKind::Permanent)
        && matches!(damage.kind, ir::DamageKind::Combat)
        && matches!(damage.recipients, ir::DamageRecipients::Any)
        && matches!(
            damage.sources,
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        )
        && matches!(damage.grouping, ir::DamageGrouping::SourceRecipient)
        && matches!(damage.subject, ir::DamageSubject::Recipient)
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: Operation::ModifyEvent {
                    change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
                },
                ..
            }]
        )
}

fn damage(operation: &Operation, from_source: bool) -> Option<crate::UnblockedDamageAmount> {
    let Operation::DealDamage {
        source,
        recipients:
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            })),
        preventable: true,
        rider: None,
        additional,
        amount,
    } = operation
    else {
        return None;
    };
    if !additional.is_empty() {
        return None;
    }
    if from_source {
        let (ir::ObjectRef::Source, ir::Expr::Constant(value @ 1..)) = (source, amount) else {
            return None;
        };
        return Some(crate::UnblockedDamageAmount::Fixed(*value));
    }
    if !matches!(source, EventSubject) {
        return None;
    }
    let (power, offset) = if let ir::Expr::Add(power, offset) = amount {
        let ir::Expr::Constant(value @ 1..) = offset.as_ref() else {
            return None;
        };
        (power.as_ref(), *value)
    } else {
        (amount, 0)
    };
    matches!(
        power,
        ir::Expr::ObjectProperty {
            object: EventSubject,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown
        }
    )
    .then_some(crate::UnblockedDamageAmount::PowerPlus(offset))
}

fn target(spec: &ir::TargetSpec, other: bool) -> Option<crate::TargetSpec> {
    use ir::ObjectFilter as F;
    if spec.slot.0 != 0
        || spec.chooser.is_some()
        || spec.players.is_some()
        || spec.distribute.is_some()
        || !spec.constraints.is_empty()
        || !matches!(spec.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !matches!(&spec.kind,ir::TargetKind::Object(domain) if matches!(domain.kind,ir::ObjectKind::Permanent) && domain.zones==[ir::EventZone::Battlefield])
    {
        return None;
    }
    let predicate = if other {
        let F::AllOf(parts) = &spec.filter else {
            return None;
        };
        let ([F::CardType(CardType::Creature), F::Not(excluded)]
        | [F::Not(excluded), F::CardType(CardType::Creature)]) = parts.as_slice()
        else {
            return None;
        };
        if !matches!(excluded.as_ref(), F::SameObject(EventSubject)) {
            return None;
        }
        crate::compiler_combat_partition::unblocked_damage_target(TriggerSubject::AttachedObject)
    } else {
        if !matches!(spec.filter, F::CardType(CardType::Creature)) {
            return None;
        }
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    };
    Some(crate::ability_spec::one(predicate))
}

fn paid_body(
    trigger: &mut NodeTrigger,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<NodeBody> {
    use crate::UnblockedDamageAmount::{Fixed, PowerPlus};
    if !trigger.alternatives.is_empty()
        || trigger.captures.is_some()
        || announcement.modes.is_some()
        || !trigger.spec.additional_events.is_empty()
    {
        return None;
    }
    let (payer, payment, paid) = action(body)?;
    let unblocked = trigger.spec.event == Event::AttackerUnblocked;
    let from_source = trigger.spec.subject == TriggerSubject::Source;
    if unblocked
        && !from_source
        && matches!(payer, Payer::Controller)
        && announcement.targets.is_empty()
        && no_assignment(payment, false)
        && matches!(paid,Operation::Discard{players:ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(attacker)),amount:ir::Expr::Constant(1),random:true} if matches!(attacker.as_ref(),EventSubject))
    {
        trigger.spec.controller_scope = TriggerControllerScope::SourceController;
        return Some(NodeBody::from_program(
            vizier_content_magic::unblocked_assignment_and_discard::program(),
        ));
    }
    if from_source
        && unblocked
        && matches!(payer, Payer::Controller)
        && source_combat_prevention(paid)
    {
        let [victim] = announcement.targets.as_slice() else {
            return None;
        };
        let target = target(victim, false)?;
        let Fixed(amount) = damage(payment, true)? else {
            return None;
        };
        return Some(NodeBody {
            targets: vec![target],
            ..NodeBody::from_program(vizier_content_magic::attached_combat_power_damage_program::prevent_source_combat_damage_after(amount))
        });
    }
    if !no_assignment(paid, from_source) {
        return None;
    }
    let [victim] = announcement.targets.as_slice() else {
        return None;
    };
    let target = target(victim, unblocked && !from_source)?;
    let amount = damage(payment, from_source)?;
    let program = match (unblocked, payer, amount) {
        (false, Payer::Controller, PowerPlus(0)) => {
            vizier_content_magic::attached_combat_power_damage_program()
        }
        (true, Payer::AttackerController, PowerPlus(1..)) | (true, Payer::Controller, Fixed(_)) => {
            vizier_content_magic::attached_combat_power_damage_program::for_amount(amount)
        }
        _ => return None,
    };
    Some(NodeBody {
        targets: vec![target],
        ..NodeBody::from_program(program)
    })
}

pub(super) fn lower(
    lowering: &mut Lowering,
    trigger: &mut NodeTrigger,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Lowered<NodeBody> {
    let program = paid_body(trigger, announcement, body).ok_or_else(|| {
        lowering.refuse(
            "Program",
            body,
            // The catalog holds a fixed program for each paid combat action.
            NodeCapability::Engine("program of this paid combat action"),
        )
    })?;
    trigger.optional_resolution = true;
    Ok(program)
}

#[test]
fn combat_action_binds_both_payer_and_payment_result() {
    use ir::{Instruction, Program, ResultId};
    let step = || Program {
        instructions: vec![Instruction::Effect {
            result: ResultId(2),
            operation: Operation::SetTapped {
                objects: ir::ObjectSet::One(EventSubject),
                tapped: false,
            },
        }],
    };
    let pair = |player, chosen| Program {
        instructions: vec![
            Instruction::Effect {
                result: ResultId(0),
                operation: Operation::PayCost {
                    player: AbilityController,
                    optional: true,
                    cost: ir::Cost {
                        parts: vec![ir::CostPart::PlayerAction {
                            player,
                            body: step(),
                        }],
                    },
                },
            },
            Instruction::If {
                condition: ir::Condition::PaymentChosen(ResultId(chosen)),
                then: step(),
                otherwise: Program {
                    instructions: vec![],
                },
            },
        ],
    };
    assert!(action(&pair(AbilityController, 0)).is_some());
    assert!(action(&pair(AbilityController, 1)).is_none());
    assert!(
        action(&pair(
            ir::PlayerRef::ControllerOf(Box::new(EventSubject)),
            0
        ))
        .is_none()
    );
}

#[test]
fn source_combat_prevention_requires_exact_event_and_effect() {
    let reading: serde_json::Value = serde_json::from_str(r#"{"args": {"body": {"instructions": [{"args": {"operation": {"args": {"change": {"PreventDamage": "All"}}, "kind": "ModifyEvent"}, "result": 4294967294}, "kind": "Effect"}]}, "duration": "EndOfTurn", "event": {"Damage": {"grouping": "SourceRecipient", "kind": "Combat", "recipients": "Any", "source_kind": "Permanent", "sources": {"args": {"kind": "Source"}, "kind": "SameObject"}, "subject": "Recipient"}}, "limit": "UntilExpired"}, "kind": "CreateReplacement"}"#).unwrap();
    let parse = |v: serde_json::Value| serde_json::from_value::<Operation>(v).unwrap();
    assert!(source_combat_prevention(&parse(reading.clone())));
    for (path, value) in [
        ("/args/limit", serde_json::json!("NextOccurrence")),
        ("/args/event/Damage/kind", serde_json::json!("Any")),
        ("/args/event/Damage/grouping", serde_json::json!("Source")),
        ("/args/event/Damage/source_kind", serde_json::json!("Any")),
        (
            "/args/event/Damage/sources/args/kind",
            serde_json::json!("EventSubject"),
        ),
    ] {
        let mut wrong = reading.clone();
        *wrong.pointer_mut(path).unwrap() = value;
        let operation = serde_json::from_value::<Operation>(wrong).unwrap();
        assert!(!source_combat_prevention(&operation), "{path}");
    }
}

#[test]
fn optional_source_damage_lowers_only_with_bound_payment_and_target() {
    let body_value: serde_json::Value = serde_json::from_str(r#"{"instructions": [{"args": {"operation": {"args": {"cost": {"parts": [{"PlayerAction": {"body": {"instructions": [{"args": {"operation": {"args": {"additional": [], "amount": {"args": 1, "kind": "Constant"}, "preventable": true, "recipients": {"args": {"args": {"args": {"index": 0, "slot": 0}, "kind": "Target"}, "kind": "One"}, "kind": "Objects"}, "rider": null, "source": {"kind": "Source"}}, "kind": "DealDamage"}, "result": 4294967295}, "kind": "Effect"}]}, "player": {"kind": "AbilityController"}}}]}, "optional": true, "player": {"kind": "AbilityController"}}, "kind": "PayCost"}, "result": 0}, "kind": "Effect"}, {"args": {"condition": {"args": 0, "kind": "PaymentChosen"}, "otherwise": {"instructions": []}, "then": {"instructions": [{"args": {"operation": {"args": {"body": {"instructions": [{"args": {"operation": {"args": {"change": {"PreventDamage": "All"}}, "kind": "ModifyEvent"}, "result": 4294967294}, "kind": "Effect"}]}, "duration": "EndOfTurn", "event": {"Damage": {"grouping": "SourceRecipient", "kind": "Combat", "recipients": "Any", "source_kind": "Permanent", "sources": {"args": {"kind": "Source"}, "kind": "SameObject"}, "subject": "Recipient"}}, "limit": "UntilExpired"}, "kind": "CreateReplacement"}, "result": 4294967293}, "kind": "Effect"}]}}, "kind": "If"}]}"#).unwrap();
    let announcement: ir::Announcement = serde_json::from_str(r#"{"modes": null, "targets": [{"chooser": null, "constraints": [], "count": {"Exactly": {"args": 1, "kind": "Constant"}}, "distribute": null, "filter": {"args": "Creature", "kind": "CardType"}, "kind": {"Object": {"kind": "Permanent", "zones": ["Battlefield"]}}, "players": null, "slot": 0}]}"#).unwrap();
    let make_trigger = || {
        NodeTrigger::single(
            super::trigger::spec(Event::AttackerUnblocked, TriggerSubject::Source),
            true,
        )
    };
    let body: ir::Program = serde_json::from_value(body_value.clone()).unwrap();
    assert!(applies(&make_trigger(), &body));
    let lowered = paid_body(&mut make_trigger(), &announcement, &body).unwrap();
    assert_eq!(
        vizier_content_magic::attached_combat_power_damage_program::decode_source_combat_prevention(
            &lowered.program
        ),
        Some(1)
    );
    let mut missing_target = announcement.clone();
    missing_target.targets.clear();
    assert!(paid_body(&mut make_trigger(), &missing_target, &body).is_none());
    let mut wrong = body_value.clone();
    wrong["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"][0]["PlayerAction"]["body"]
        ["instructions"][0]["args"]["operation"]["args"]["preventable"] = false.into();
    let wrong: ir::Program = serde_json::from_value(wrong).unwrap();
    assert!(paid_body(&mut make_trigger(), &announcement, &wrong).is_none());
    let mut wrong = body_value.clone();
    wrong["instructions"][1]["args"]["condition"]["args"] = 1.into();
    let wrong: ir::Program = serde_json::from_value(wrong).unwrap();
    assert!(paid_body(&mut make_trigger(), &announcement, &wrong).is_none());
    let mut wrong = body_value;
    wrong["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]["event"]
        ["Damage"]["kind"] = "Any".into();
    let wrong: ir::Program = serde_json::from_value(wrong).unwrap();
    assert!(paid_body(&mut make_trigger(), &announcement, &wrong).is_none());
}
