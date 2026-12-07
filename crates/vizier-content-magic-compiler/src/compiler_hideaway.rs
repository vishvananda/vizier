//! Hideaway is an entry trigger, independent of the separate enters-tapped rule.
use crate::{AbilityAst, AbilitySpec, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, HideawayProcedureKind, Operation, Program, ProgramKind, Register,
    ValueType,
};

pub(crate) fn hideaway(count: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::enter_draw::source_entry_effects(
            vec![EffectSpec::Hideaway {
                kind: HideawayProcedureKind::Inspect,
                count,
            }],
            Vec::new(),
        ),
        "keyword.hideaway",
        "hideaway",
    )
}

pub(crate) fn return_to_hand() -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = crate::compiler_triggers::source_death_trigger_ast(EffectSpec::Hideaway {
        kind: HideawayProcedureKind::ReturnToHand,
        count: 0,
    });
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.to_zone = None;
    Some((
        ast,
        "trigger.hideaway_return_to_hand",
        "hideaway.return_to_hand",
    ))
}

pub(super) fn primary_link(
    spec: &AbilitySpec,
    ordinal: usize,
    face: usize,
    previous: &[crate::CompiledAbility],
) -> Option<crate::AbilityLink> {
    use crate::{AbilityLink, AbilityLinkRole};
    let [EffectSpec::Hideaway { kind, .. }] = spec.effects.as_slice() else {
        return None;
    };
    match kind {
        HideawayProcedureKind::Inspect => Some(AbilityLink {
            group: u32::try_from(ordinal).ok()?,
            role: AbilityLinkRole::Exiler,
        }),
        HideawayProcedureKind::ReturnToHand => {
            let exiler = previous.iter().rev().find(|ability| {
                usize::try_from(ability.face_index).ok() == Some(face)
                    && ability.mechanic_id == "hideaway"
            })?;
            Some(AbilityLink {
                group: exiler.link?.group,
                role: AbilityLinkRole::LinkedReference,
            })
        }
    }
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Hideaway { kind, count }] = spec.effects.as_slice() else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let mode = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Hideaway),
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CandidateSelection,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: mode,
                value: i64::from(kind.tag()),
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(*count),
            },
            Operation::ApplyAction {
                kind: ActionKind::Hideaway,
                inputs: vec![player, mode, amount],
                continuation_slot: Some(0),
                item_bound: (*count).max(1),
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Hideaway { kind, count } = effect else {
        return false;
    };
    hash.bytes(b"keyword.hideaway.v1");
    hash.tag(kind.tag());
    hash.u32(u32::from(*count));
    true
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_hideaway_compiler_contract() {
        hideaway_compiles_and_renders_without_card_identity_or_implicit_tapping();
        hideaway_artifact_roundtrips_linked_trigger_programs();
        hideaway_decoder_refuses_unproven_procedures();
    }

    fn hideaway_compiles_and_renders_without_card_identity_or_implicit_tapping() {
        let base = crate::default_ruleset().unwrap();
        for (kind, count) in [("Creature", 4), ("Land", 5), ("Artifact", 2)] {
            let text = format!("Hideaway {count}");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000de01", "name":"Generic Hidden Cache", "layout":"normal", "type_line":kind, "power":"2", "toughness":"1", "oracle_text":text, "keywords":["Hideaway"]}).to_string();
            let compiled = crate::compile_oracle_fixture(&source, &base).expect("generic hideaway");
            assert_eq!(compiled.abilities.len(), 1);
            let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &rules).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }

    fn hideaway_artifact_roundtrips_linked_trigger_programs() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000de02", "name":"Generic Linked Cache", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"1",
            "oracle_text":"Hideaway 4\nThis creature enters tapped.\nWhen this creature leaves the battlefield, put the exiled card into its owner's hand.", "keywords":["Hideaway"]
        }).to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let exiler = compiled.abilities[0].link.expect("hideaway exiler");
        let reference = compiled
            .abilities
            .last()
            .unwrap()
            .link
            .expect("linked payoff");
        assert_eq!(exiler.group, reference.group);
        assert_eq!(reference.role, crate::AbilityLinkRole::LinkedReference);
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
            .render_card(decoded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&decoded.catalog).unwrap(),
            "Hideaway 4\nThis creature enters tapped.\nWhen this creature leaves the battlefield, put the exiled card into its owner's hand."
        );
        assert_eq!(vizier_rules::ActionKind::Hideaway.tag(), 217);
    }
    fn hideaway_decoder_refuses_unproven_procedures() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000de03", "name": "Generic Decoder Cache",
            "layout": "normal", "type_line": "Artifact", "oracle_text": "Hideaway 4", "keywords": ["Hideaway"]
        }).to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let program = &compiled.abilities[0].program;
        assert_eq!(
            vizier_content_magic::decode_hideaway(program),
            Some((vizier_rules::HideawayProcedureKind::Inspect, 4))
        );
        for tag in [0, 2, 3, 255] {
            let mut bad = program.clone();
            let vizier_rules::Operation::ConstInt { value, .. } = &mut bad.operations[0] else {
                panic!("mode");
            };
            *value = tag;
            assert!(vizier_content_magic::decode_hideaway(&bad).is_none());
        }
        let mut bad = program.clone();
        bad.operations.insert(0, vizier_rules::Operation::Return);
        assert!(vizier_content_magic::decode_hideaway(&bad).is_none());
        let mut bad = program.clone();
        bad.parameters[0].value_type = vizier_rules::ValueType::Object;
        assert!(vizier_content_magic::decode_hideaway(&bad).is_none());
    }
}
