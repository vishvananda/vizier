//! Operands of the battlefield discard destination replacement.
use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::{Lowered, Lowering, NodeAbility, NodeCapability};
use crate::oracle_node::{mechanic_cast, players};

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscardEvent {
    ControllerEffect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscardChange {
    OptionalOwnersLibraryTop,
}

fn event_fact(event: &ir::ReplacementEvent) -> Option<DiscardEvent> {
    if let ir::ReplacementEvent::Discard {
        players: recipients,
        causes,
        card,
        effect_only,
    } = event
        && players::is_controller(recipients)
        && causes.is_none()
        && card.is_none()
        && *effect_only
    {
        return Some(DiscardEvent::ControllerEffect);
    }
    None
}

fn change_fact(instruction: &ir::Instruction) -> Option<DiscardChange> {
    let ir::Instruction::Optional { decider, body } = instruction else {
        return None;
    };
    if !matches!(decider, ir::PlayerRef::AbilityController) {
        return None;
    }
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    if matches!(
        super::modification(instruction),
        Some(ir::EventChange::SetDestination(
            ir::Destination::OwnersLibraryTop
        ))
    ) {
        Some(DiscardChange::OptionalOwnersLibraryTop)
    } else {
        None
    }
}

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only() || event_fact(event).is_none() {
        return Err(lowering.refuse("ReplacementEvent", event, super::gaps::event(event)));
    }
    let [instruction] = body.instructions.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no body run as a discard is replaced"),
        ));
    };
    if change_fact(instruction) != Some(DiscardChange::OptionalOwnersLibraryTop) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no discard change but the optional library top"),
        ));
    }
    let program = mechanic_cast::restriction(RestrictionKind::DiscardMayTopdeck, &[]);
    if crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no stored discard replacement with these operands"),
        ));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{CompilePath, tests::probe_source};

    #[test]
    fn effect_discard_normal_catalog_and_refusals() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = probe_source(
            "Artifact",
            "You have no maximum hand size.\nIf an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard.",
        );
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert!(
            card.abilities
                .iter()
                .all(|ability| ability.spec.active_zones == [crate::AbilityZone::Battlefield])
        );
        assert!(
            card.abilities
                .iter()
                .any(|ability| crate::decode_static_restriction(&ability.program)
                    == Ok(crate::StaticRestriction::EffectDiscardMayTopdeck))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

        let original = serde_json::json!({"kind":"Replacement","args":{
            "active":"Battlefield", "event":{"Discard":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"causes":null,"card":null,"effect_only":true}},
            "body":{"instructions":[{"kind":"Optional","args":{"decider":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"SetDestination":"OwnersLibraryTop"}}},"result":0}}]}}}]}
        }});
        for edit in 0..5 {
            let mut value = original.clone();
            if edit == 1 {
                value["args"]["event"]["Discard"]["effect_only"] = false.into();
            }
            if edit == 2 {
                value["args"]["event"]["Discard"]["players"] = serde_json::json!({"kind":"All"});
            }
            if edit == 3 {
                value["args"]["body"]["instructions"][0]["args"]["decider"]["kind"] =
                    "EventSubject".into();
            }
            if edit == 4 {
                value["args"]["body"]["instructions"][0]["args"]["body"]["instructions"][0]["args"]
                    ["operation"]["args"]["change"]["SetDestination"] = "Exile".into();
            }
            let ability: ir::Ability = serde_json::from_value(value).unwrap();
            let result = super::super::lower_replacement(&mut Lowering::default(), &ability);
            assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
        }
    }
}
