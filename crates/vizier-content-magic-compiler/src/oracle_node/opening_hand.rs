//! Actions in a kept opening hand (rules 103.6, 103.6a and 103.6b).
//! The pregame choice orders eligible cards. No resolution or stack
//! object exists at this point. A reveal creates a delayed trigger (603.7g),
//! which is lowered as any other watcher of the next such event.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::delayed::created_trigger;
use super::{NodeAbility, NodeStatic, group};

pub(super) fn lower(
    lowering: &mut Lowering,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let empty = lowering.field("announcement", |lowering| {
        if announcement.targets.is_empty() && announcement.modes.is_none() {
            Ok(())
        } else {
            Err(lowering.refuse(
                "Announcement",
                announcement,
                NodeCapability::Slot("pregame action without announcement"),
            ))
        }
    });
    if let Some(reveal) = revealed(body) {
        empty?;
        return lowering.field("body", |lowering| reveal_ability(lowering, reveal));
    }
    let permission = lowering.field("body", |lowering| program(lowering, body));
    empty?;
    let Action::Optional(kind) = permission? else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Slot("optional pregame action"),
        ));
    };
    Ok(hand_rule(Vec::new(), kind))
}

fn hand_rule(values: Vec<i64>, kind: RestrictionKind) -> NodeAbility {
    NodeAbility::Static(NodeStatic {
        zones: Some(vec![crate::AbilityZone::Hand]),
        program: crate::compiler_effects::constant_restriction_program(values, kind),
        effects: Vec::new(),
        contribution: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

/// The instructions that follow "you may reveal this card from your opening
/// hand. If you do", when the body has exactly that form.
fn revealed(body: &ir::Program) -> Option<&ir::Program> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body: action,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Reveal {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                },
            ..
        },
    ] = action.instructions.as_slice()
    else {
        return None;
    };
    (paid.0 == result.0 && otherwise.instructions.is_empty()).then_some(then)
}

/// The permission in the hand and the watcher that a reveal creates.
fn reveal_ability(lowering: &mut Lowering, then: &ir::Program) -> Lowered<NodeAbility> {
    // The watcher is created outside a resolution. It is admitted as the one
    // that a resolving triggered ability creates, which has no modes and no
    // announcement.
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let [instruction] = then.instructions.as_slice() else {
        return Err(lowering.refuse("Program", then, NodeCapability::Engine(REVEAL_GAP)));
    };
    let each_opponent = if let ir::Instruction::Effect {
        operation: operation @ ir::Operation::CreateDelayedTrigger { .. },
        ..
    } = instruction
    {
        created_trigger::waiting(lowering, &mut scope, operation)?;
        0
    } else if let Some(operation) = first_spell_watch(instruction) {
        created_trigger::lower(lowering, &mut scope, &operation)?;
        1
    } else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(REVEAL_GAP),
        ));
    };
    // The program that creates the watcher in a resolution is not used: the
    // engine creates it as the player reveals the card.
    let Some(watcher) = scope.scheduled.take() else {
        return Err(lowering.refuse("Program", then, NodeCapability::Engine(REVEAL_GAP)));
    };
    let rule = hand_rule(vec![each_opponent], RestrictionKind::RevealFromOpeningHand);
    Ok(group::printed_parts(vec![
        group::part(rule, group::PartRole::Printed),
        *watcher,
    ]))
}

/// "When each opponent casts their first spell of the game": one watcher of
/// an opponent's next spell, which the engine creates for each opponent.
fn first_spell_watch(instruction: &ir::Instruction) -> Option<ir::Operation> {
    let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    let mut watch = operation.clone();
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::Indefinite,
        once: true,
        intervening_if: None,
        ..
    } = &mut watch
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::Any,
    } = event.as_mut()
    else {
        return None;
    };
    if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding.0)
    {
        return None;
    }
    *players = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
    Some(watch)
}

/// The pregame actions are beginning the game on the battlefield and a reveal
/// that creates one delayed trigger.
const REVEAL_GAP: &str = "pregame action other than beginning the game on the battlefield";

enum Action {
    Direct(RestrictionKind),
    Optional(RestrictionKind),
}

fn program(lowering: &mut Lowering, body: &ir::Program) -> Lowered<Action> {
    let [instruction] = body.instructions.as_slice() else {
        return Err(lowering.refuse("Program", body, NodeCapability::Engine(REVEAL_GAP)));
    };
    lowering.field("instructions", |lowering| {
        lowering.at(PathStep::Index(0), |lowering| {
            if let ir::Instruction::Effect { operation, .. } = instruction {
                return lowering.field("operation", |lowering| action(lowering, operation));
            }
            if let ir::Instruction::Optional {
                decider: ir::PlayerRef::AbilityController,
                body,
            } = instruction
                && let Action::Direct(kind) =
                    lowering.field("body", |lowering| program(lowering, body))?
            {
                return Ok(Action::Optional(kind));
            }
            Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(REVEAL_GAP),
            ))
        })
    })
}

fn action(lowering: &mut Lowering, operation: &ir::Operation) -> Lowered<Action> {
    let ir::Operation::BeginOnBattlefield {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        flags,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(REVEAL_GAP)));
    };
    lowering.field("flags", |lowering| {
        if let ir::Operand::List(items) = flags.as_ref()
            && let [
                ir::Operand::Term {
                    family,
                    form,
                    operands,
                },
            ] = items.as_slice()
            && family == "EnterFlag"
            && form == "EntersNormally"
            && operands.is_empty()
        {
            Ok(Action::Direct(RestrictionKind::BeginGameOnBattlefield))
        } else {
            Err(lowering.refuse(
                "Operand",
                flags,
                NodeCapability::Engine("pregame entry with counters or other states"),
            ))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn normal_opening_entry_is_an_optional_hand_permission() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000001036",
            "name":"Initial Relic", "layout":"normal", "mana_cost":"{4}", "type_line":"Artifact",
            "oracle_text":vizier_content_magic::OPENING_BATTLEFIELD_TEXT,
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let [permission] = card.abilities.as_slice() else {
            panic!("one opening permission")
        };
        assert!(vizier_content_magic::is_opening_battlefield_program(
            &permission.program
        ));
        assert_eq!(permission.spec.active_zones, [crate::AbilityZone::Hand]);
        assert!(permission.spec.effects.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn a_direct_entry_another_actor_or_other_flags_cannot_acquire_the_choice() {
        let enter = |actor, form: &str| ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: ir::Operation::BeginOnBattlefield {
                    actor,
                    flags: Box::new(ir::Operand::List(vec![ir::Operand::Term {
                        family: "EnterFlag".into(),
                        form: form.into(),
                        operands: vec![],
                    }])),
                },
            }],
        };
        let chooser = |body| ir::Program {
            instructions: vec![ir::Instruction::Optional {
                decider: ir::PlayerRef::AbilityController,
                body,
            }],
        };
        let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        let normal = enter(controller.clone(), "EntersNormally");
        let announcement = ir::Announcement {
            targets: Vec::new(),
            modes: None,
        };
        assert!(
            lower(
                &mut Lowering::default(),
                &announcement,
                &chooser(normal.clone())
            )
            .is_ok()
        );
        for bad in [
            normal.clone(),
            chooser(chooser(normal)),
            chooser(enter(ir::PlayerSet::All, "EntersNormally")),
            chooser(enter(controller, "Tapped")),
        ] {
            assert!(lower(&mut Lowering::default(), &announcement, &bad).is_err());
        }
    }
}
