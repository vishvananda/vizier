use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000c072",
        "name":"Generic Champion", "layout":"normal", "mana_cost":"{2}",
        "type_line":"Creature — Elemental", "power":"3", "toughness":"3",
        "oracle_text":text, "keywords":["Champion"]})
    .to_string()
}

pub(super) fn champion_compiles_renders_and_roundtrips_its_linked_triggers() {
    for qualifier in [
        "a creature",
        "an Elemental",
        "a Goblin or Shaman",
        "a Kithkin",
        "an Elf",
    ] {
        let text = source(&format!("Champion {qualifier}"));
        let base = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&text, &base).unwrap();
        assert_eq!(compiled.abilities.len(), 2);
        assert_eq!(
            compiled.abilities[0].program,
            vizier_content_magic::champion_program::entry()
        );
        assert_eq!(
            compiled.abilities[1].program,
            vizier_content_magic::champion_program::leave()
        );
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            format!("Champion {qualifier}")
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&text, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

pub(super) fn champion_refuses_unknown_or_conjunctive_qualifiers() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Champion",
        "Champion a Dragonish",
        "Champion a tapped creature",
        "Champion an Elemental creature",
        "Champion two creatures",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(text), &rules).is_err(),
            "{text}"
        );
    }
}

pub(super) fn champion_decoder_refuses_changed_trigger_or_link_contracts() {
    let base = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&source("Champion an Elemental"), &base).unwrap();
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    for mutation in 0..4 {
        let mut mutant = catalog.clone();
        match mutation {
            0 => mutant.abilities[0].trigger.as_mut().unwrap().subject = crate::TriggerSubject::Any,
            1 => mutant.abilities[1].trigger.as_mut().unwrap().from_zone = None,
            2 => mutant.abilities[1].link.as_mut().unwrap().group += 1,
            3 => {
                mutant.abilities[0]
                    .resolution_object_choice
                    .as_mut()
                    .unwrap()
                    .minimum = 1;
            }
            _ => unreachable!(),
        }
        assert!(
            !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
                .render_card(mutant.cards[0].id)
                .is_complete(),
            "mutation {mutation}"
        );
    }
}
