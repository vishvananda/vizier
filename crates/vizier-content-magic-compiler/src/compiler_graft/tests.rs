use crate::{ReminderPolicy, RulesTextRenderer};
fn source(text: &str, land: bool) -> String {
    serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-00000000f058", "name": "Generic Graft Subject", "layout": "normal", "mana_cost": if land { "" } else { "{0}" }, "type_line": if land { "Land" } else { "Creature" }, "power": "1", "toughness": "1", "oracle_text": text, "keywords": ["Graft"] }).to_string()
}
pub(crate) fn numbered_instances_reminders_and_land_roundtrip() {
    for land in [false, true] {
        for text in ["Graft 0", "Graft 1", "Graft 42", "Graft 2\nGraft 3"] {
            let source = source(text, land);
            let card =
                crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
            let catalog = &pack.catalog;
            let report = RulesTextRenderer::new(catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(
                crate::normalize_oracle_for_comparison(
                    &report.plain_text(catalog).unwrap(),
                    &["Graft".into()]
                )
                .unwrap(),
                crate::normalize_oracle_for_comparison(text, &["Graft".into()]).unwrap()
            );
        }
    }
}
pub(crate) fn refuses_malformed_metadata_and_mutated_trigger() {
    crate::compiler_counter_move::assert_subject_bindings();
    for text in [
        "",
        "Graft",
        "Graft X",
        "Graft -1",
        "Graft 4294967296",
        "Graft 2 extra",
    ] {
        assert!(
            crate::compile_json_line(&source(text, false), &crate::default_ruleset().unwrap())
                .is_err(),
            "{text}"
        );
    }
    let source = source("Graft 2", false);
    let card = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let mut pack = crate::load_cardpack(&bytes).unwrap();
    let index = pack
        .catalog
        .abilities
        .iter()
        .position(|a| a.kind == crate::AbilityKind::Triggered)
        .unwrap();
    let original = pack.catalog.abilities[index].clone();
    for mutation in 0..4 {
        let ability = &mut pack.catalog.abilities[index];
        *ability = original.clone();
        match mutation {
            0 => ability.trigger.as_mut().unwrap().exclude_source = false,
            1 => {
                ability.trigger.as_mut().unwrap().controller_scope =
                    crate::TriggerControllerScope::SourceController;
            }
            2 => {
                ability
                    .traits
                    .remove(&crate::AbilityTrait::OptionalResolution);
            }
            3 => ability.trigger.as_mut().unwrap().object_filter = None,
            _ => unreachable!(),
        }
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(!report.is_complete(), "mutation {mutation}");
    }
}
