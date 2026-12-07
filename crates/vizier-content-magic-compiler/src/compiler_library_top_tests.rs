use vizier_rules::{ActionKind, Operation};

use crate::{EffectSpec, TargetSpecPredicate, compile_json_line, default_ruleset};

pub(crate) fn assert_orcish_spy_looks_at_target_library_without_reordering() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Generic Library Spy","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human Wizard","oracle_text":"{T}: Look at the top three cards of target player's library.","power":"1","toughness":"1"}"#;
    let compiled = compile_json_line(source, &ruleset).expect("library look activation");
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.spec.targets[0].predicate,
        TargetSpecPredicate::Player
    );
    assert_eq!(
        ability.spec.effects,
        vec![EffectSpec::Inspect(crate::InspectionSubject::LibraryTop {
            owner: crate::EffectPlayer::Target,
            count: 3
        })]
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            continuation_slot: None,
            item_bound: 3,
            ..
        }
    )));
    assert!(!ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            ..
        }
    )));
}
