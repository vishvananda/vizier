use crate::{
    AbilityZone, EffectPrimitive, EffectSpec, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter, ZoneMoveDestination,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(crate) fn lower_trigger(spec: &crate::AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if trigger.subject != TriggerSubject::AttachedObject
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::DiesOrExiled
    {
        return None;
    }
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    lower(effect)
}

pub(crate) fn lower(effect: &EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(EffectPrimitive::MoveResolutionObject {
            object: 0,
            destination: ZoneMoveDestination::SourceControllerBattlefield,
            entry: None,
        })
    ) {
        return None;
    }

    let object = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let target = Register::new(3, ValueType::Target);
    let battlefield = Register::new(4, ValueType::Region);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, battlefield, controller],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower;
    use vizier_rules::{Operation, ProposalKind};
    pub(crate) fn captured_zone_change_object_returns_to_the_source_controllers_battlefield() {
        let program = lower(&EffectSpec::Primitive(
            EffectPrimitive::MoveResolutionObject {
                object: 0,
                destination: ZoneMoveDestination::SourceControllerBattlefield,
                entry: None,
            },
        ))
        .expect("attached return effect");
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::AsTarget { .. },
                Operation::ResolveRegion {
                    kind: vizier_rules::RegionKind::Battlefield,
                    owner: None,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
                Operation::Return,
            ]
        ));
    }
    use crate::{
        EffectPrimitive, EffectSpec, ReminderPolicy, RulesTextRenderer, ZoneMoveDestination,
        build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn assert_attached_object_return_triggers_compile_and_render() {
        for (enchant, trigger) in [
            (
                "Enchant creature you control",
                "When enchanted creature dies, return that card to the battlefield under your control.",
            ),
            (
                "Enchant land",
                "When enchanted land dies, return that card to its owner's hand.",
            ),
            (
                "Enchant artifact",
                "When enchanted artifact is put into a graveyard, return that card to its owner's hand.",
            ),
        ] {
            let oracle_text = format!("{enchant}\n{trigger}");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000a93",
                "name": "Generic Returning Aura",
                "layout": "normal",
                "mana_cost": "{2}{G}",
                "type_line": "Enchantment — Aura",
                "keywords": ["Enchant"],
                "oracle_text": oracle_text,
            })
            .to_string();
            let rules = default_ruleset().expect("ruleset");
            let compiled = compile_json_line(&source, &rules).expect("Aura compiles");
            let linked =
                ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("linked");
            let catalog = build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
            let definition = loaded
                .catalog
                .abilities
                .iter()
                .find(|ability| ability.trigger.is_some())
                .unwrap();
            assert_eq!(
                definition.trigger.as_ref().unwrap().captures,
                [crate::TriggerCapture::ZoneChangeSuccessor]
            );
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
        }
    }
}
