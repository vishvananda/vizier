#![cfg(feature = "oracle-grammar")]

use vizier_content_magic_compiler::{
    AbilityKind, ActivationSourceDisposition, ManaColor, ManaKind, ManaSymbol,
    OracleGrammarCompiler, default_ruleset,
};

fn oracle_grammar() -> &'static OracleGrammarCompiler {
    OracleGrammarCompiler::shared().expect("fixture Oracle Grammar")
}

const SOURCE: &str = r#"{"oracle_id":"d16d2451-1c21-4a6b-8a4a-40ac8cd9fe08","name":"Apprentice Wizard","layout":"normal","mana_cost":"{1}{U}{U}","type_line":"Creature — Human Wizard","oracle_text":"{U}, {T}: Add {C}{C}{C}.","power":"0","toughness":"1","keywords":[],"set":"DRK","collector_number":"21"}"#;

#[test]
fn apprentice_wizard_has_exact_typed_mana_contract() {
    let ruleset = default_ruleset().expect("default ruleset");
    let compiled = oracle_grammar()
        .compile_json_line(SOURCE, &ruleset)
        .expect("Apprentice Wizard compiles");

    assert_eq!(
        compiled.card.oracle_id,
        "d16d2451-1c21-4a6b-8a4a-40ac8cd9fe08"
    );
    assert_eq!(compiled.card.name, "Apprentice Wizard");
    assert_eq!(compiled.card.faces.len(), 1);
    let face = &compiled.card.faces[0];
    assert_eq!(face.mana_symbols, ["1", "U", "U"]);
    assert_eq!(face.type_line.supertypes, Vec::<String>::new());
    assert_eq!(face.type_line.card_types, ["Creature"]);
    assert_eq!(face.type_line.subtypes, ["Human", "Wizard"]);
    assert_eq!(face.power.as_deref(), Some("0"));
    assert_eq!(face.toughness.as_deref(), Some("1"));

    assert_eq!(compiled.abilities.len(), 1);
    let ability = &compiled.abilities[0];
    assert_eq!(ability.spec.kind, AbilityKind::Activated);
    assert!(ability.spec.additional_costs.is_empty());
    assert!(ability.spec.targets.is_empty());
    assert!(ability.spec.resolution_sacrifice.is_none());
    let activation = ability.spec.activation.as_ref().expect("mana activation");
    assert_eq!(
        activation
            .mana_cost
            .as_ref()
            .expect("blue activation cost")
            .symbols,
        [ManaSymbol::Kind(ManaKind::Blue)]
    );
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        ActivationSourceDisposition::None
    );
    assert!(activation.source_counter_cost.is_none());
    assert!(activation.mana_ability);
    assert!(activation.mana_kind_choices.is_empty());
    // The ability resolves as its cost is paid (rule 605.3a) and adds three
    // colorless mana in one addition.
    assert_eq!(
        ability.program.kind,
        vizier_rules::ProgramKind::ActivatedCost
    );
    assert!(matches!(
        ability.program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value: kind, .. },
            vizier_rules::Operation::ConstInt { value: 3, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddResource,
                ..
            },
            vizier_rules::Operation::Return,
        ] if *kind == ManaColor::Colorless as i64
    ));
}
