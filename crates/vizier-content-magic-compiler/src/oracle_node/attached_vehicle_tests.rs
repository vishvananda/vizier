use super::tests::{audit, probe_source};

#[test]
fn creature_or_vehicle_attached_pump_uses_live_creature_selector() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Flash\nEnchant creature or Vehicle\nEnchanted creature gets -3/-0.";
    let mut source = probe_source("Enchantment — Aura", text);
    source.keywords = vec!["Flash".into(), "Enchant".into()];
    let (path, node) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let target = &node
        .abilities
        .iter()
        .flat_map(|a| &a.spec.targets)
        .next()
        .unwrap()
        .predicate;
    if let crate::TargetSpecPredicate::ObjectMatching {
        predicate, inputs, ..
    } = target
    {
        assert_eq!(
            predicate,
            &vizier_rules::ObjectPredicate::Any(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                vizier_rules::ObjectPredicate::Subtype(0),
            ])
        );
        assert_eq!(
            inputs,
            &[crate::TargetSpecPredicateInput::Subtype("Vehicle".into())]
        );
    } else {
        panic!("unexpected enchant target: {target:?}");
    }
    let static_ability = node
        .abilities
        .iter()
        .find(|a| a.static_selector.is_some())
        .unwrap();
    let selector = static_ability.static_selector.as_ref().unwrap();
    assert!(selector.attached_to_source());
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert!(static_ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::ModifyPowerToughness,
            ..
        }
    )));
    assert!(static_ability.display.is_some());
}

// A noncreature has no power or toughness (rule 208.3), so a pump of any
// permanent host is the pump of that host while it is a creature.
#[test]
fn a_pump_of_any_permanent_host_applies_to_a_creature_host() {
    for text in [
        "Enchant artifact or land\nEnchanted permanent gets -3/-0.",
        "Enchant permanent\nEnchanted permanent gets +2/+2.",
    ] {
        let rows = audit("Enchantment — Aura", text);
        assert!(rows[1].admitted(), "{text}: {:?}", rows[1].refusals);
    }
}
