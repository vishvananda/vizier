//! Accepted readings and near misses of events, replacements and payments.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// The revealed cards of a planar deck: planeswalk to planes of them or put
/// one on top (rules 701.31 and 901.3).
#[test]
fn revealed_planar_cards_are_planeswalked_to_or_put_back() {
    for (type_line, text) in [
        (
            "Phenomenon",
            "When you encounter Node Probe, reveal cards from the top of your planar deck until \
             you reveal two plane cards. Simultaneously planeswalk to both of them. Put all \
             other cards revealed this way on the bottom of your planar deck in any order.",
        ),
        (
            "Phenomenon",
            "When you encounter Node Probe, reveal cards from the top of your planar deck until \
             you reveal three plane cards. Put a plane card from among them on top of your \
             planar deck, then put the rest of the revealed cards on the bottom in a random \
             order.",
        ),
        (
            "Plane — Dominaria",
            "Whenever chaos ensues, reveal cards from the top of your planar deck until you \
             reveal a plane card. Planeswalk to it, except don't planeswalk away from any \
             plane. Put the rest of the revealed cards on the bottom of your planar deck in \
             any order.",
        ),
    ] {
        compiles(type_line, text).unwrap();
    }
}
