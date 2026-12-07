use crate::{TargetSpecPredicate, default_ruleset};

pub(super) fn assert_tinder_wall() {
    let tinder = r#"{"oracle_id":"dd2f698c-b3b4-4dc8-9950-9be03ca7dc9e","name":"Tinder Wall","layout":"normal","mana_cost":"{G}","type_line":"Creature — Plant Wall","oracle_text":"Defender (This creature can't attack.)\nSacrifice this creature: Add {R}{R}.\n{R}, Sacrifice this creature: It deals 2 damage to target creature it's blocking.","power":"0","toughness":"3","keywords":["Defender"]}"#;
    let tinder = crate::compile_oracle_fixture(tinder, &default_ruleset().unwrap()).unwrap();
    assert_eq!(tinder.abilities.len(), 2);
    assert!(matches!(
        tinder.abilities[1].spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::CreatureBlockedBySource,
            ..
        }]
    ));
}
