use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};

pub(crate) fn linked_imprint_compiles_and_renders_without_card_identity() {
    for (kind, subject) in [
        ("Artifact Creature — Myr", "creature"),
        ("Artifact", "artifact"),
    ] {
        for label in ["Imprint — ", ""] {
            let text = format!(
                "{label}{{T}}: Exile target artifact card from a graveyard.\nThis {subject} has all activated abilities of all cards exiled with it."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000006072", "name": "Generic Linked Exiler",
                "layout": "normal", "type_line": kind, "power": "1", "toughness": "4",
                "oracle_text": text, "keywords": if label.is_empty() { vec![] } else { vec!["Imprint"] },
            }).to_string();
            let base = default_ruleset().expect("ruleset");
            let card =
                crate::compile_oracle_fixture(&source, &base).expect("linked imprint Oracle");
            assert_eq!(card.abilities.len(), 2);
            assert_eq!(
                card.abilities[0].link.expect("exiler").role,
                crate::AbilityLinkRole::Exiler
            );
            assert_eq!(
                card.abilities[0].link.unwrap().group,
                card.abilities[1].link.expect("reference").group
            );
            let rules = ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("rules");
            let catalog = build_catalog(vec![card], &rules).expect("catalog");
            vizier_content_magic::catalog_ability_shapes(&catalog)
                .expect("valid linked imprint shape");
            let mut malformed = catalog.clone();
            malformed.abilities[1]
                .link
                .as_mut()
                .expect("linked reference")
                .group += 1;
            assert!(vizier_content_magic::catalog_ability_shapes(&malformed).is_err());
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
        }
    }
}

pub(crate) fn linked_and_global_activation_sources_have_distinct_hashes() {
    use crate::activated_ability_cards::Source;
    let hash_source = |source| {
        let mut hash = vizier_core::CanonicalHasher::new(b"activated-ability-card-source-test");
        crate::hash::hash_effect_spec(
            &mut hash,
            &crate::EffectSpec::ActivatedAbilitiesFromCards(source),
        );
        hash.finish()
    };
    let mut old = vizier_core::CanonicalHasher::new(b"activated-ability-card-source-test");
    old.tag(249);
    assert_eq!(hash_source(Source::AllGraveyardCreatures), old.finish());
    assert_ne!(
        hash_source(Source::AllGraveyardCreatures),
        hash_source(Source::LinkedExile)
    );
}
