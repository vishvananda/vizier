/// "Destroy target ... creature." as a structured spell whose target is the
/// conjunction predicate. Node lowering reads such a printed target as the
/// object predicate.
fn conjunction_card(required: &[&str], excluded: &[&str]) -> CompiledCard {
    let predicate = TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Creature],
        required_supertypes: vec![],
        required_subtypes: required.iter().map(|name| (*name).to_owned()).collect(),
        required_keywords: vec![],
        required_colors: vec![],
        excluded_types: vec![],
        excluded_colors: vec![],
        excluded_supertypes: vec![],
        excluded_subtypes: excluded.iter().map(|name| (*name).to_owned()).collect(),
        excluded_keywords: vec![],
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: vec![],
    };
    let ast = crate::ability_spec::spell_effects(
        vec![crate::ability_spec::one(predicate)],
        vec![EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed: true,
        }],
        None,
    );
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009801",
        "name": "Generic Target Removal", "layout": "normal", "mana_cost": "{W}",
        "type_line": "Instant",
    });
    compile_structured_card(
        serde_json::from_value(source).unwrap(),
        &[StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &default_ruleset().unwrap(),
    )
    .unwrap()
}

fn conjunction_artifact(required: &[&str], excluded: &[&str]) -> Vec<u8> {
    crate::artifact::encode_structured_fixture_artifact(
        vec![conjunction_card(required, excluded)],
        &default_ruleset().unwrap(),
    )
    .unwrap()
}

#[test]
fn target_conjunction_catalog_roundtrip_and_versions() {
    let artifact = conjunction_artifact(&["Soldier"], &[]);
    let loaded = load_cardpack(&artifact).unwrap();
    assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);
    assert!(
        loaded
            .catalog
            .programs
            .iter()
            .all(|program| program.version == vizier_rules::IR_VERSION)
    );
    let creature = loaded
        .catalog
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let soldier = loaded
        .catalog
        .registries
        .subtypes
        .id_for("Soldier")
        .unwrap();
    assert!(matches!(&loaded.catalog.abilities[0].targets[0].predicate,
        TargetPredicate::PermanentCharacteristics { required_types, required_subtypes, .. }
        if required_types == &[creature] && required_subtypes == &[soldier]
    ));
    for (tag, version) in [
        (1, 155_u16),
        (1, 157_u16),
        (2, 193_u16),
        (2, 188_u16),
        (2, 189_u16),
        (2, 195_u16),
        (4, 162_u16),
        (4, 168_u16),
    ] {
        let mut old = artifact.clone();
        let header = section_headers(&old)
            .into_iter()
            .find(|header| u16::from_le_bytes(old[*header..*header + 2].try_into().unwrap()) == tag)
            .unwrap();
        old[header + 2..header + 4].copy_from_slice(&version.to_le_bytes());
        assert!(matches!(
            load_cardpack(&old),
            Err(ArtifactError::UnsupportedSectionVersion { .. })
        ));
    }
    for subtypes in [
        vec![SubtypeId::from_index(u32::MAX)],
        vec![soldier, soldier],
    ] {
        let mut malformed = loaded.clone();
        let TargetPredicate::PermanentCharacteristics {
            required_subtypes, ..
        } = &mut malformed.catalog.abilities[0].targets[0].predicate
        else {
            panic!("conjunction")
        };
        *required_subtypes = subtypes;
        malformed.manifest.catalog_hash = malformed.catalog.canonical_hash();
        // Owned graph admission now applies the decoder's structural checks
        // before encoding can publish malformed target references.
        assert_eq!(
            encode_cardpack(&malformed),
            Err(ArtifactError::InvalidReference)
        );
    }
    reject_unknown_required_subtype(&artifact, creature, soldier);
    let mut unrestricted = loaded.catalog.clone();
    unrestricted.abilities[0].targets[0].predicate =
        TargetPredicate::PermanentSubtypes(vec![soldier]);
    let rendered = RulesTextRenderer::new(&unrestricted, ReminderPolicy::None)
        .render_card(unrestricted.cards[0].id)
        .plain_text(&unrestricted)
        .unwrap();
    assert_eq!(rendered, "Destroy target Soldier.");
    assert_required_color_and_combined_effects_round_trip_and_render();
}

#[test]
fn required_and_excluded_target_subtypes_render_from_artifact() {
    let artifact = conjunction_artifact(&["Soldier"], &["Wall"]);
    let loaded = load_cardpack(&artifact).unwrap();
    assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);
    let subtypes = &loaded.catalog.registries.subtypes;
    let soldier = subtypes.id_for("Soldier").unwrap();
    let wall = subtypes.id_for("Wall").unwrap();
    assert!(matches!(
        &loaded.catalog.abilities[0].targets[0].predicate,
        TargetPredicate::PermanentCharacteristics {
            required_subtypes, excluded_subtypes, ..
        } if required_subtypes == &[soldier] && excluded_subtypes == &[wall]
    ));
    let text = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(text, "Destroy target non-Wall Soldier creature.");
}

#[test]
fn target_required_subtypes_hash_distinguishes_semantics() {
    let card = conjunction_card(&["Soldier"], &[]);
    let original_hash = card.abilities[0].evidence_hash();
    let mut unconstrained = card.clone();
    let TargetSpecPredicate::PermanentCharacteristics {
        required_subtypes, ..
    } = &mut unconstrained.abilities[0].spec.targets[0].predicate
    else {
        panic!("conjunction")
    };
    required_subtypes.clear();
    assert_ne!(original_hash, unconstrained.abilities[0].evidence_hash());
    let artifact = conjunction_artifact(&["Soldier"], &[]);
    let loaded = load_cardpack(&artifact).unwrap();
    let original_hash = loaded.catalog.canonical_hash();
    let mut unconstrained = loaded.catalog.clone();
    let TargetPredicate::PermanentCharacteristics {
        required_subtypes, ..
    } = &mut unconstrained.abilities[0].targets[0].predicate
    else {
        panic!("conjunction")
    };
    required_subtypes.clear();
    assert_ne!(original_hash, unconstrained.canonical_hash());
}

fn reject_unknown_required_subtype(bytes: &[u8], creature: CardTypeId, soldier: SubtypeId) {
    let mut bytes = bytes.to_vec();
    let header = section_headers(&bytes)
        .into_iter()
        .find(|header| u16::from_le_bytes(bytes[*header..*header + 2].try_into().unwrap()) == 2)
        .unwrap();
    let length = u32::from_le_bytes(bytes[header + 4..header + 8].try_into().unwrap()) as usize;
    let version = u16::from_le_bytes(bytes[header + 2..header + 4].try_into().unwrap());
    let payload = &mut bytes[header + 40..header + 40 + length];
    let mut target = vec![16]; // Existing PermanentCharacteristics target tag.
    for value in [1, creature.index(), 1, soldier.index(), 0] {
        target.extend(value.to_le_bytes());
    }
    let offsets: Vec<_> = payload
        .windows(target.len())
        .enumerate()
        .filter_map(|(index, value)| (value == target).then_some(index))
        .collect();
    assert_eq!(offsets.len(), 1, "one typed target in the small catalog");
    payload[offsets[0] + 13..offsets[0] + 17].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut hash = vizier_core::CanonicalHasher::new(b"vizier-cardpack-section-v1");
    hash.u32(2);
    hash.u32(u32::from(version));
    hash.bytes(payload);
    bytes[header + 8..header + 40].copy_from_slice(&hash.finish().0);
    assert!(matches!(
        load_cardpack(&bytes),
        Err(ArtifactError::InvalidReference)
    ));
}
