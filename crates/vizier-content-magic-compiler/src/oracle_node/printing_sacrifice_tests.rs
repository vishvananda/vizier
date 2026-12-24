use super::*;

#[test]
fn original_printing_set_sacrifice_compiles_to_set_actions() {
    use super::super::CompilePath;
    let source = super::super::tests::probe_source(
        "Artifact",
        "{1}, {T}: Each nontoken permanent with a name originally printed in the Antiquities expansion is sacrificed by its controller.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetWithOriginalExpansion,
            ..
        }
    )));
    // One batch moves the whole set in one event (rule 603.10a).
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            ..
        }
    )));
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn a_set_sacrifice_follows_its_actor_and_its_choice() {
    use super::super::bindings::Resolution;
    use vizier_content_magic::simultaneous_sacrifice::{
        self, SacrificeDomain, SacrificePair, SacrificeScope,
    };
    use vizier_rules::ProgramKind;
    let parse = |players: serde_json::Value, choose: serde_json::Value| -> ir::Operation {
        serde_json::from_value(serde_json::json!({"kind":"Sacrifice","args":{
            "players":players, "choose":choose,
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},
                "kind":"Permanent","filter":{"kind":"Any"}}}
        }}))
        .unwrap()
    };
    // "You sacrifice all permanents": only the ones that you control.
    let every = parse(
        serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}}),
        serde_json::Value::Null,
    );
    let mut scope = Scope::default();
    lower_operation(&mut Lowering::default(), &mut scope, &every).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let owned = program.operations.iter().find_map(|op| {
        if let Operation::SelectMatching {
            out,
            predicate: vizier_rules::ObjectPredicate::ControlledBy(0),
            inputs,
            ..
        } = op
            && *inputs == program.parameters
        {
            Some(*out)
        } else {
            None
        }
    });
    let Some(owned) = owned else {
        panic!("{program:?}");
    };
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            inputs,
            ..
        } if *inputs == [owned]
    )));
    // "Each player sacrifices a permanent": each one chooses their own.
    let chosen = parse(
        serde_json::json!({"kind":"All"}),
        serde_json::json!({"Exactly":{"kind":"Constant","args":1}}),
    );
    let mut scope = Scope {
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &chosen).unwrap();
    let pair = SacrificePair {
        scope: SacrificeScope::Players,
        domains: [SacrificeDomain::Permanent, SacrificeDomain::Absent],
        count: 1,
    };
    assert_eq!(
        scope.emitter.finish(ProgramKind::Resolution),
        simultaneous_sacrifice::program(pair, None)
    );
}

#[test]
fn original_printing_group_is_captured_for_sacrifice() {
    use super::super::CompilePath;
    let source = super::super::tests::probe_source(
        "Artifact",
        "Whenever one or more other nontoken permanents with a name originally printed in the Arabian Nights expansion are on the battlefield, their controllers sacrifice them.\nPlayers can't cast spells or play lands with a name originally printed in the Arabian Nights expansion.",
    );
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        grammar.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0].program,
        vizier_content_magic::captured_set_sacrifice::program()
    );
    assert_eq!(card.abilities.len(), 2);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn original_printing_restriction_requires_both_actions_and_one_expansion() {
    use ir::{Change::PlayerRule, FirstPrinting, ObjectFilter, PlayerAction, PlayerRule::Prohibit};
    let spell = PlayerRule(Prohibit(PlayerAction::CastSpell {
        from: None,
        filter: ObjectFilter::NameFirstPrintedIn(FirstPrinting::ArabianNights),
    }));
    let land = PlayerRule(Prohibit(PlayerAction::PlayLand {
        from: None,
        filter: ObjectFilter::NameFirstPrintedIn(FirstPrinting::Antiquities),
    }));
    let program = super::super::player_rule::prohibited_expansion;
    assert!(program(std::slice::from_ref(&spell)).is_none());
    assert!(program(&[spell, land]).is_none());
}
