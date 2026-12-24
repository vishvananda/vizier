use super::probe;
#[test]
fn library_selection_draw_binds_observed_and_selected_receipts() {
    use crate::oracle_node::{
        CompilePath,
        bindings::{Extent, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    let source = probe(
        "Artifact",
        "{X}, {T}: The next time you would draw a card this turn, instead look at the top X cards of your library, put all but one of them on the bottom of your library in a random order, then draw a card. X can't be 0.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(matches!(
        crate::decode_created_replacement(&card.abilities[0].program),
        Some(crate::CreatedReplacement::LibrarySelectionDraw { .. })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert!(matches!(
        crate::decode_created_replacement(program),
        Some(crate::CreatedReplacement::LibrarySelectionDraw { .. })
    ));

    let original = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Player":{"event":"Draw","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
        "duration":"EndOfTurn","limit":"NextOccurrence",
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":9,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}},
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"LookAt","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"Take","args":{"count":{"kind":"AnnouncedX"},"from":"Top","objects":{"kind":"Zone","args":{"kind":"Card","filter":{"kind":"Any"},"scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Library"}}}}}}}}}},
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"ChooseObjects","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"InZone","args":{"objects":{"kind":"Observed","args":0},"zone":"Library"}},"count":{"AsManyAsCan":{"kind":"Constant","args":1}},"constraints":[]}}}},
            {"kind":"Effect","args":{"result":10,"operation":{"kind":"ReorderLibrary","args":{"chooser":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},"objects":{"kind":"InZone","args":{"objects":{"kind":"Difference","args":{"objects":{"kind":"Observed","args":0},"excluding":{"kind":"Union","args":[{"kind":"Selected","args":1}]}}},"zone":"Library"}},"end":"Bottom","order":"Random"}}}},
            {"kind":"Effect","args":{"result":11,"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}
        ]}
    }});
    for edit in 0..5 {
        let mut input = original.clone();
        if edit == 1 {
            input["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["objects"]["args"]
                ["objects"]["args"] = 7.into();
        }
        if edit == 2 {
            input["args"]["body"]["instructions"][3]["args"]["operation"]["args"]["objects"]["args"]
                ["objects"]["args"]["excluding"]["args"][0]["args"] = 7.into();
        }
        if edit == 3 {
            input["args"]["body"]["instructions"][3]["args"]["operation"]["args"]["order"] =
                "Chosen".into();
        }
        if edit == 4 {
            input["args"]["limit"] = "UntilExpired".into();
        }
        let operation: ir::Operation = serde_json::from_value(input).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!("replacement");
        };
        let mut scope = Scope {
            created_replacement_frame: Some(true),
            final_step: true,
            extent: Extent::Whole,
            variable_x: true,
            ..Scope::default()
        };
        let result = crate::oracle_node::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
    }
}
