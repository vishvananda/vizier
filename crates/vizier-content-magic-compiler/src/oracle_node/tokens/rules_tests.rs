use super::super::{Lowering, recipe};
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};

fn definition(kind: &str) -> Value {
    let controller = json!({"kind":"One","args":{"kind":"AbilityController"}});
    let mana = |n| json!({"Mana":[{"Generic":n}]});
    let sacrifice =
        json!({"Sacrifice":{"objects":{"kind":"One","args":{"kind":"Source"}},"choose":null}});
    let target = json!({"slot":0,"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
        "count":{"Exactly":{"kind":"Constant","args":1}},"players":null,"distribute":null,
        "constraints":[],"chooser":null,"filter":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":controller}]}});
    let draw =
        json!({"kind":"Draw","args":{"players":controller,"amount":{"kind":"Constant","args":1}}});
    let colors: Vec<Value> = ["White", "Blue", "Black", "Red", "Green"]
        .iter()
        .map(|color| json!({"Amount":{"color":color,"amount":{"kind":"Constant","args":1}}}))
        .collect();
    let (parts, operation, targets, sorcery) = match kind {
        "Map" => (
            vec![mana(1), json!("TapSymbol"), sacrifice],
            json!({"kind":"Keyword","args":{
            "actor":controller,"action":{"Explore":{"object":{"kind":"Target","args":{"slot":0,"index":0}},"times":null}}}}),
            vec![target],
            true,
        ),
        "Clue" => (vec![mana(2), sacrifice], draw, vec![], false),
        "Food" => (
            vec![mana(2), json!("TapSymbol"), sacrifice],
            json!({"kind":"GainLife","args":{
            "players":controller,"amount":{"kind":"Constant","args":3}}}),
            vec![],
            false,
        ),
        "Blood" => (
            vec![
                mana(1),
                json!("TapSymbol"),
                json!({"Discard":{"count":{"kind":"Constant","args":1},"filter":{"kind":"Any"},"random":false}}),
                sacrifice,
            ],
            draw,
            vec![],
            false,
        ),
        "Treasure" => (
            vec![json!("TapSymbol"), sacrifice],
            json!({"kind":"AddMana","args":{
            "players":controller,"mana":{"ChooseOne":colors},"restriction":null}}),
            vec![],
            false,
        ),
        "Powerstone" => (
            vec![json!("TapSymbol")],
            json!({"kind":"AddMana","args":{
            "players":controller,"mana":{"Amount":{"color":"Colorless","amount":{"kind":"Constant","args":1}}},
            "restriction":{"Not":{"CastSpell":{"kind":"Not","args":{"kind":"CardType","args":"Artifact"}}}}}}),
            vec![],
            false,
        ),
        _ => panic!("unknown test recipe"),
    };
    json!({"name":"FromSubtypes","colors":[],"chosen_color":false,"chosen_creature_type":false,
        "supertypes":[],"card_types":["Artifact"],"subtypes":[kind],"power_toughness":null,"abilities_of":null,
        "abilities":[{"kind":"Activated","args":{"origin":"Ordinary","cost":{"parts":parts},
            "limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":sorcery},
            "announcement":{"targets":targets,"modes":null},"body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":operation}}]}}}]})
}

fn lower(value: Value) -> Option<crate::TokenSpec> {
    let definition: ir::TokenDefinition = serde_json::from_value(value).unwrap();
    recipe(
        &mut Lowering::default(),
        &ir::TokenWords::Rules,
        &ir::TokenRecipe::Defined(definition),
    )
    .ok()
}

/// Lower as a card does: with the ruleset and the quoted text.
fn lower_quoted(value: Value) -> crate::TokenSpec {
    let definition: ir::TokenDefinition = serde_json::from_value(value).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let display = crate::SourceDisplay {
        tokens: vec![crate::SourceToken::Fixed(
            vizier_content_magic::RulesTextToken::Text("Create a token with \"Text.\"".into()),
        )],
    };
    let get_display = || Some(&display);
    let mut lowering = Lowering::default();
    lowering.ruleset = Some(&rules);
    lowering.display = Some(&get_display);
    recipe(
        &mut lowering,
        &ir::TokenWords::Rules,
        &ir::TokenRecipe::Defined(definition),
    )
    .unwrap()
}

/// The token has its written mana ability, which lacks the restriction of
/// rule 111.10, and it is not the token of that rule.
fn assert_unrestricted(token: &crate::TokenSpec, predefined: &crate::TokenSpec) {
    let [crate::AbilityAst::ActivatedEffects { activation, .. }] = token.abilities.as_slice()
    else {
        panic!("one activated ability");
    };
    assert!(activation.taps_source);
    assert!(activation.mana_spend_restrictions.is_empty());
    assert_eq!(token.subtypes, predefined.subtypes);
    assert_ne!(token.abilities, predefined.abilities);
    assert_ne!(
        crate::token_key::TokenKey::new(token),
        crate::token_key::TokenKey::new(predefined)
    );
}

#[test]
fn mutagen_requires_an_unrestricted_creature_target_and_sorcery_timing() {
    let rules = crate::default_ruleset().unwrap();
    let lower = |value: Value| {
        let mut lowering = Lowering::default();
        lowering.ruleset = Some(&rules);
        let definition: ir::TokenDefinition = serde_json::from_value(value).unwrap();
        recipe(
            &mut lowering,
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::Defined(definition),
        )
        .ok()
    };
    // A Map has the same activation cost and timing, but targets only a
    // creature its controller controls and gives that creature a different action.
    let mut token = definition("Map");
    token["subtypes"] = json!(["Mutagen"]);
    let effect = json!({"kind":"PutCounters","args":{"placements":[{
        "kind":{"PowerToughness":[1,1]},"amount":{"kind":"Constant","args":1},
        "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
        "selection":null
    }]}});
    token["abilities"][0]["args"]["body"]["instructions"][0]["args"]["operation"] = effect;
    assert!(lower(token.clone()).is_none());
    token["abilities"][0]["args"]["announcement"]["targets"][0]["filter"] =
        json!({"kind":"CardType","args":"Creature"});
    assert_eq!(lower(token.clone()).unwrap().subtypes, ["Mutagen"]);
    let mut altered = token.clone();
    altered["abilities"][0]["args"]["limits"]["sorcery"] = json!(false);
    assert!(lower(altered).is_none());
    token["abilities"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["placements"]
        [0]["amount"]["args"] = json!(2);
    assert!(lower(token).is_none());
}

#[test]
fn rules_recipes_keep_their_independent_catalog_identities() {
    for kind in ["Map", "Clue", "Food", "Blood", "Treasure", "Powerstone"] {
        let token = lower(definition(kind)).expect(kind);
        assert_eq!(token.name, format!("{kind} Token"));
        assert_eq!(token.permanent_types, [crate::PermanentType::Artifact]);
        assert_eq!(token.subtypes, [kind]);
        let [
            crate::AbilityAst::ActivatedEffects {
                activation,
                additional_costs,
                targets,
                ..
            },
        ] = token.abilities.as_slice()
        else {
            panic!("{kind}: activated ability");
        };
        assert_eq!(activation.taps_source, kind != "Clue");
        assert_eq!(
            activation.source_disposition,
            if kind == "Powerstone" {
                crate::ActivationSourceDisposition::None
            } else {
                crate::ActivationSourceDisposition::Sacrifice
            }
        );
        let expected_mana = match kind {
            "Map" | "Blood" => Some(1),
            "Clue" | "Food" => Some(2),
            _ => None,
        };
        assert_eq!(
            activation
                .mana_cost
                .as_ref()
                .map(|cost| cost.symbols.as_slice()),
            expected_mana.map(|n| if n == 1 {
                &[crate::ManaSymbol::Generic(1)][..]
            } else {
                &[crate::ManaSymbol::Generic(2)][..]
            })
        );
        assert_eq!(targets.len(), usize::from(kind == "Map"));
        assert_eq!(additional_costs.len(), usize::from(kind == "Blood"));
        assert_eq!(
            activation.timing,
            if kind == "Map" {
                crate::ActivationTiming::Sorcery
            } else {
                crate::ActivationTiming::Any
            }
        );
    }
}

#[test]
fn gold_and_vibranium_keep_their_distinct_costs_and_abilities() {
    let mut gold = definition("Treasure");
    gold["subtypes"] = json!(["Gold"]);
    assert!(lower(gold.clone()).is_none());
    gold["abilities"][0]["args"]["cost"]["parts"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let token = lower(gold).unwrap();
    assert_eq!(token.subtypes, ["Gold"]);
    let crate::AbilityAst::ActivatedEffects { activation, .. } = &token.abilities[0] else {
        panic!()
    };
    assert!(!activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(activation.mana_kind_choices.len(), 5);

    let mut metal = definition("Powerstone");
    metal["subtypes"] = json!(["Vibranium"]);
    // Without indestructible it is a token of its own definition and not the
    // token of rule 111.10.
    let plain = lower(metal.clone()).unwrap();
    assert_eq!(plain.subtypes, ["Vibranium"]);
    assert!(plain.keywords.is_empty());
    let [crate::AbilityAst::ActivatedEffects { activation, .. }] = plain.abilities.as_slice()
    else {
        panic!("one activated ability");
    };
    assert!(activation.taps_source);
    assert_eq!(
        activation.mana_spend_restrictions,
        [
            crate::ManaSpendRestrictionSpec::cast_card_type_or_non_spell_costs(
                crate::RegionCardType::Permanent(crate::PermanentType::Artifact)
            )
        ]
    );
    metal["abilities"].as_array_mut().unwrap().insert(
        0,
        json!({"kind":"Keyword","args":{"kind":"Indestructible"}}),
    );
    let token = lower(metal.clone()).unwrap();
    assert_eq!(token.subtypes, ["Vibranium"]);
    assert_eq!(token.keywords, [crate::GrantedKeyword::Indestructible]);
    assert_ne!(
        crate::token_key::TokenKey::new(&plain),
        crate::token_key::TokenKey::new(&token)
    );
    metal["abilities"][1]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["restriction"] =
        Value::Null;
    let changed = lower_quoted(metal);
    assert_unrestricted(&changed, &token);
    assert_eq!(changed.keywords, token.keywords);
}

#[test]
fn rules_recipe_contract_rejects_changed_operands() {
    for kind in ["Map", "Clue", "Food", "Blood", "Treasure", "Powerstone"] {
        let mut changed = definition(kind);
        changed["abilities"][0]["args"]["cost"]["parts"] = json!([]);
        assert!(lower(changed).is_none(), "{kind}: cost");
        let mut changed = definition(kind);
        changed["abilities"][0]["args"]["limits"]["once_each_turn"] = json!(true);
        assert!(lower(changed).is_none(), "{kind}: restriction");
        // Another color is another token, which keeps its written ability.
        let mut changed = definition(kind);
        changed["colors"] = json!(["Blue"]);
        let blue = lower(changed).expect(kind);
        let predefined = lower(definition(kind)).expect(kind);
        assert_eq!(blue.colors, [crate::ManaColor::Blue], "{kind}");
        assert!(predefined.colors.is_empty(), "{kind}");
        assert_eq!(blue.subtypes, [kind]);
        assert_eq!(blue.abilities.len(), 1, "{kind}");
        assert_ne!(
            crate::token_key::TokenKey::new(&blue),
            crate::token_key::TokenKey::new(&predefined),
            "{kind}"
        );
    }
    let mut map = definition("Map");
    map["abilities"][0]["args"]["announcement"]["targets"][0]["filter"] = json!({"kind":"Any"});
    assert!(lower(map).is_none());
    let mut blood = definition("Blood");
    blood["abilities"][0]["args"]["cost"]["parts"][2]["Discard"]["random"] = json!(true);
    assert!(lower(blood).is_none());
    let mut powerstone = definition("Powerstone");
    powerstone["abilities"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["restriction"] =
        Value::Null;
    assert_unrestricted(
        &lower_quoted(powerstone),
        &lower(definition("Powerstone")).unwrap(),
    );
    let mut treasure = definition("Treasure");
    treasure["abilities"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["mana"]
        ["ChooseOne"][0]["Amount"]["amount"]["args"] = json!(2);
    assert!(lower(treasure).is_none());
    let mut clue = definition("Clue");
    clue["abilities"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]
        ["args"] = json!(2);
    assert!(lower(clue).is_none());
    let mut food = definition("Food");
    food["abilities"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]
        ["args"] = json!(2);
    assert!(lower(food).is_none());
}
