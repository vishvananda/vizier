//! Printed counter-removal receipt regressions. The ASTs are the v248 readings.

use oracle_ir_grammar::model::ir;
use serde_json::Value;
use vizier_rules::Capability;

use crate::{CardCompilerInput, CardSource, CatalogRulesTextPolicy, CompiledCard};

const NEXUS_SOURCE: &str = r#"{"id":"d9ed2ef7-9433-4f2f-957b-b58d2ec391fe","oracle_id":"6bdbe36f-b46d-4746-baf2-04f0977bb532","name":"Nexus Mentality","original_set_codes":[],"layout":"normal","mana_cost":"{3}{U}","type_line":"Instant","oracle_text":"Choose one. If you control a commander as you cast this spell, you may choose both instead.\n• Move all counters from target nonland permanent you control onto another target nonland permanent you control.\n• Remove all counters from target nonland permanent you control. Draw a card for each counter removed this way.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["U"],"color_identity":["U"],"color_indicator":null,"games":["paper","mtgo"],"set":"soc","collector_number":"21","scryfall_uri":"https://scryfall.com/card/soc/21/nexus-mentality?utm_source=api","all_parts":[],"card_faces":[]}"#;

const NEXUS_AST: &str = r#"{"abilities":[{"args":{"announcement":{"modes":{"budget":null,"count":{"maximum":{"args":{"condition":{"args":{"left":{"args":{"args":{"filter":{"args":"Commander","kind":"State"},"kind":"Permanent","scope":{"Players":{"players":{"args":{"kind":"AbilityController"},"kind":"One"},"zone":"Battlefield"}}},"kind":"Zone"},"kind":"CountObjects"},"test":{"args":{"comparison":"GreaterOrEqual","value":{"args":1,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":{"args":1,"kind":"Constant"},"then":{"args":2,"kind":"Constant"}},"kind":"Conditional"},"minimum":{"args":1,"kind":"Constant"}},"mechanism":{"Announced":{"chooser":"Controller","method":"PlayerChoice"}},"options":[{"announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],"count":{"Exactly":{"args":1,"kind":"Constant"}},"distribute":null,"filter":{"args":[{"args":{"args":"Land","kind":"CardType"},"kind":"Not"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0},{"chooser":null,"constraints":[],"count":{"Exactly":{"args":1,"kind":"Constant"}},"distribute":null,"filter":{"args":[{"args":{"args":"Land","kind":"CardType"},"kind":"Not"},{"args":{"args":{"args":{"index":0,"slot":0},"kind":"Target"},"kind":"SameObject"},"kind":"Not"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":1}]},"body":{"instructions":[{"args":{"operation":{"args":{"actor":{"args":{"kind":"AbilityController"},"kind":"One"},"amount":"All","from":{"args":{"args":{"index":0,"slot":0},"kind":"Target"},"kind":"One"},"kind":null,"to":{"args":{"args":{"index":0,"slot":1},"kind":"Target"},"kind":"One"}},"kind":"MoveCounters"},"result":4294967295},"kind":"Effect"}]},"requires":null,"weight":1},{"announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],"count":{"Exactly":{"args":1,"kind":"Constant"}},"distribute":null,"filter":{"args":[{"args":{"args":"Land","kind":"CardType"},"kind":"Not"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0}]},"body":{"instructions":[{"args":{"operation":{"args":{"removals":[{"amount":"All","kind":null,"player":{"kind":"AbilityController"},"recipients":{"args":{"args":{"args":{"index":0,"slot":0},"kind":"Target"},"kind":"One"},"kind":"Objects"},"selection":null}]},"kind":"RemoveCounters"},"result":0},"kind":"Effect"},{"args":{"operation":{"args":{"amount":{"args":0,"kind":"CountersRemoved"},"players":{"args":{"kind":"AbilityController"},"kind":"One"}},"kind":"Draw"},"result":4294967294},"kind":"Effect"}]},"requires":null,"weight":1}],"rules":{"acceptance":"Required","availability":"Any","repetition":"OnceEach","surcharge":null,"targets":"MayShare"}},"targets":[]},"body":{"instructions":[]}},"kind":"Spell"}],"characteristics":{"card_types":["Instant"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":3},{"Color":"Blue"}],"power_toughness":null,"subtypes":[],"supertypes":[]},"name":"Nexus Mentality","schema_version":248}"#;

const GARNET_SOURCE: &str = r#"{"id":"b883df14-8d7b-4f6a-9a6a-2f71f5b6ddda","oracle_id":"8c709873-84b5-46c2-bb29-85b041a6df88","name":"Garnet, Princess of Alexandria","original_set_codes":[],"layout":"normal","mana_cost":"{G}{W}","type_line":"Legendary Creature — Human Noble Cleric","oracle_text":"Lifelink\nWhenever Garnet attacks, you may remove a lore counter from each of any number of Sagas you control. Put a +1/+1 counter on Garnet for each lore counter removed this way.","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Lifelink"],"produced_mana":null,"colors":["G","W"],"color_identity":["G","W"],"color_indicator":null,"games":["paper","arena","mtgo"],"set":"fin","collector_number":"222","scryfall_uri":"https://scryfall.com/card/fin/222/garnet-princess-of-alexandria?utm_source=api","all_parts":[],"card_faces":[]}"#;

const GARNET_AST: &str = r#"{"abilities":[{"args":{"kind":"Lifelink"},"kind":"Keyword"},{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"removals":[{"amount":{"Count":{"Exactly":{"args":1,"kind":"Constant"}}},"kind":{"Named":"LoreCounter"},"player":{"kind":"AbilityController"},"recipients":{"args":{"args":{"filter":{"args":[{"args":"Saga","kind":"Subtype"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"Objects"},"selection":{"count":"AnyNumber","player":{"kind":"AbilityController"}}}]},"kind":"RemoveCounters"},"result":0},"kind":"Effect"},{"args":{"operation":{"args":{"placements":[{"amount":{"args":0,"kind":"CountersRemoved"},"kind":{"PowerToughness":[1,1]},"recipients":{"args":{"args":{"kind":"Source"},"kind":"One"},"kind":"Objects"},"selection":null}]},"kind":"PutCounters"},"result":4294967295},"kind":"Effect"}]},"event":{"Object":{"event":"Attacks","objects":{"args":{"kind":"Source"},"kind":"SameObject"}}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}],"characteristics":{"card_types":["Creature"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Color":"Green"},{"Color":"White"}],"power_toughness":[2,2],"subtypes":["Human","Noble","Cleric"],"supertypes":["Legendary"]},"name":"Garnet, Princess of Alexandria","schema_version":248}"#;

fn source(json: &str) -> CardSource {
    serde_json::from_str(json).expect("printed source")
}

fn typed_card(json: &str) -> ir::Card {
    serde_json::from_str(json).expect("v248 card")
}

fn compile_printed(json: &str) -> CompiledCard {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = CardCompilerInput::Oracle(source(json))
        .compile(&ruleset)
        .expect("printed card must compile");
    // This runs source admission and catalog/program validation, not just lowering.
    crate::compile_catalog(
        &ruleset,
        vec![card.clone()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .expect("printed catalog must validate");
    card
}

fn removal_and_draw(instructions: &[ir::Instruction]) {
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::RemoveCounters { removals },
            result,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    amount: ir::Expr::CountersRemoved(read),
                    ..
                },
            ..
        },
    ] = instructions
    else {
        panic!("expected removal followed by draw using its result");
    };
    assert_eq!(removals.len(), 1);
    assert_eq!(result.0, read.0);
}

#[test]
fn nexus_printed_modes_and_removal_receipt() {
    let printed = source(NEXUS_SOURCE);
    assert_eq!(printed.mana_cost.as_deref(), Some("{3}{U}"));
    let fixture: Value = serde_json::from_str(NEXUS_AST).expect("v248 card JSON");
    assert_eq!(fixture.pointer("/abilities/0/args/announcement/modes/count/maximum/args/condition/args/left/args/args/filter/args"), Some(&Value::from("Commander")));
    let targets = fixture
        .pointer(
            "/abilities/0/args/announcement/modes/options/1/announcement/targets/0/filter/args",
        )
        .expect("removal selector");
    assert_eq!(targets[0]["args"]["args"], "Land");
    assert_eq!(targets[0]["kind"], "Not");
    assert_eq!(targets[1]["kind"], "ControlledBy");
    let card = typed_card(NEXUS_AST);
    let [ir::Ability::Spell { announcement, .. }] = card.abilities.as_slice() else {
        panic!("expected the printed modal spell");
    };
    let modes = announcement.modes.as_ref().expect("printed modes");
    assert_eq!(modes.options.len(), 2);
    assert_eq!(modes.options[0].announcement.targets.len(), 2);
    assert_eq!(modes.options[1].announcement.targets.len(), 1);
    assert!(matches!(
        modes.options[0].body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::MoveCounters { .. },
            ..
        }]
    ));
    removal_and_draw(&modes.options[1].body.instructions);

    let compiled = compile_printed(NEXUS_SOURCE);
    assert_eq!(compiled.card.faces[0].mana_symbols, ["3", "U"]);
    let spell = compiled
        .abilities
        .iter()
        .find(|ability| ability.modes.len() == 2)
        .expect("compiled modal spell");
    assert!(
        spell
            .spec
            .mode_choice
            .as_ref()
            .expect("mode choice")
            .extension
            .commander_both
    );
    assert_eq!(spell.modes[0].targets.len(), 2);
    assert_eq!(spell.modes[1].targets.len(), 1);
    assert!(
        spell.modes[1]
            .program
            .required_capabilities
            .contains(&Capability::DrawProposal)
    );
    assert!(!spell.modes[0].program.operations.is_empty());
    assert!(!spell.modes[1].program.operations.is_empty());
}

#[test]
fn garnet_printed_attack_and_removal_receipt() {
    let printed = source(GARNET_SOURCE);
    assert_eq!(printed.mana_cost.as_deref(), Some("{G}{W}"));
    let fixture: Value = serde_json::from_str(GARNET_AST).expect("v248 card JSON");
    let trigger = &fixture["abilities"][1]["args"];
    assert_eq!(trigger["event"]["Object"]["event"], "Attacks");
    assert_eq!(
        trigger["event"]["Object"]["objects"]["args"]["kind"],
        "Source"
    );
    let removal = &trigger["body"]["instructions"][0]["args"]["operation"]["args"]["removals"][0];
    assert_eq!(removal["kind"]["Named"], "LoreCounter");
    assert_eq!(removal["amount"]["Count"]["Exactly"]["args"], 1);
    assert_eq!(removal["selection"]["count"], "AnyNumber");
    let filters = &removal["recipients"]["args"]["args"]["filter"]["args"];
    assert_eq!(filters[0]["args"], "Saga");
    assert_eq!(filters[1]["kind"], "ControlledBy");
    let card = typed_card(GARNET_AST);
    let [ir::Ability::Keyword(_), ir::Ability::Triggered { body, .. }] = card.abilities.as_slice()
    else {
        panic!("expected printed lifelink and attack trigger");
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::RemoveCounters { removals },
            result,
        },
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        panic!("expected removal followed by placement");
    };
    assert_eq!(removals.len(), 1);
    assert_eq!(placements.len(), 1);
    assert!(matches!(&placements[0].amount, ir::Expr::CountersRemoved(read) if read.0 == result.0));
    assert!(matches!(
        &placements[0].recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ));
    assert!(removals[0].selection.is_some());

    let compiled = compile_printed(GARNET_SOURCE);
    assert_eq!(compiled.card.faces[0].mana_symbols, ["G", "W"]);
    let trigger = compiled
        .abilities
        .iter()
        .find(|ability| ability.ordinal == 1)
        .expect("compiled attack trigger");
    assert!(!trigger.program.operations.is_empty());
    assert!(
        trigger
            .program
            .required_capabilities
            .contains(&Capability::CounterChangeProposal)
    );
}

#[test]
fn wrong_removal_result_is_refused() {
    // Keep the printed trigger and change only the result read by its payoff.
    let mut json: Value = serde_json::from_str(GARNET_AST).expect("v248 card JSON");
    let amount = json
        .pointer_mut(
            "/abilities/1/args/body/instructions/1/args/operation/args/placements/0/amount/args",
        )
        .expect("removal-result operand");
    *amount = 99.into();
    let card: ir::Card = serde_json::from_value(json).expect("typed negative card");
    let refusals = super::super::lower_in(1, &card.abilities[1], &card)
        .expect_err("an unrelated result must not bind to the removal");
    assert!(
        refusals
            .iter()
            .any(|refusal| refusal.form == "Expr::CountersRemoved"),
        "expected a typed removal-result refusal: {refusals:?}"
    );
}
