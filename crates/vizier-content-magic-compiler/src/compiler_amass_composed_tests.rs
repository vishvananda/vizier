use crate::{AbilityKind, default_ruleset};
use vizier_rules::{ActionKind, Operation};

pub(crate) fn multi_clause_spells_include_amass_in_cast_resolution() {
    let ruleset = default_ruleset().expect("ruleset");
    for source in [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d001","name":"Generic Messenger","layout":"normal","type_line":"Instant","mana_cost":"{U}","oracle_text":"Target creature gets -3/-0 until end of turn.\nAmass Orcs 1.","keywords":["Amass"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d002","name":"Generic Treasure Muster","layout":"normal","type_line":"Sorcery","mana_cost":"{2}{R}","oracle_text":"Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")\nAmass Orcs 2. (Put two +1/+1 counters on an Army you control. It's also an Orc. If you don't control an Army, create a 0/0 black Orc Army creature token first.)","keywords":["Amass","Treasure"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d003","name":"Generic Dissent","layout":"normal","type_line":"Instant","mana_cost":"{3}{U}","oracle_text":"Counter target spell unless its controller pays {2}.\nAmass Zombies 2. (Put two +1/+1 counters on an Army you control. It's also a Zombie. If you don't control an Army, create a 0/0 black Zombie Army creature token first.)","keywords":["Amass"]}"#,
    ] {
        let source_json: serde_json::Value = serde_json::from_str(source).expect("source JSON");
        let oracle = source_json["oracle_text"]
            .as_str()
            .expect("Oracle text")
            .to_owned();
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("composed amass spell");
        let cast_resolution_has_amass = card.abilities.iter().any(|ability| {
            ability.ordinal == 0
                && ability.spec.kind == AbilityKind::Spell
                && ability.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::Amass,
                            ..
                        }
                    )
                })
        });
        assert!(
            cast_resolution_has_amass,
            "compiled abilities: {:#?}",
            card.abilities
        );
        assert_eq!(card.abilities.len(), 1, "one cast resolution");
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("composed Amass artifact");
        let loaded = crate::load_cardpack(&artifact).expect("load composed Amass artifact");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), artifact);
        let catalog = &loaded.catalog;
        let rendered = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id)
            .plain_text(catalog)
            .expect("render composed Amass card");
        let mechanic = catalog
            .abilities
            .iter()
            .find(|ability| ability.kind == AbilityKind::Spell)
            .and_then(|ability| catalog.registries.mechanics.get(ability.mechanic))
            .expect("spell mechanic")
            .external_id
            .as_str();
        // Source displays omit reminder text even under Standard.
        let expected = if card.abilities[0].display.is_some() {
            crate::compiler_reminder::strip(&oracle)
                .unwrap()
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            oracle
        };
        assert_eq!(rendered, expected, "spell mechanic: {mechanic}");
    }
}
