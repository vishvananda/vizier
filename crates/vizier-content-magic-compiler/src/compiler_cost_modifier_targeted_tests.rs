use crate::{
    StaticActivatedAbilityTargetRelation, StaticCostModifier, StaticGenericCostModification,
    StaticObjectRelation, compile_json_line, decode_static_cost_modifier, default_ruleset,
};
use vizier_content_magic::PermanentType;
use vizier_content_magic::StaticActivatedAbilitySelector;

pub(super) fn assert_targeted_activation_cost_reduction_compiles_from_oracle_text() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"70538676-2ffb-4cad-827e-b55e81088678","name":"Dwarven Mauler","layout":"normal","mana_cost":"{R}","type_line":"Creature — Dwarf Warrior","oracle_text":"Equip abilities you activate that target this creature cost {2} less to activate.","power":"2","toughness":"1"}"#;

    let compiled = compile_json_line(source, &ruleset).expect("targeted activation cost reduction");

    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(
        decode_static_cost_modifier(&compiled.abilities[0].program),
        Ok(StaticCostModifier::ActivatedAbility {
            selector: StaticActivatedAbilitySelector {
                color: None,
                permanent_type: PermanentType::Artifact,
                object_relation: StaticObjectRelation::Any,
                target_relation: StaticActivatedAbilityTargetRelation::TargetsSource,
                ability_filter: crate::StaticActivatedAbilityFilter::Equip,
            },
            modification: StaticGenericCostModification::Reduce {
                amount: 2,
                minimum_total_mana: 0,
            },
        })
    );
}

pub(super) fn assert_equip_keyword_compiles_to_a_sorcery_targeted_attachment_action() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"70538676-2ffb-4cad-827e-b55e81088679","name":"Generic Equipping Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact — Equipment","oracle_text":"Equip {4}","keywords":["Equip"]}"#;
    let compiled = compile_json_line(source, &ruleset).expect("Equip card");
    let [ability] = compiled.abilities.as_slice() else {
        panic!("one Equip ability");
    };
    assert_eq!(
        ability.spec.effects,
        vec![crate::EffectSpec::AttachSourceToTarget { optional: false }]
    );
    assert_eq!(
        ability.spec.activation.as_ref().expect("activation").timing,
        crate::ActivationTiming::Sorcery,
    );
    assert_eq!(ability.spec.targets, vec![crate::equip_target_spec()]);
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::AttachSourceToTarget,
            ..
        }
    )));
}
