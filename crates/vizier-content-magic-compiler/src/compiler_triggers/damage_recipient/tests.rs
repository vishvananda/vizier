use crate::{
    ReminderPolicy, RulesTextRenderer, TriggerSubject, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn enrage_effects_compile_render_and_roundtrip_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, body) in [
        "draw a card.",
        "you gain 2 life.",
        "you gain 7 life.",
        "proliferate.",
        "put a +1/+1 counter on it.",
    ]
    .iter()
    .enumerate()
    {
        for enrage in [false, true] {
            let text = format!(
                "{}Whenever this creature is dealt damage, {body}",
                if enrage { "Enrage — " } else { "" }
            );
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 4400 + index),
                "name": format!("Generic Damage Recipient {index}"),
                "layout": "normal", "type_line": "Creature — Dinosaur",
                "oracle_text": text, "power": "3", "toughness": "5",
                "keywords": if enrage { vec!["Enrage"] } else { vec![] },
            })
            .to_string();
            let card = compile_json_line(&source, &ruleset).expect("damage trigger compiles");
            assert!(
                card.card.keywords.is_empty(),
                "ability word is not a keyword"
            );
            assert_eq!(card.abilities.len(), 1);
            let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
            assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
            assert_eq!(trigger.subject, TriggerSubject::DamageRecipientSource);
            assert!(trigger.object_filter.is_none());
            assert!(trigger.intervening_condition.is_none());
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
            let catalog = build_catalog(vec![card.clone()], &linked).expect("catalog");
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
            let evidence = crate::draft_evidence(&[card]).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
            let decoded = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(decoded.catalog, catalog);
            assert_eq!(crate::encode_cardpack(&decoded).expect("reencode"), bytes);
        }
    }
}

#[test]
fn printed_sporeweb_damage_trigger_keeps_both_effects_on_one_event() {
    use vizier_rules::{Operation, ProposalKind};
    let source = r#"{"id": "e6ab63c8-0adc-4d74-aee5-a58ce5c0dad8", "oracle_id": "2e7c3881-6fa6-4fd2-ae86-9e3a0fcecdbd", "name": "Sporeweb Weaver", "layout": "normal", "mana_cost": "{2}{G}", "type_line": "Creature \u2014 Spider", "oracle_text": "Reach, hexproof from blue\nWhenever this creature is dealt damage, you gain 1 life and create a 1/1 green Saproling creature token.", "power": "1", "toughness": "4", "colors": ["G"], "color_identity": ["G"], "keywords": ["Reach", "Hexproof from", "Hexproof"], "games": ["arena", "paper", "mtgo"], "set": "m21", "collector_number": "208"}"#;
    let rules = default_ruleset().unwrap();
    let card = compile_json_line(source, &rules).expect("exact printed Sporeweb Weaver");
    let triggers = card
        .abilities
        .iter()
        .filter(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.subject == TriggerSubject::DamageRecipientSource)
        })
        .collect::<Vec<_>>();
    let [ability] = triggers.as_slice() else {
        panic!("exactly one source-damage trigger")
    };
    assert_eq!(ability.spec.effects.len(), 2);
    let proposals = ability
        .program
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::ProposeEvent { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        proposals,
        [ProposalKind::LifeChange, ProposalKind::CreateToken]
    );
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Reach, hexproof from blue\nWhenever this creature is dealt damage, you gain 1 life and create a 1/1 green Saproling creature token."
    );
    let resolution = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.subject == crate::TriggerSubject::DamageRecipientSource
            })
        })
        .unwrap()
        .programs
        .resolution
        .unwrap();
    let mut malformed = catalog.clone();
    malformed.programs[resolution.index() as usize]
        .operations
        .swap(1, 3);
    let report =
        RulesTextRenderer::new(&malformed, ReminderPolicy::None).render_card(malformed.cards[0].id);
    assert!(
        !report.is_complete(),
        "changed effect order must not render"
    );
}
