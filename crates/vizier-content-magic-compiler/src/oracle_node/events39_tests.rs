//! The permanent that grants an ability, as an object of that ability, and the
//! near misses that stay refused.
use super::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let mut source = super::tests::probe_source(type_line, text);
    source.name = "Test Torch".into();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// Rule 201.5a: the name in a granted ability is the granting permanent.
#[test]
fn an_activated_ability_acts_with_the_permanent_that_grants_it() {
    for text in [
        "Equipped creature has \"{T}, Sacrifice Test Torch: Test Torch deals 2 \
         damage to any target.\"\nEquip {1}",
        "Equipped creature has \"{T}: Put an aim counter on Test Torch.\"\nEquip {1}",
    ] {
        let card =
            compile("Artifact — Equipment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(card.abilities.iter().any(|ability| {
            vizier_content_magic::granting_object::parameter(&ability.program).is_some()
        }));
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// Rule 201.5a: a granted trigger names the granting permanent too.
#[test]
fn a_granted_trigger_names_its_grantor() {
    let text = "Equipped creature has \"Whenever this creature attacks, put a charge \
                counter on Test Torch.\"\nEquip {1}";
    let card =
        compile("Artifact — Equipment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    assert!(card.abilities.iter().any(|ability| {
        vizier_content_magic::granting_object::parameter(&ability.program).is_some()
    }));
}

/// Rule 201.5a: after the cost unattaches its grantor, "it" is the grantor.
#[test]
fn it_after_the_grantor_is_unattached_is_the_grantor() {
    let text = "Equipped creature has \"{T}, Unattach Test Torch: It deals 1 damage \
                to any target. Return Test Torch to its owner's hand.\"\nEquip {2}";
    let card = compile("Artifact — Equipment", text).unwrap();
    // The record of the source holds the grantor before the damage.
    let dealt_by_the_grantor = card.abilities.iter().any(|ability| {
        ability.program.operations.windows(4).any(|steps| {
            matches!(steps, [
                vizier_rules::Operation::Query {
                    out,
                    kind: vizier_rules::QueryKind::GrantingObject,
                    ..
                },
                vizier_rules::Operation::Capture { value, .. },
                vizier_rules::Operation::ConstInt { .. },
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                },
            ] if out == value)
        })
    });
    assert!(dealt_by_the_grantor, "{:?}", card.abilities);
}

/// Rules 509.3a and 509.3d: a subtype test of the other creature, and "a
/// creature blocks this creature" as this creature becoming blocked. A test
/// against a number of the source stays refused: the observer has no source.
#[test]
fn a_block_pair_is_observed_from_the_side_of_the_source() {
    for text in [
        "Whenever this creature becomes blocked by a nonartifact, non-Dragon creature, draw a card.",
        "Whenever a creature blocks this creature, that creature gets -1/-1 until end of turn.",
    ] {
        assert!(compile("Creature — Dragon", text).is_ok(), "{text}");
    }
    let text =
        "Whenever this creature becomes blocked by a creature with lesser power, draw a card.";
    assert!(compile("Creature — Dragon", text).is_err());
}

/// Rule 603.2: the ability that waits for the spell is linked to the mana
/// ability, and it is no ability of the permanent.
#[test]
fn a_spending_trigger_is_a_linked_ability_of_the_mana_ability() {
    let text = "{T}: Add {G}. When you spend this mana to cast a Dragon creature spell, \
                you gain 2 life.";
    let card = compile("Creature — Dragon Druid", text).unwrap_or_else(|error| panic!("{error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        catalog
            .linked_ability_with_role(ability.id, vizier_content_magic::MANA_SPENT_LINK_ROLE)
            .is_some()
    }));
}
