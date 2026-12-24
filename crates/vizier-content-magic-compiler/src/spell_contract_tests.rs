use crate::{
    AbilityKind, CompiledCard, LoadedCardPack, ReminderPolicy, RulesTextRenderer, StaticOperation,
    VariableMaximum, compile_cardpack_artifact, compile_json_line, decode_static_operation,
    default_ruleset, draft_evidence, encode_cardpack, load_cardpack,
};

const CAP: &str = "X can't be greater than the number of snow lands you control.\n";
const PAYMENT: &str = "Choose X target attacking creatures. For each of those creatures, its controller may pay {1} or {2}. If that player doesn't, destroy that creature at end of combat. If that player pays only {1}, prevent all combat damage that would be dealt to and dealt by that creature this combat.";

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000008901",
        "name": "Generic Contract Spell", "layout": "normal",
        "mana_cost": "{X}{U}", "type_line": "Instant", "oracle_text": text,
    })
    .to_string()
}

fn roundtrip(text: &str) -> (CompiledCard, LoadedCardPack) {
    let source = source(text);
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_json_line(&source, &ruleset).unwrap();
    let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = load_cardpack(&bytes).unwrap();
    assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(rendered, text);
    (compiled, loaded)
}

#[test]
fn variable_maximum_is_independent_of_spell_program_shape() {
    for body in [PAYMENT, "Target player draws X cards."] {
        let (uncapped, uncapped_pack) = roundtrip(body);
        let (capped, capped_pack) = roundtrip(&format!("{CAP}{body}"));
        let spell = |card: &CompiledCard| {
            card.abilities
                .iter()
                .find(|a| a.spec.kind == AbilityKind::Spell)
                .unwrap()
                .clone()
        };
        let before = spell(&uncapped);
        let after = spell(&capped);
        assert_eq!(before.program, after.program);
        assert_eq!(before.spec.variable_maximum, None);
        assert_eq!(
            after.spec.variable_maximum,
            Some(VariableMaximum::ControlledSnowLands)
        );
        assert_ne!(
            uncapped.structured_evidence_hash(),
            capped.structured_evidence_hash()
        );
        assert_ne!(
            uncapped_pack.catalog.canonical_hash(),
            capped_pack.catalog.canonical_hash()
        );
        assert_eq!(
            capped_pack.catalog.abilities[0].variable_maximum,
            after.spec.variable_maximum
        );
    }
}

#[test]
fn rampage_grant_condition_survives_artifact_encoding() {
    let source = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl")
        .lines()
        .find(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == "Rapid Fire"
        })
        .expect("Rapid Fire source");
    let card = compile_json_line(source, &default_ruleset().unwrap()).unwrap();
    let evidence = draft_evidence(&[card]).unwrap();
    let bytes = compile_cardpack_artifact(source, &evidence).unwrap();
    let pack = load_cardpack(&bytes).unwrap();
    let spell = pack
        .catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == AbilityKind::Spell)
        .expect("Rapid Fire spell");
    assert!(spell.programs.continuous.iter().any(|id| {
        matches!(
            decode_static_operation(pack.catalog.program(*id).unwrap()).unwrap(),
            StaticOperation::GrantAbility {
                only_if_no_rampage: true,
                ..
            }
        )
    }));
    assert_eq!(encode_cardpack(&pack).unwrap(), bytes);
}
