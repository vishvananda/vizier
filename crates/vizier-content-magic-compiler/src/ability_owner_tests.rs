use crate::{
    AbilityOwner, ArtifactError, LoadedCardPack, ReminderPolicy, RulesTextRenderer,
    default_ruleset, encode_cardpack, load_cardpack,
};
use vizier_core::DenseId;

const SOURCE: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Owner Template","layout":"normal","type_line":"Artifact","oracle_text":"{T}: This artifact deals 1 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Token Maker","layout":"normal","type_line":"Artifact","oracle_text":"{5}, {T}: Create a 1/1 colorless Insect artifact creature token with flying named Wasp."}"#,
);

/// "{T}: This artifact deals 1 damage to any target." and "{5}, {T}: Create
/// a 1/1 colorless Insect artifact creature token with flying named Wasp.",
/// whose structured abilities the current renderer renders for any owner.
fn structured_pack() -> LoadedCardPack {
    let ruleset = default_ruleset().expect("ruleset");
    let tap = |mana: Vec<crate::ManaSymbol>, effect| {
        crate::ability_spec::activated_effects(
            crate::ability_spec::ordinary_activation(crate::ManaCostExpr { symbols: mana }, true),
            vec![],
            vec![effect],
            None,
        )
    };
    let mut damage = tap(
        vec![],
        crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            amount: crate::NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::Target,
            kind: (),
        }),
    );
    if let crate::AbilityAst::ActivatedEffects { targets, .. } = &mut damage {
        targets.push(crate::ability_spec::one(crate::TargetSpecPredicate::Any));
    }
    let wasp = crate::TokenSpec {
        transform_into: None,
        entry_mode: crate::TokenEntryMode::Standard,
        name: "Wasp".to_owned(),
        mana_cost: None,
        copy_target: false,
        colors: vec![],
        supertypes: vec![],
        permanent_types: vec![
            crate::PermanentType::Artifact,
            crate::PermanentType::Creature,
        ],
        subtypes: vec!["Insect".to_owned()],
        power: 1,
        toughness: 1,
        loyalty: None,
        keywords: vec![crate::GrantedKeyword::Flying],
        abilities: vec![],
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    };
    let create = tap(
        vec![crate::ManaSymbol::Generic(5)],
        crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(1),
            token: wasp,
        },
    );
    let cards = [(1, "Owner Template", damage), (2, "Token Maker", create)]
        .map(|(id, name, ast)| {
            let source: crate::CardSource = serde_json::from_value(serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{id:012}"),
                "name": name, "layout": "normal", "type_line": "Artifact",
            }))
            .expect("structured source");
            crate::compile_structured_card(
                source,
                &[crate::StructuredAbility {
                    face_index: 0,
                    ordinal: 0,
                    ast,
                }],
                &ruleset,
            )
            .expect("structured card")
        })
        .to_vec();
    let bytes = crate::artifact::encode_structured_fixture_artifact(cards, &ruleset)
        .expect("structured artifact");
    load_cardpack(&bytes).expect("structured pack")
}

fn pack_with_token_ability() -> LoadedCardPack {
    let mut pack = structured_pack();
    let mut ability = pack.catalog.abilities[0].clone();
    ability.id = DenseId::from_index(u32::try_from(pack.catalog.abilities.len()).expect("id"));
    ability.owner = AbilityOwner::Token(pack.catalog.tokens[0].id);
    pack.catalog.tokens[0].abilities.push(ability.id);
    pack.catalog.abilities.push(ability);
    pack.catalog = crate::CatalogAssembler::from_catalog(pack.catalog)
        .finish()
        .expect("rebuild indexes after adding a token ability");
    pack.manifest.catalog_hash = pack.catalog.canonical_hash();
    pack
}

fn source_pack(source: &str) -> LoadedCardPack {
    let ruleset = default_ruleset().expect("ruleset");
    let cards = source
        .lines()
        .map(|line| {
            crate::compiler::compile_oracle_fixture(line, &ruleset).expect("source template")
        })
        .collect::<Vec<_>>();
    let bytes = crate::artifact::encode_structured_fixture_artifact(cards, &ruleset)
        .expect("source artifact");
    load_cardpack(&bytes).expect("source pack")
}

#[test]
fn artifact_round_trip_preserves_face_and_token_ability_owners() {
    let pack = pack_with_token_ability();
    let bytes = encode_cardpack(&pack).expect("owned token artifact");
    let loaded = load_cardpack(&bytes).expect("owned token pack");
    assert_eq!(encode_cardpack(&loaded).expect("re-encode"), bytes);
    assert_eq!(
        loaded.catalog.canonical_hash(),
        pack.catalog.canonical_hash()
    );
    let catalog = &loaded.catalog;
    let face = &catalog.faces[0];
    let token = &catalog.tokens[0];
    assert_eq!(face.id.index(), token.id.index());
    for (owner, abilities) in [
        (AbilityOwner::Face(face.id), &face.abilities),
        (AbilityOwner::Token(token.id), &token.abilities),
    ] {
        assert_eq!(
            catalog.intrinsic_abilities(owner),
            Some(abilities.as_slice())
        );
        assert_eq!(catalog.ability_on_owner(owner, 0), Some(abilities[0]));
        assert_eq!(catalog.ability(abilities[0]).expect("ability").owner, owner);
    }
    assert_ne!(face.abilities, token.abilities);
    let mut changed = catalog.clone();
    changed.abilities[0].owner = AbilityOwner::Token(token.id);
    assert_ne!(changed.canonical_hash(), catalog.canonical_hash());
}

#[test]
fn token_ability_owner_rejects_orphans_and_cross_definition_membership() {
    for invalid in 0..4 {
        let mut pack = pack_with_token_ability();
        let token_ability = pack.catalog.tokens[0].abilities[0];
        match invalid {
            0 => pack.catalog.abilities[0].owner = AbilityOwner::Token(DenseId::from_index(99)),
            1 => pack.catalog.abilities[0].owner = AbilityOwner::Face(DenseId::from_index(99)),
            2 => pack.catalog.faces[0].abilities.push(token_ability),
            3 => pack.catalog.tokens[0].abilities.push(token_ability),
            _ => unreachable!(),
        }
        pack.manifest.catalog_hash = pack.catalog.canonical_hash();
        assert_eq!(encode_cardpack(&pack), Err(ArtifactError::InvalidReference));
    }
}

#[test]
fn token_owned_rules_text_uses_shared_current_renderer() {
    let pack = pack_with_token_ability();
    let catalog = &pack.catalog;
    let token = &catalog.tokens[0];
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    for effective_name in [token.name, catalog.cards[1].name] {
        let report =
            renderer.render_current(effective_name, &token.abilities, &token.keywords, &[]);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(catalog).expect("current token text"),
            "Flying\n{T}: This token deals 1 damage to any target."
        );
    }
    assert_eq!(
        renderer
            .render_card(catalog.cards[0].id)
            .plain_text(catalog)
            .expect("unchanged face text"),
        "{T}: This artifact deals 1 damage to any target."
    );
}

#[test]
fn token_creation_renders_abilities_and_preserves_literal_names() {
    let pack = pack_with_token_ability();
    let catalog = &pack.catalog;
    let creator = &catalog.cards[1];
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    let expected = "{5}, {T}: Create a 1/1 colorless Insect artifact creature token with flying and \"{T}: This token deals 1 damage to any target.\" named Wasp.";
    let canonical = renderer.render_card(creator.id);
    assert!(canonical.is_complete(), "{:?}", canonical.errors);
    assert_eq!(
        canonical
            .plain_text(catalog)
            .expect("embedded ability text"),
        expected
    );
    let face = catalog.face(creator.default_face).expect("creator face");
    for name in [creator.name, catalog.cards[0].name] {
        let current = renderer.render_current(name, &face.abilities, &creator.keywords, &[]);
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(
            current.plain_text(catalog).expect("named token text"),
            expected
        );
    }
}

#[test]
fn recursive_token_ability_rendering_fails_closed() {
    let mut pack = pack_with_token_ability();
    let mut creator = pack.catalog.abilities[1].clone();
    creator.id = pack.catalog.tokens[0].abilities[0];
    creator.owner = AbilityOwner::Token(pack.catalog.tokens[0].id);
    pack.catalog.abilities[2] = creator;
    pack.catalog = crate::CatalogAssembler::from_catalog(pack.catalog)
        .finish()
        .expect("rebuild indexes after replacing the token ability");
    pack.manifest.catalog_hash = pack.catalog.canonical_hash();
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[1].id);
    // The ordered effect renderer refuses the creation whose token ability
    // nests it.
    assert!(!report.is_complete());
    assert!(
        report.errors.iter().any(|error| matches!(
            error.kind,
            crate::RulesTextErrorKind::InvalidProgramShape(
                "bounded token nesting" | "registered ordered effect structure"
            )
        )),
        "{:?}",
        report.errors
    );
    assert!(matches!(
        encode_cardpack(&pack),
        Err(ArtifactError::RulesText(_))
    ));
}

#[test]
fn token_ability_rendering_bounds_work_and_resets_between_requests() {
    let pack = pack_with_token_ability();
    let catalog = &pack.catalog;
    let token = &catalog.tokens[0];
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    let repeated = vec![token.abilities[0]; 1_025];
    let report = renderer.render_current(token.name, &repeated, &[], &[]);
    assert!(!report.is_complete());
    assert_eq!(report.blocks.len(), 1_024);
    let report = renderer.render_current(token.name, &token.abilities, &[], &[]);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.blocks.len(), 1);
}

#[test]
fn linked_ability_pairs_stay_with_their_face_or_token_owner() {
    let source = SOURCE.replace(
        "{T}: This artifact deals 1 damage to any target.",
        "{2}: Prevent the next 1 damage that would be dealt to any target this turn. Return this artifact to its owner's hand at the beginning of the next end step.",
    );
    let mut pack = source_pack(&source);
    let face = pack.catalog.faces[0].id;
    let token = pack.catalog.tokens[0].id;
    let original = pack.catalog.faces[0].abilities[0];
    let original_pair = pack
        .catalog
        .linked_ability_pair(original)
        .expect("face pair");
    let next = u32::try_from(pack.catalog.abilities.len()).expect("next ability");
    for (offset, id) in [original, original_pair].into_iter().enumerate() {
        let mut ability = pack.catalog.ability(id).expect("linked definition").clone();
        ability.id = DenseId::from_index(next + u32::try_from(offset).expect("offset"));
        ability.owner = AbilityOwner::Token(token);
        if offset == 0 {
            pack.catalog.tokens[0].abilities.push(ability.id);
        }
        pack.catalog.abilities.push(ability);
    }
    pack.catalog = crate::CatalogAssembler::from_catalog(pack.catalog)
        .finish()
        .expect("rebuild face and token link indexes after assembly");
    pack.manifest.catalog_hash = pack.catalog.canonical_hash();
    let bytes = encode_cardpack(&pack).expect("token-linked artifact");
    let loaded = load_cardpack(&bytes).expect("token-linked pack");
    let catalog = &loaded.catalog;
    assert_eq!(catalog.linked_ability_pair(original), Some(original_pair));
    let primary = DenseId::from_index(next);
    let paired = DenseId::from_index(next + 1);
    assert_eq!(catalog.linked_ability_pair(primary), Some(paired));
    assert_eq!(
        catalog.ability(original_pair).expect("face pair").owner,
        AbilityOwner::Face(face)
    );
    assert_eq!(
        catalog.ability(paired).expect("token pair").owner,
        AbilityOwner::Token(token)
    );
    assert_eq!(
        catalog.intrinsic_abilities(AbilityOwner::Token(token)),
        Some(&[primary][..])
    );
    let report = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_current(
        catalog.tokens[0].name,
        &[primary],
        &[],
        &[],
    );
    assert!(report.is_complete(), "{:?}", report.errors);
}
