//! Oracle `explores` lowers to one reusable typed rule action.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[cfg(test)]
use crate::AbilityZone;
use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if !matches!(spec.effects.as_slice(), [EffectSpec::Explore]) {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    let explorer = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let targeted = matches!(spec.targets.as_slice(), [target] if target.minimum == 1 && target.maximum == 1 && target.predicate == crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![crate::PermanentType::Creature]));
    if !spec.targets.is_empty() && !targeted {
        return None;
    }
    let mut operations = Vec::new();
    if targeted {
        operations.push(Operation::ValidateTarget {
            target: explorer,
            target_spec: 1,
        });
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::Explore,
            inputs: vec![explorer, controller],
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let mut capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RevealProposal,
        Capability::ZoneMoveProposal,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::Explore),
    ]);
    if targeted {
        capabilities.insert(Capability::TargetValidation);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![explorer, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::Explore) {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::objects::EFFECT_EXPLORE);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn generic_entering_creature_explore_compiles() {
        entry_explore_decoder_checks_the_complete_program_and_trigger();
        let ruleset = crate::default_ruleset().unwrap();
        for type_line in ["Creature — Bear", "Artifact Creature — Golem"] {
            let oracle = "When this creature enters, it explores.";
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000e01",
                "name": "Generic Explorer",
                "layout": "normal",
                "mana_cost": "{2}",
                "type_line": type_line,
                "power": "1",
                "toughness": "1",
                "oracle_text": oracle,
                "keywords": ["Explore"]
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            assert_eq!(card.abilities[0].mechanic_id, "explore");
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
        }
    }

    fn entry_explore_decoder_checks_the_complete_program_and_trigger() {
        let ruleset = crate::default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000e01",
            "name": "Generic Explorer", "layout": "normal", "mana_cost": "{G}",
            "type_line": "Creature", "power": "1", "toughness": "2",
            "oracle_text": "When this creature enters, it explores.", "keywords": ["Explore"]
        });
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| ability.kind == AbilityKind::Triggered)
            .unwrap()
            .clone();
        assert!(crate::decode_enters_explore(&catalog, &ability));
        let mut other_event = ability.clone();
        other_event.trigger.as_mut().unwrap().to_zone = Some(AbilityZone::Graveyard);
        assert!(!crate::decode_enters_explore(&catalog, &other_event));
        let id = ability.programs.resolution.unwrap();
        let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
        program.operations.insert(0, Operation::Return);
        assert!(!crate::decode_enters_explore(&catalog, &ability));
    }
}
