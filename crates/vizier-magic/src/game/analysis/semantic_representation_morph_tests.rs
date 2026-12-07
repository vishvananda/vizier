use super::*;

#[test]
fn morph_public_profile_limits_assignments_without_identifying_the_hidden_card() {
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a137","name":"Generic Blue Morph","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Morph {U}","power":"3","toughness":"1","keywords":["Morph"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a138","name":"Generic Green Morph","layout":"normal","mana_cost":"{5}","type_line":"Creature — Beast","oracle_text":"Morph {G}","power":"6","toughness":"6","keywords":["Morph"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a143","name":"Generic Megamorph Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Megamorph {U}","power":"3","toughness":"1","keywords":["Megamorph"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a144","name":"Generic Disguise Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Disguise {U}","power":"3","toughness":"1","keywords":["Disguise"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a139","name":"Generic Ordinary Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"","power":"3","toughness":"1","keywords":[]}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).expect("generic cards");
    let profile = SemanticOpaqueFaceDown {
        rule: crate::game::morph::MORPH_FACE_DOWN,
        cast_method: Some(crate::game::morph::MORPH_FACE_DOWN),
        mask_payment: None,
    };
    assert!(profile.supported_public_profile());
    for name in [
        "Generic Blue Morph",
        "Generic Green Morph",
        "Generic Megamorph Subject",
    ] {
        assert!(profile.permits_card(&pack, pack.id_for_name(name).unwrap()));
    }
    for name in ["Generic Ordinary Subject", "Generic Disguise Subject"] {
        assert!(!profile.permits_card(&pack, pack.id_for_name(name).unwrap()));
    }
    for changed in [
        SemanticOpaqueFaceDown {
            cast_method: None,
            ..profile.clone()
        },
        SemanticOpaqueFaceDown {
            cast_method: Some(crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
            ..profile.clone()
        },
        SemanticOpaqueFaceDown {
            mask_payment: Some(Vec::new()),
            ..profile.clone()
        },
    ] {
        assert!(!changed.supported_public_profile());
    }
}

#[test]
fn face_down_profiles_keep_physical_assignments_out_of_recipient_facts() {
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a140","name":"Generic Disguise Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Disguise {U}","power":"3","toughness":"1","keywords":["Disguise"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a141","name":"Generic Foretell Subject","layout":"normal","mana_cost":"{5}","type_line":"Creature — Beast","oracle_text":"Foretell {U}","power":"2","toughness":"2","keywords":["Foretell"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a142","name":"Generic Ordinary Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"","power":"3","toughness":"1","keywords":[]}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
    for (rule, cast_method, allowed) in [
        (
            crate::game::morph::DISGUISE_FACE_DOWN,
            Some(crate::game::morph::DISGUISE_FACE_DOWN),
            Some("Generic Disguise Subject"),
        ),
        (
            crate::game::foretell::FORETELL_FACE_DOWN,
            None,
            Some("Generic Foretell Subject"),
        ),
        (crate::game::manifest::MANIFEST_FACE_DOWN, None, None),
    ] {
        let profile = SemanticOpaqueFaceDown {
            rule,
            cast_method,
            mask_payment: None,
        };
        assert!(profile.supported_public_profile());
        for name in [
            "Generic Disguise Subject",
            "Generic Foretell Subject",
            "Generic Ordinary Subject",
        ] {
            assert_eq!(
                profile.permits_card(&pack, pack.id_for_name(name).unwrap()),
                allowed.is_none_or(|expected| name == expected)
            );
        }
        assert!(
            !SemanticOpaqueFaceDown {
                mask_payment: Some(Vec::new()),
                ..profile.clone()
            }
            .supported_public_profile()
        );
        assert!(
            !SemanticOpaqueFaceDown {
                cast_method: cast_method.map_or(Some(rule), |_| None),
                ..profile
            }
            .supported_public_profile()
        );
    }
}
