use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_rules::{Operation, Program};

fn compile(type_line: &str, text: &str) -> Result<Program, String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let program = card.abilities.last().unwrap().program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(program)
}

#[test]
fn concurrent_optional_damage_waits_for_all_choices() {
    let program = compile(
        "Sorcery",
        "Any player may have Node Probe deal 6 damage to them. If no one does, target player mills six cards.",
    ).unwrap();
    let loop_index = program
        .operations
        .iter()
        .position(|operation| matches!(operation, Operation::ForEach { .. }))
        .expect("choice loop");
    let damage_index = program
        .operations
        .iter()
        .position(|operation| matches!(operation, Operation::Simultaneous { .. }))
        .expect("simultaneous damage");
    assert!(loop_index < damage_index, "{program:?}");
    let Operation::ForEach { operations, .. } = &program.operations[loop_index] else {
        unreachable!()
    };
    let visit = format!("{operations:?}");
    assert!(visit.contains("Choose"), "{visit}");
    assert!(!visit.contains("ProposeEvent"), "{visit}");
    let Operation::Simultaneous { operations, .. } = &program.operations[damage_index] else {
        unreachable!()
    };
    assert!(format!("{operations:?}").contains("Damage"));
}

#[test]
fn single_willing_payment_keeps_its_existing_timing() {
    let program = compile(
        "Creature",
        "When this creature enters, any player may pay 5 life. If a player does, sacrifice this creature.",
    ).unwrap();
    assert!(
        !program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::Simultaneous { .. })),
        "{program:?}"
    );
}
