use super::CompilePath;
use super::tests::probe_source;

const LOCK: &str = "{T}: Lock or unlock a door of target Room you control. Activate only \
                    as a sorcery.";

#[test]
fn a_door_is_locked_or_unlocked_by_one_choice_of_the_door() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Artifact", LOCK);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    result.unwrap();
}

#[test]
fn an_unlock_alone_still_has_no_instruction() {
    // It offers only the locked doors, which no read of the program gives.
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature — Spirit",
        "Whenever this creature deals combat damage to a player, unlock a locked door of up \
         to one target Room you control.",
    );
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_err());
    let audit = format!("{:?}", compiler.audit_nodes(&source));
    assert!(
        audit.contains("no instruction that unlocks a door"),
        "{audit}"
    );
}
