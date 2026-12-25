//! Independently bound operands for the deployed player-Aura combat cursors.

use oracle_ir_grammar::model::ir;
use vizier_rules::ValueType;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::TriggerSubject;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Fact {
    DefenderLoses(i64),
    ControllerDraws(i64),
    ControllerGains(i64),
    AttachToAttacker,
}

pub(super) fn applies(scope: &Scope) -> bool {
    matches!(
        scope.pair,
        Some(TriggerSubject::AttacksAttachedPlayer | TriggerSubject::PlayerAttacksSourceController)
    )
}

pub(super) fn operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let fact = if let ir::Operation::LoseLife {
        players: ir::PlayerSet::One(ir::PlayerRef::EventOtherPlayer),
        amount: ir::Expr::Constant(amount),
    } = operation
    {
        Some(Fact::DefenderLoses(*amount))
    } else if let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(amount),
    } = operation
    {
        Some(Fact::ControllerDraws(*amount))
    } else if let ir::Operation::GainLife {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(amount),
    } = operation
    {
        Some(Fact::ControllerGains(*amount))
    } else if let ir::Operation::AttachEach {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        attachments: ir::ObjectSet::One(ir::ObjectRef::Source),
        count: None,
        each_host: false,
        hosts: ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject)),
    } = operation
    {
        scope.aura_combat_optional.then_some(Fact::AttachToAttacker)
    } else {
        None
    };
    let Some(fact) = fact else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("player Aura combat operand"),
        ));
    };
    scope.aura_combat_facts.push(fact);
    Ok(())
}

pub(super) fn finish(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Lowered<()> {
    if !applies(scope) {
        return Ok(());
    }
    let program = if scope.pair == Some(TriggerSubject::AttacksAttachedPlayer)
        && !scope.aura_combat_optional
        && scope.aura_combat_facts
            == [
                Fact::DefenderLoses(2),
                Fact::ControllerDraws(1),
                Fact::ControllerGains(2),
            ] {
        scope.emitter.parameter(ValueType::Player);
        scope.emitter.parameter(ValueType::Player);
        vizier_content_magic::attached_player_trigger_programs::attached_player_life_draw_gain_program()
    } else if scope.pair == Some(TriggerSubject::PlayerAttacksSourceController)
        && scope.aura_combat_optional
        && scope.aura_combat_facts == [Fact::AttachToAttacker]
    {
        scope.emitter.parameter(ValueType::Target);
        scope.emitter.parameter(ValueType::Player);
        vizier_content_magic::attached_player_trigger_programs::optional_attach_to_attacking_player_program()
    } else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Binding("player Aura combat continuation"),
        ));
    };
    if !scope.emitter.emit_sole_program(program) {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Binding("player Aura combat parameters"),
        ));
    }
    scope.uses_attached_object = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn archnemesis_compiles_player_combat_captures() {
        let source = serde_json::json!({
            "oracle_id": "c408717c-e07b-484f-9c81-5666595adf81",
            "name": "Archnemesis", "layout": "normal", "mana_cost": "{1}{U}{B}",
            "type_line": "Enchantment — Aura", "colors": ["B", "U"], "keywords": ["Enchant"],
            "oracle_text": "Enchant opponent\nWhenever you attack enchanted player, that player loses 2 life. You draw a card and gain 2 life.\nWhenever a player attacks you, you may attach this Aura to that player."
        }).to_string();
        let source: crate::CardSource = serde_json::from_str(&source).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        assert_eq!(card.abilities.len(), 3);
        assert_eq!(card.abilities[1].program, vizier_content_magic::attached_player_trigger_programs::attached_player_life_draw_gain_program());
        assert_eq!(card.abilities[2].program, vizier_content_magic::attached_player_trigger_programs::optional_attach_to_attacking_player_program());
        assert_eq!(
            card.abilities[1].trigger_captures.as_deref(),
            Some([crate::TriggerCapture::DefendingPlayer].as_slice())
        );
        assert_eq!(
            card.abilities[2].trigger_captures.as_deref(),
            Some([crate::TriggerCapture::AttackingPlayer].as_slice())
        );
        assert_eq!(
            card.abilities[1].spec.trigger.as_ref().unwrap().subject,
            TriggerSubject::AttacksAttachedPlayer
        );
        assert_eq!(
            card.abilities[2].spec.trigger.as_ref().unwrap().subject,
            TriggerSubject::PlayerAttacksSourceController
        );
        assert!(
            card.abilities[1]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                ))
        );
        assert!(card.abilities[2].program.operations.iter().any(|operation| matches!(operation, vizier_rules::Operation::If { then_operations, .. } if then_operations.iter().any(|action| matches!(action, vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::AttachSourceToTarget, .. })))));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn defender_grouping_requires_the_player_aura_observer() {
        use crate::TriggerObservationCondition;
        use vizier_content_magic::AttackGroupDefenders;
        let mut event: ir::EventSpec = serde_json::from_value(serde_json::json!({
            "Batch":{"count":null,"including":null,"per":"Defender", "event":{"Attack":{
                "attackers":{"kind":"Any"}, "by":{"kind":"All"},
                "defenders":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}}
            }}}
        }))
        .unwrap();
        let group = |minimum| {
            Some(TriggerObservationCondition::AttackGroup {
                minimum,
                planeswalkers: false,
                defenders: AttackGroupDefenders::Controller,
            })
        };
        // Without an enchanted player, the attacked controller is a general
        // group of one declaration.
        let trigger = super::super::event_attack::lower(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.subject, TriggerSubject::SimultaneousMatching);
        assert_eq!(trigger.spec.observation_condition, group(1));
        assert_eq!(
            trigger.captures,
            Some(vec![crate::TriggerCapture::AttackingPlayer])
        );
        let mut lowering = Lowering::default();
        lowering.enchanted_controller = Some(crate::StaticControllerScope::EnchantedPlayer);
        let trigger = super::super::event_attack::lower(&mut lowering, &event).unwrap();
        assert_eq!(
            trigger.spec.subject,
            TriggerSubject::PlayerAttacksSourceController
        );
        // A counted group is not the collector of the player Aura.
        if let ir::EventSpec::Batch { count, .. } = &mut event {
            *count = Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(2)));
        } else {
            panic!("expected batch");
        }
        let trigger = super::super::event_attack::lower(&mut lowering, &event).unwrap();
        assert_eq!(trigger.spec.subject, TriggerSubject::SimultaneousMatching);
        assert_eq!(trigger.spec.observation_condition, group(2));
        // Without the collector of the player Aura, the enchanted player is
        // the defender of a general group.
        let enchanted: ir::EventSpec = serde_json::from_value(serde_json::json!({
            "Batch":{"count":null,"including":null,"per":"Defender", "event":{"Attack":{
                "attackers":{"kind":"Any"}, "by":{"kind":"One","args":{"kind":"AbilityController"}},
                "defenders":{"Players":{"kind":"One","args":{"kind":"EnchantedBy","args":{"kind":"Source"}}}}
            }}}
        }))
        .unwrap();
        let trigger =
            super::super::event_attack::lower(&mut Lowering::default(), &enchanted).unwrap();
        assert_eq!(
            trigger.spec.observation_condition,
            Some(TriggerObservationCondition::AttackGroup {
                minimum: 1,
                planeswalkers: false,
                defenders: AttackGroupDefenders::Enchanted,
            })
        );
        assert_eq!(
            super::super::event_attack::lower(&mut lowering, &enchanted)
                .unwrap()
                .spec
                .subject,
            TriggerSubject::AttacksAttachedPlayer
        );
    }

    #[test]
    fn combat_operands_refuse_wrong_player_and_mandatory_attachment() {
        let mut scope = Scope {
            pair: Some(TriggerSubject::PlayerAttacksSourceController),
            ..Scope::default()
        };
        let mut operation: ir::Operation = serde_json::from_value(serde_json::json!({
            "kind":"AttachEach", "args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "attachments":{"kind":"One","args":{"kind":"Source"}}, "count":null,"each_host":false,
            "hosts":{"kind":"Players","args":{"kind":"One","args":{"kind":"EventSubject"}}}}
        }))
        .unwrap();
        assert!(super::operation(&mut Lowering::default(), &mut scope, &operation).is_err());
        scope.aura_combat_optional = true;
        assert!(super::operation(&mut Lowering::default(), &mut scope, &operation).is_ok());
        if let ir::Operation::AttachEach { hosts, .. } = &mut operation {
            *hosts = ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventOtherPlayer));
        } else {
            panic!("expected attachment");
        }
        assert!(super::operation(&mut Lowering::default(), &mut scope, &operation).is_err());
    }
}

#[cfg(test)]
mod truce_tests {
    use crate::oracle_node::CompilePath;
    use oracle_ir_grammar::model::ir;

    fn contains_draw(operations: &[vizier_rules::Operation]) -> bool {
        operations.iter().any(|operation| {
            if let vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            } = operation
            {
                true
            } else if let vizier_rules::Operation::ForEach { operations, .. } = operation {
                contains_draw(operations)
            } else if let vizier_rules::Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                contains_draw(then_operations) || contains_draw(else_operations)
            } else {
                false
            }
        })
    }

    #[test]
    fn tenuous_truce_compiles_attached_player_events() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "f0bf2923-aea2-4bac-b061-64bc84437ef1",
            "name": "Tenuous Truce", "layout": "normal", "mana_cost": "{1}{W}",
            "type_line": "Enchantment — Aura", "colors": ["W"], "keywords": ["Enchant"],
            "oracle_text": "Enchant opponent\nAt the beginning of enchanted opponent's end step, you and that player each draw a card.\nWhen you attack enchanted opponent or a planeswalker they control or when they attack you or a planeswalker you control, sacrifice this Aura."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        assert_eq!(card.abilities.len(), 3);
        let draw = &card.abilities[1];
        assert_eq!(
            draw.spec.trigger.as_ref().unwrap().subject,
            crate::TriggerSubject::AttachedObject
        );
        assert!(
            draw.program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::ForEach { .. }))
        );
        assert!(contains_draw(&draw.program.operations));
        let attack = &card.abilities[2];
        assert_eq!(
            attack.spec.trigger.as_ref().unwrap().subject,
            crate::TriggerSubject::AttacksAttachedOrSourcePlayer
        );
        assert!(attack.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SacrificeObject,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn player_aura_attack_directions_refuse_different_defenders() {
        let mut event: ir::EventSpec = serde_json::from_value(serde_json::json!({
            "Batch": {"count": null, "including": null, "per": "Whole", "event": {"Attack": {
                "attackers": {"kind":"Any"}, "by": {"kind":"One", "args":{"kind":"AbilityController"}},
                "defenders": {"PlayersAndPlaneswalkers": {"kind":"One", "args":{"kind":"EnchantedBy", "args":{"kind":"Source"}}}}
            }}}
        })).unwrap();
        assert_eq!(
            super::super::event_attack::attached_player_attack(&event),
            Some(super::super::event_attack::AttachedPlayerAttack::ControllerAttacksHost)
        );
        let duplicate = ir::EventSpec::AnyOf(vec![event.clone(), event.clone()]);
        let mut lowering = super::super::context::Lowering::default();
        lowering.enchanted_controller = Some(crate::StaticControllerScope::EnchantedPlayer);
        assert!(super::super::trigger::lower_event(&mut lowering, &duplicate).is_err());
        if let ir::EventSpec::Batch { event: inner, .. } = &mut event {
            if let ir::EventSpec::Attack { defenders, .. } = inner.as_mut() {
                *defenders = ir::AttackDefenders::Players(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController,
                ));
            } else {
                panic!("attack");
            }
        } else {
            panic!("batch");
        }
        assert_eq!(
            super::super::event_attack::attached_player_attack(&event),
            None
        );
    }
}
