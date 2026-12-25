use crate::{ReminderPolicy, RulesTextRenderer, SpellGrantFilter, StaticObjectRelation};

pub(crate) fn spell_grants_parse_lower_render_and_roundtrip() {
    for (index, (text, filter)) in [
        (
            "Each noncreature spell you cast has conspire.",
            SpellGrantFilter::Noncreature,
        ),
        (
            "Each instant and sorcery spell you cast has conspire.",
            SpellGrantFilter::InstantOrSorcery,
        ),
        (
            "Instant and sorcery spells you cast have conspire.",
            SpellGrantFilter::InstantOrSorcery,
        ),
        ("Each spell you cast has conspire.", SpellGrantFilter::All),
    ]
    .into_iter()
    .enumerate()
    {
        let source = sources(index, text);
        let compiled = source
            .lines()
            .map(|line| crate::compile_json_line(line, &crate::default_ruleset().unwrap()).unwrap())
            .collect::<Vec<_>>();
        let evidence = crate::draft_evidence(&compiled).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let catalog = &pack.catalog;
        let grant = catalog
            .abilities
            .iter()
            .find(|a| !a.static_contributions.is_empty())
            .unwrap();
        assert_eq!(
            grant.static_contributions[0].selector.object_relation,
            StaticObjectRelation::SpellsCastBySourceController(filter)
        );
        assert_eq!(
            catalog
                .abilities
                .iter()
                .filter(|a| a
                    .trigger
                    .as_ref()
                    .is_some_and(|t| t.captures == [crate::TriggerCapture::ConspirePaid]))
                .count(),
            1
        );
        for (type_names, creature, instant_or_sorcery) in [
            (vec!["Instant"], false, true),
            (vec!["Sorcery"], false, true),
            (vec!["Artifact"], false, false),
            (vec!["Enchantment"], false, false),
            (vec!["Planeswalker"], false, false),
            (vec!["Artifact", "Creature"], true, false),
        ] {
            let mut types = catalog.faces[0].type_line.clone();
            types.card_types = type_names
                .iter()
                .map(|name| catalog.registries.card_types.id_for(name).unwrap())
                .collect();
            let expected = match filter {
                SpellGrantFilter::All => true,
                SpellGrantFilter::Noncreature => !creature,
                SpellGrantFilter::InstantOrSorcery => instant_or_sorcery,
                SpellGrantFilter::InstantOrSorceryOfColors(_)
                | SpellGrantFilter::NoncreatureFromExile => false,
            };
            assert_eq!(filter.matches(catalog, &types), expected, "{type_names:?}");
        }
        let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
        let report = renderer.render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let text_output = report.plain_text(catalog).unwrap();
        let expected = match filter {
            SpellGrantFilter::All => "Each spell you cast has conspire.",
            SpellGrantFilter::Noncreature => "Each noncreature spell you cast has conspire.",
            SpellGrantFilter::InstantOrSorcery => {
                "Each instant and sorcery spell you cast has conspire."
            }
            SpellGrantFilter::InstantOrSorceryOfColors(_) => {
                "Each colored instant or sorcery spell you cast has conspire."
            }
            SpellGrantFilter::NoncreatureFromExile => {
                "Each noncreature spell you cast from exile has conspire."
            }
        };
        assert_eq!(
            text_output,
            if grant.display.is_some() {
                text
            } else {
                expected
            }
        );
        let mut malformed = catalog.clone();
        // The node display is independent of runtime decoding. Exercise the
        // decoder on both the valid and corrupted grant without that display.
        let index = usize::try_from(grant.id.index()).unwrap();
        malformed.abilities[index].display = None;
        let decoded = RulesTextRenderer::new(&malformed, ReminderPolicy::None)
            .render_card(malformed.cards[0].id);
        assert!(decoded.is_complete(), "{:?}", decoded.errors);
        assert_eq!(decoded.plain_text(&malformed).unwrap(), expected);
        malformed.abilities[index].static_contributions[0]
            .selector
            .tapped = Some(true);
        assert!(
            !RulesTextRenderer::new(&malformed, ReminderPolicy::None)
                .render_card(malformed.cards[0].id)
                .is_complete()
        );
    }
}

fn sources(index: usize, text: &str) -> String {
    let grant = serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-{:012}", 99300+index), "name":"Generic Spell Grant", "layout":"normal", "type_line":"Enchantment", "mana_cost":"{3}{R}{G}", "oracle_text":text});
    let mut records = vec![grant.to_string()];
    for (offset, (kind, oracle)) in [
        ("Instant", "You gain 1 life."),
        ("Sorcery", "You gain 1 life."),
        ("Artifact", "{T}: Add {C}."),
        ("Enchantment", "{T}: Add {C}."),
        ("Planeswalker", "+1: You gain 1 life."),
        ("Artifact Creature", ""),
    ]
    .into_iter()
    .enumerate()
    {
        records.push(serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-{:012}", 99400+offset), "name":format!("Generic Type Domain {offset}"), "layout":"normal", "type_line":kind, "mana_cost":"{U}", "oracle_text":oracle, "loyalty":"3", "power":"2", "toughness":"2"}).to_string());
    }
    records.join("\n")
}

#[test]
fn printed_cast_through_time_has_a_linked_rebound_companion() {
    let text = "Instant and sorcery spells you control have rebound. (Exile the spell as it resolves if you cast it from your hand. At the beginning of your next upkeep, you may cast that card from exile without paying its mana cost.)";
    let source = serde_json::json!({"oracle_id":"0a911cb2-caae-4378-bf09-1c5b0751dd35", "name":"Cast Through Time", "layout":"normal", "type_line":"Enchantment", "mana_cost":"{4}{U}{U}{U}", "oracle_text":text}).to_string();
    let compiled = crate::compile_json_line(&source, &crate::default_ruleset().unwrap())
        .expect("printed source");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let catalog = &pack.catalog;
    let grant = catalog
        .abilities
        .iter()
        .find(|a| !a.static_contributions.is_empty())
        .unwrap();
    assert_eq!(
        grant.static_contributions[0].selector.object_relation,
        StaticObjectRelation::SpellsCastBySourceController(SpellGrantFilter::InstantOrSorcery)
    );
    let result =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(result.is_complete(), "{:?}", result.errors);
    assert_eq!(
        result.plain_text(catalog).unwrap(),
        "Instant and sorcery spells you control have rebound."
    );
}
