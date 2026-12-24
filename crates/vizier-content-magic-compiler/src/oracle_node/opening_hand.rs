//! Actions in a kept opening hand (rules 103.6 and 103.6a).
//! The pregame choice orders eligible cards. No resolution or stack
//! object exists at this point.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::{NodeAbility, NodeStatic};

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
    let permission = lowering.field("body", |lowering| program(lowering, body));
    empty?;
    let Action::Optional(kind) = permission? else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Slot("optional pregame action"),
        ));
    };
    Ok(NodeAbility::Static(NodeStatic {
        zones: Some(vec![crate::AbilityZone::Hand]),
        program: crate::compiler_effects::constant_restriction_program(Vec::new(), kind),
        effects: Vec::new(),
        contribution: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// The only pregame action is beginning the game on the battlefield. A card
/// revealed from the opening hand, and the trigger that it sets up, have no
/// engine form.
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
