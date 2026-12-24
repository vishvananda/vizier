//! Warp's printed alternative cost and its linked end-step payload.
use crate::{AbilityKind, EffectSpec};

#[cfg(test)]
pub(super) const GRAVEYARD: &str =
    "You may cast this card from your graveyard using its warp ability.";

pub(super) fn payload() -> vizier_rules::Program {
    use std::collections::BTreeSet;
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType,
    };
    let source = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::WarpExileSource),
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::WarpExileSource,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn schedule_plan(
    spec: &crate::AbilitySpec,
) -> Option<crate::compiler_schedule::ScheduledPlan> {
    if spec.kind == AbilityKind::Activated
        && spec.targets.is_empty()
        && spec.effects
            == [EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::WarpExileSource)),
            }]
    {
        let boundary = vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End);
        return Some(crate::compiler_schedule::ScheduledPlan::new(
            crate::compiler_schedule::schedule_linked_program(boundary, spec.kind),
            crate::compiler_schedule::DelayedTiming::Boundary(boundary),
            crate::compiler_schedule::ScheduledAction::Effect(EffectSpec::WarpExileSource),
        ));
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::GRAVEYARD;

    fn source(oracle: &str) -> String {
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007185", "name":"Generic Warp Subject", "layout":"normal", "mana_cost":"{9}", "type_line":"Artifact Creature — Robot", "oracle_text": oracle, "power":"3", "toughness":"3", "keywords":["Warp"]}).to_string()
    }

    pub(crate) fn printed_costs_compile_render_and_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for (cost, graveyard) in [
            ("{0}", false),
            ("{3}", false),
            ("{1}{G}", false),
            ("—{B}, Pay 2 life.", true),
        ] {
            let warp = if cost.starts_with('—') {
                format!("Warp{cost}")
            } else {
                format!("Warp {cost}")
            };
            let oracle = if graveyard {
                format!("{GRAVEYARD}\n{warp}")
            } else {
                warp.clone()
            };
            let source = source(&oracle);
            let compiled = crate::compile_json_line(&source, &rules).expect("warp compiles");
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id)
                    .plain_text(&pack.catalog)
                    .unwrap();
            assert_eq!(rendered, oracle);
        }
    }
    pub(crate) fn near_misses_refuse_instead_of_erasing_costs() {
        let rules = crate::default_ruleset().unwrap();
        for text in ["Warp", "Warped {3}", "Warp {3}: Draw a card."] {
            assert!(
                crate::compile_oracle_fixture(&source(text), &rules).is_err(),
                "{text}"
            );
        }
    }
}
