use crate::{EffectSpec, compile_json_line, default_ruleset};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(crate) fn temporary_first_strike_pump_preserves_treasure_creation() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle_text = "Target creature gets +2/+0 and gains first strike until end of turn.\nCreate a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d005",
        "name": "Generic Temporary Pump and Treasure",
        "layout": "normal",
        "mana_cost": "{1}{R}",
        "type_line": "Instant",
        "oracle_text": oracle_text,
        "keywords": ["Treasure"],
        "set": "LCI",
        "collector_number": "132",
        "power": null,
        "toughness": null
    })
    .to_string();
    let card = compile_json_line(&source, &ruleset).expect("compiled spell");
    assert_eq!(
        card.abilities.len(),
        1,
        "both instructions resolve together"
    );
    let ability = card.abilities.first().expect("spell ability");

    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            EffectSpec::Pump { .. },
            EffectSpec::GrantKeyword { keyword: crate::GrantedKeyword::FirstStrike, .. },
            EffectSpec::CreateToken { token, .. }
        ] if token.subtypes == ["Treasure"]
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(ability.spec.effects.iter().any(|effect| matches!(
        effect,
        EffectSpec::CreateToken { token, .. } if token.subtypes == ["Treasure"]
    )));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            ..
        }
    )));

    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&artifact).expect("load");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), artifact);
    let catalog = loaded.catalog;
    crate::catalog_ability_shapes(&catalog).expect("typed decoder");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).expect("rendered text");
    assert_eq!(text, oracle_text);
}
