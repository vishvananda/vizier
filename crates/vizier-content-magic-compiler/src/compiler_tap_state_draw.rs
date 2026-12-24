//! Composes an optional target tap-state choice with a following card draw.

use std::collections::BTreeSet;

use crate::{AbilityKind, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, Operation, Program,
    ProgramKind, ProposalKind, Register, SelectorKind, ValueType,
};

pub(super) fn lower_composed_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.duration.is_some()
        || target_spec.minimum != 1
        || target_spec.maximum != 1
        || !matches!(&target_spec.predicate, TargetSpecPredicate::PermanentTypes(types) if !types.is_empty())
    {
        return None;
    }
    let [
        EffectSpec::ChooseTappedState {
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };

    Some(decision_then_draw())
}

/// A standalone tap choice owns its continuation. When a draw follows,
/// the engine can instead resume two Boolean decisions in the enclosing
/// spell. Keep the target validation and the unconditional draw (608.2b–c).
/// Only replace the exact operations emitted by the two instruction owners.
#[cfg(feature = "oracle-grammar")]
pub(crate) fn stage_draw(program: &mut Program) -> bool {
    let [target, player] = program.parameters.as_slice() else {
        return false;
    };
    if target.value_type != ValueType::Target
        || player.value_type != ValueType::Player
        || !program.captures.is_empty()
        || !matches!(program.operations.as_slice(), [
            Operation::ValidateTarget { target: checked, target_spec: 1 },
            Operation::ApplyAction { kind: ActionKind::ChooseTappedState, inputs: choice,
                continuation_slot: Some(0), item_bound: 1 },
            Operation::ConstInt { value: 1, out: count },
            Operation::ProposeEvent { kind: ProposalKind::Draw, inputs: draw },
            Operation::Return,
        ] if checked == target && choice == &[*target] && draw == &[*player, *count])
    {
        return false;
    }
    *program = decision_then_draw();
    true
}

fn decision_then_draw() -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let tap_choice = Register::new(3, ValueType::Bool);
    let untap_choice = Register::new(4, ValueType::Bool);
    let tapped = Register::new(5, ValueType::Bool);
    let untapped = Register::new(6, ValueType::Bool);
    let draw_count = Register::new(7, ValueType::Int);
    let untap_options = Register::new(8, ValueType::DecisionOptionSet);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ConstBool {
                out: untapped,
                value: false,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: tap_choice,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: tap_choice,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![target, tapped],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: vec![
                    Operation::Select {
                        out: untap_options,
                        selector: SelectorKind::BooleanOptions,
                        inputs: Vec::new(),
                        maximum: 2,
                    },
                    Operation::Choose {
                        out: untap_choice,
                        player,
                        options: untap_options,
                        kind: DecisionKind::Boolean,
                        continuation_slot: 1,
                        maximum: 1,
                    },
                    Operation::If {
                        condition: untap_choice,
                        then_operations: vec![Operation::ApplyAction {
                            kind: ActionKind::SetObjectTapped,
                            inputs: vec![target, untapped],
                            continuation_slot: None,
                            item_bound: 1,
                        }],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::ConstInt {
                out: draw_count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, draw_count],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{PermanentType, ReminderPolicy, RulesTextRenderer, default_ruleset};
    use vizier_rules::{Capability, Operation, ProposalKind};

    fn collect_resolution_steps(operations: &[Operation], steps: &mut Vec<&'static str>) {
        for operation in operations {
            match operation {
                Operation::Choose {
                    kind: DecisionKind::Boolean,
                    ..
                } => steps.push("choice"),
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    ..
                } => steps.push("tap-state"),
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                } => steps.push("draw"),
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    collect_resolution_steps(then_operations, steps);
                    collect_resolution_steps(else_operations, steps);
                }
                _ => {}
            }
        }
    }

    fn source(name: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000e502",
            "name": name,
            "layout": "normal",
            "mana_cost": "{2}{U}",
            "type_line": "Instant",
            "oracle_text": "You may tap or untap target artifact, creature, or land.\nDraw a card.",
        })
        .to_string()
    }

    pub(crate) fn optional_tap_state_choice_resolves_before_draw_for_any_card_name() {
        let ruleset = default_ruleset().expect("ruleset");
        for name in ["Twitch", "Generic Tap State Draw"] {
            let source = source(name);
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("spell compiles");
            assert_eq!(compiled.abilities.len(), 1, "{name}");
            let ability = &compiled.abilities[0];
            assert!(crate::catalog_builder::display::is_node_lowered(ability));
            assert!(matches!(
                ability.spec.targets.as_slice(),
                [target] if target.predicate == TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Artifact,
                    PermanentType::Creature,
                    PermanentType::Land,
                ])
            ));
            let mut steps = Vec::new();
            collect_resolution_steps(&ability.program.operations, &mut steps);
            assert_eq!(
                steps,
                ["choice", "tap-state", "choice", "tap-state", "draw"],
                "{name}"
            );
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::SetObjectTapped))
            );
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::CandidateSelection)
            );
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::PlayerDecision)
            );
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::DrawProposal)
            );

            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("decoded artifact");
            assert_eq!(
                crate::encode_cardpack(&loaded).expect("encoded artifact"),
                bytes
            );
            let loaded_program = loaded.catalog.abilities[0]
                .programs
                .resolution
                .and_then(|id| loaded.catalog.program(id))
                .expect("resolution program");
            assert_eq!(loaded_program, &compiled.abilities[0].program);
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).expect("rules text"),
                "You may tap or untap target artifact, creature, or land.\nDraw a card.",
                "{name}"
            );
        }
    }
}
