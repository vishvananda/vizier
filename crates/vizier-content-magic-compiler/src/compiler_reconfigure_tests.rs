use super::*;
use crate::{compile_json_line, default_ruleset};

pub(crate) fn costs_lower_to_two_sorcery_abilities_and_roundtrip() {
    composite_activations_keep_attach_and_detach_pairs();
    for cost in ["{0}", "{4}", "{R}", "{2}{G}", "{X}"] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000ec51","name":"Generic Reconfigure Creature","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact Creature — Equipment Cat","oracle_text":"Reconfigure {cost}","keywords":["Reconfigure"],"power":"2","toughness":"3"}}"#
        );
        let rules = default_ruleset().unwrap();
        let compiled = compile_json_line(&source, &rules).unwrap();
        assert_eq!(compiled.abilities.len(), 2);
        assert_eq!(compiled.abilities[0].spec.targets.len(), 1);
        assert!(compiled.abilities[1].spec.targets.is_empty());
        for ability in &compiled.abilities {
            assert_eq!(
                ability.spec.activation.as_ref().unwrap().timing,
                ActivationTiming::Sorcery
            );
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        assert!(loaded.catalog.abilities.iter().all(|ability| {
            ability.traits.contains(&crate::AbilityTrait::Reconfigure)
                && !ability.traits.contains(&crate::AbilityTrait::Equip)
        }));
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&loaded.catalog).unwrap(),
            format!("Reconfigure {cost}")
        );
    }
}

fn composite_activations_keep_attach_and_detach_pairs() {
    let rules = default_ruleset().unwrap();
    for text in [
        "Reconfigure {2}",
        "Equipped creature gets +1/+2.\nReconfigure {2}",
        "Trample\nEquipped creature gets +1/+2.\nReconfigure {2}",
        "Trample\nReconfigure {2}\n{T}: Draw a card.",
        "Reconfigure {2}\nThis creature gets +1/+1.",
        "Reconfigure {2}\nVigilance\nThis creature gets +1/+1.",
        "Reconfigure {2}\nReconfigure {3}",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ec55",
            "name": "Generic Composite Equipment", "layout": "normal",
            "type_line": "Artifact Creature — Equipment Beast",
            "oracle_text": text, "power": "2", "toughness": "3",
        })
        .to_string();
        let compiled = compile_json_line(&source, &rules).unwrap();
        let activations: Vec<_> = compiled
            .abilities
            .iter()
            .filter(|ability| ability.syntax_form == "keyword.reconfigure")
            .collect();
        assert_eq!(activations.len(), 2 * text.matches("Reconfigure ").count());
        for [attach, detach] in activations.as_chunks::<2>().0 {
            assert_eq!(attach.mechanic_id, "attachment.reconfigure_attach");
            assert_eq!(detach.mechanic_id, "attachment.reconfigure_detach");
            assert_eq!(attach.spec.targets.len(), 1);
            assert!(detach.spec.targets.is_empty());
            assert_eq!(detach.ordinal, attach.ordinal + 1);
            assert_eq!(attach.spec.activation, detach.spec.activation);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let renderer = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None);
        let card = &catalog.cards[0];
        let report = renderer.render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let face = catalog.face(card.default_face).unwrap();
        let current = renderer.render_current(face.name, &face.abilities, &card.keywords, &[]);
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(current.plain_text(&catalog).unwrap(), text);
    }
}
