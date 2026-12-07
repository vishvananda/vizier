use crate::{EffectSpec, GrantedKeyword, compile_json_line, default_ruleset};
use vizier_content_magic::StaticOperation;

pub(crate) fn bestow_aura_preserves_its_attached_flying_grant_with_intrinsic_flying() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007108","name":"Generic Bestow Flyer","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Enchantment Creature — Demon","oracle_text":"Bestow {3}{B}{B} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nFlying\nAt the beginning of your upkeep, you lose 1 life.\nEnchanted creature gets +3/+3 and has flying.","power":"3","toughness":"3","keywords":["Flying","Bestow"]}"#;
    let compiled = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("Bestow card compiles");
    let attached = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::StaticPowerToughness {
                    selector,
                    power: 3,
                    toughness: 3,
                    keyword: Some(GrantedKeyword::Flying),
                }] if selector.attached_to_source()
            )
        })
        .expect("attached pump and flying effect");

    assert_eq!(
        crate::decode_static_operations(&attached.program),
        Ok(vec![StaticOperation::ModifyPowerToughness {
            power: 3,
            toughness: 3,
            keyword: Some(GrantedKeyword::Flying),
        }])
    );
}
