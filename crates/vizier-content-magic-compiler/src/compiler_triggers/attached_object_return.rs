use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectSpec, PermanentType, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
    ZoneMoveDestination,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(crate) fn attached_zone_change_return(
    permanent_types: Vec<PermanentType>,
    zone_change_reason: ZoneChangeReasonFilter,
    destination: ZoneMoveDestination,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: TriggerEventKind::ZoneChange,
            step: None,
            additional_events: Vec::new(),
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason,
            object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(permanent_types)),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::MoveResolutionObject {
                object: 0,
                destination,
                entry: None,
            },
        )],
    )
}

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
        AbilityAst, EffectPrimitive, EffectSpec, ReminderPolicy, RulesTextRenderer, TriggerSubject,
        ZoneMoveDestination, build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn assert_attached_object_return_triggers_compile_and_render() {
        for (enchant, trigger, subject_type, destination, mechanic) in [
            (
                "Enchant creature you control",
                "When enchanted creature dies, return that card to the battlefield under your control.",
                crate::PermanentType::Creature,
                ZoneMoveDestination::SourceControllerBattlefield,
                "trigger.attached_creature_dies_returned_under_source_control",
            ),
            (
                "Enchant land",
                "When enchanted land dies, return that card to its owner's hand.",
                crate::PermanentType::Land,
                ZoneMoveDestination::OwnerHand,
                "trigger.attached_land_dies_returned_to_owner_hand",
            ),
            (
                "Enchant artifact",
                "When enchanted artifact is put into a graveyard, return that card to its owner's hand.",
                crate::PermanentType::Artifact,
                ZoneMoveDestination::OwnerHand,
                "trigger.attached_artifact_put_into_graveyard_returned_to_owner_hand",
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
            let ability = &compiled.abilities[1];
            assert_eq!(ability.mechanic_id, mechanic);
            let AbilityAst::TriggeredEffects {
                trigger, effects, ..
            } = &ability.ast
            else {
                panic!("zone change trigger");
            };
            assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
            assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
            assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
            assert_eq!(
                trigger.zone_change_reason,
                crate::ZoneChangeReasonFilter::Any
            );
            assert_eq!(
                trigger.object_filter,
                Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                    subject_type
                ]))
            );
            assert_eq!(
                effects.as_slice(),
                [EffectSpec::Primitive(
                    EffectPrimitive::MoveResolutionObject {
                        object: 0,
                        destination,
                        entry: None,
                    },
                )]
            );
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
            let mut invalid = catalog.clone();
            invalid
                .abilities
                .iter_mut()
                .find_map(|ability| ability.trigger.as_mut())
                .unwrap()
                .captures
                .clear();
            let report = RulesTextRenderer::new(&invalid, ReminderPolicy::None)
                .render_card(invalid.cards[0].id);
            assert!(
                !report.is_complete(),
                "missing successor capture must be refused"
            );
        }
    }
}
