//! A Case solves at the beginning of its controller's end step if both
//! the printed condition and the unsolved test hold (rules 719.3, 603.4).
use super::condition_frame::{self, Frame};
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility, NodeBody, NodeTriggered};
use super::group::{self, GroupKind, NodeGroup, NodePart, PartRole};
use super::trigger::NodeTrigger;
use crate::{
    EffectCondition, SourceTapCondition, TriggerConditionSpec, TriggerControllerScope, TriggerStep,
};
use oracle_ir_grammar::model::ir;

/// A permanent count keeps its own encoding. Another test is a program that
/// reads the game at both checks of the intervening "if" (rule 603.4).
fn solve_condition(lowering: &mut Lowering, condition: &ir::Condition) -> Lowered<EffectCondition> {
    if let Some(count) = lowering.trial(|lowering| super::scoped::case_count(lowering, condition)) {
        return Ok(count);
    }
    let frame = Frame {
        slot: "static condition",
        general: true,
        source: false,
        subject_is_source: false,
        step_player: false,
        event_object: false,
        event_object_present: false,
        live: false,
        event_spell: false,
        source_attacked: false,
    };
    condition_frame::lower(lowering, condition, frame)
        .map(|program| EffectCondition::Program(Box::new(program)))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    abilities: &[ir::Ability],
) -> Lowered<NodeAbility> {
    let guard = lowering.field("condition", |lowering| solve_condition(lowering, condition));
    let solved = lowering.each("abilities", abilities, |lowering, child| {
        let mut node = frame::lower_ability(lowering, child)?;
        // The face binder requires the entire Solved ability on one line.
        if let NodeAbility::Group(group) = &node && let Some(joined) = group.joined_player_rule() {
            node = joined;
        }
        if !matches!(&node, NodeAbility::Activated(activated) if activated.keyword.is_none() && !activated.equip)
            && !matches!(&node, NodeAbility::Triggered(_))
            && !matches!(&node, NodeAbility::Static(ability) if ability.grant.is_none())
        {
            return Err(lowering.refuse("Ability", child, NodeCapability::Engine("a Solved ability of another ability kind")));
        }
        Ok(group::part(node, PartRole::Solved))
    });
    let mut spec = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    spec.intervening_condition = Some(TriggerConditionSpec::CaseUnsolved(Box::new(guard?)));
    let solve = NodeAbility::Triggered(Box::new(NodeTriggered {
        trigger: NodeTrigger::single(spec, true),
        condition: None,
        body: NodeBody::from_program(vizier_content_magic::case_program::solve()),
        zones: None,
    }));
    let [solved] = solved?.try_into().map_err(|_: Vec<NodePart>| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("one Solved ability"),
        )
    })?;
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Case,
        keyword: "",
        listed: false,
        parts: vec![NodePart::new(solve, "case.to_solve", "case.solve"), solved],
        declaration: None,
        catalog: None,
    })))
}

#[cfg(test)]
mod tests {
    use crate::TriggerConditionSpec;
    use crate::oracle_node::CompilePath;

    #[test]
    fn solved_ability_is_gated_by_an_intervening_permanent_count() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let text = "You may play an additional land on each of your turns.\nTo solve — You control seven or more lands.\nSolved — You may look at the top card of your library any time, and you may play lands and cast creature and enchantment spells from the top of your library.";
        let source = |text: &str| {
            serde_json::from_value(serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000a719",
                "name":"Library Case", "layout":"case", "mana_cost":"{3}{G}", "type_line":"Enchantment — Case",
                "oracle_text":text,"keywords":["Solved"],
            })).unwrap()
        };
        let (path, card) = compiler.compile_with_path(&source(text), &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let [first, solve, solved] = card.abilities.as_slice() else {
            panic!("unexpected Case abilities")
        };
        assert!(!first.solved && !solve.solved && solved.solved);
        assert_eq!(solve.source, text.lines().nth(1).unwrap());
        assert_eq!(solved.source, text.lines().nth(2).unwrap());
        assert_eq!(solve.program, vizier_content_magic::case_program::solve());
        assert_eq!(
            solve.condition_program,
            Some(vizier_content_magic::case_program::count_condition(
                crate::PermanentType::Land.runtime_bit(),
                7
            ))
        );
        assert!(matches!(
            solve.spec.trigger.as_ref().unwrap().intervening_condition,
            Some(TriggerConditionSpec::CaseUnsolved(_))
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        // Another count is a condition program, not the permanent count.
        for other in [
            text.replace("seven or more lands", "seven or more tapped lands"),
            text.replace("seven or more lands", "seven or more Forests"),
            text.replace(
                "You control seven or more lands",
                "Three or more creatures attacked this turn",
            ),
        ] {
            let (path, result) = compiler.compile_with_path(&source(&other), &rules);
            assert_eq!(path, CompilePath::Node, "{other}");
            let card = result.unwrap();
            assert!(
                matches!(
                    card.abilities[1]
                        .spec
                        .trigger
                        .as_ref()
                        .unwrap()
                        .intervening_condition
                        .as_ref(),
                    Some(TriggerConditionSpec::CaseUnsolved(condition))
                        if matches!(condition.as_ref(), crate::EffectCondition::Program(_))
                ),
                "{other}"
            );
            assert!(card.abilities[1].condition_program.is_some(), "{other}");
        }
    }
}
