//! Printed readings of entry changes and continuous effects, each with a near
//! miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000005901", "name":"Printed Reading",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// A card chosen among looked-at library cards can enter attacking (rule
/// 508.4). An earlier sacrifice or payment is a second decision, which no
/// record holds.
#[test]
fn a_looked_at_card_enters_attacking() {
    let attack = "Whenever this creature attacks, look at the top five cards of your library. You may put a creature card with mana value 3 or less from among them onto the battlefield tapped and attacking. Put the rest on the bottom of your library in a random order.";
    assert!(compiles("Creature — Human", attack));
    let after = attack.replace(
        "attacks, look at",
        "attacks, sacrifice a land, then look at",
    );
    assert!(!compiles("Creature — Human", &after));
    let paid = attack.replace(
        "attacks, look at",
        "attacks, you may pay {1}. If you do, look at",
    );
    assert!(!compiles("Creature — Human", &paid));
}
