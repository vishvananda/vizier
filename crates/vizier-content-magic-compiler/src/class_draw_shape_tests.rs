//! Source-blind draw shape recognition against production-compiled programs.

use crate::{
    CatalogRulesTextPolicy, DefinitionCatalog, SpellDraw, compile_catalog, compile_oracle_fixture,
    decode_spell_draw, default_ruleset,
};
use serde_json::json;

fn catalog(text: &str, keywords: &[&str], changes: &serde_json::Value) -> DefinitionCatalog {
    let mut source = json!({
        "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "name": "Template Subject",
        "layout": "normal", "mana_cost": "{1}{U}", "type_line": "Instant",
        "oracle_text": text, "keywords": keywords,
    });
    source
        .as_object_mut()
        .unwrap()
        .extend(changes.as_object().unwrap().clone());
    let ruleset = default_ruleset().unwrap();
    let card = compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    compile_catalog(
        &ruleset,
        vec![card],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap()
    .catalog
}

pub(crate) fn spell_draw_shapes_check_the_complete_program_and_controller() {
    for (text, power, toughness, damage) in [
        ("Draw a card.", None, None, None),
        (
            "Target creature gets -4/-0 until end of turn.\nDraw a card.",
            Some(-4),
            Some(0),
            None,
        ),
        (
            "Template Subject deals 3 damage to any target.\nDraw a card.",
            None,
            None,
            Some(3),
        ),
    ] {
        let mut catalog = catalog(
            text,
            &[],
            &json!({
                "type_line": "Instant", "power": null, "toughness": null, "mana_cost": "{1}{U}"
            }),
        );
        let ability = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
        assert_eq!(
            decode_spell_draw(&catalog, ability),
            Some(SpellDraw {
                count: 1,
                power,
                toughness,
                damage,
            })
        );
        let ability = catalog
            .ability(catalog.faces[0].abilities[0])
            .unwrap()
            .clone();
        let resolution = ability.programs.resolution.unwrap();
        let operations = &mut catalog.programs[resolution.index() as usize].operations;
        let tail = operations.len() - 3;
        let vizier_rules::Operation::ConstInt { value, .. } = &mut operations[tail] else {
            panic!("draw count");
        };
        *value = 2;
        assert!(
            decode_spell_draw(&catalog, &ability).is_none(),
            "two cards is a different unit"
        );
    }
    let mut catalog = catalog(
        "Template Subject deals 1 damage to any target.\nDraw a card.",
        &[],
        &json!({"type_line": "Sorcery", "power": null, "toughness": null}),
    );
    let ability = catalog
        .ability(catalog.faces[0].abilities[0])
        .unwrap()
        .clone();
    let resolution = ability.programs.resolution.unwrap();
    let program = &mut catalog.programs[resolution.index() as usize];
    let target = program.parameters[0];
    let index = program.operations.len() - 2;
    let vizier_rules::Operation::ProposeEvent { inputs, .. } = &mut program.operations[index]
    else {
        panic!("draw proposal");
    };
    inputs[0] = target;
    assert!(
        decode_spell_draw(&catalog, &ability).is_none(),
        "drawing for a target is not drawing for the controller"
    );
}
