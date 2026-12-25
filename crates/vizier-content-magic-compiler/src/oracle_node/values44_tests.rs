//! Tests of protection from colors that another object or a set of permanents
//! has (rules 105.2 and 702.16a).

use super::CompilePath;
use super::tests::probe_source;
use crate::OracleGrammarCompiler;
use vizier_content_magic::StaticOperation;

fn compile(type_line: &str, text: &str) -> (CompilePath, Result<crate::CompiledCard, String>) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    (path, result.map_err(|coverage| format!("{coverage:?}")))
}

/// Whether the static protection reads the permanents, for each contribution.
fn shared(type_line: &str, text: &str) -> Vec<bool> {
    let (path, result) = compile(type_line, text);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    result
        .unwrap()
        .abilities
        .iter()
        .filter_map(|ability| {
            if let Ok(StaticOperation::ProtectionFromSharedColors { among_controlled }) =
                vizier_content_magic::decode_static_operation(&ability.program)
            {
                Some(among_controlled)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_static_protection_reads_the_colors_of_its_recipient_or_of_the_permanents() {
    let own = "Each creature has protection from each of its colors.";
    assert_eq!(shared("Enchantment", own), [false]);
    let among = "This creature has protection from each color among permanents you control.";
    assert_eq!(shared("Creature — Spirit", among), [true]);
}

#[test]
fn a_protection_that_a_resolution_gives_reads_the_colors_of_one_object_once() {
    for text in [
        "{T}: Choose target permanent you control. Creatures you control gain protection from each of that permanent's colors until end of turn.",
        "When an opponent casts a creature spell, if this permanent is an enchantment, it becomes a 4/4 Giant creature with protection from each of that spell's colors.",
    ] {
        let (path, result) = compile("Enchantment", text);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    }
}

#[test]
fn another_color_set_is_still_refused() {
    let text =
        "This creature has protection from each color among permanents your opponents control.";
    let (_, result) = compile("Creature — Spirit", text);
    assert!(result.is_err(), "accepted {text}");
}
