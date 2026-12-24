use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, normalize_oracle_for_comparison, ruleset_for_cards,
};

fn source(text: &str, types: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000a41",
        "name": "Generic Assigned Aura",
        "layout": "normal",
        "type_line": types,
        "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string()
}

fn compile(text: &str, types: &str) -> crate::CompiledCard {
    let source = source(text, types);
    compile_json_line(&source, &default_ruleset().expect("ruleset"))
        .unwrap_or_else(|failure| panic!("{:#?}", failure.diagnostics))
}

fn assert_renders(text: &str, types: &str) {
    let source = source(text, types);
    let base = default_ruleset().expect("ruleset");
    let compiled = compile(text, types);
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    let linked = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("link");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        normalize_oracle_for_comparison(&report.plain_text(&catalog).expect("rendered text"), &[]),
        normalize_oracle_for_comparison(text, &[]),
    );
    let bytes =
        crate::compile_cardpack_artifact(&source, &evidence).expect("Aura cardpack artifact");
    let loaded = crate::load_cardpack(&bytes).expect("decode Aura artifact");
    assert_eq!(crate::encode_cardpack(&loaded).expect("re-encode"), bytes);
}

pub(crate) fn enchant_artifact_you_control_uses_source_controller_targeting() {
    use crate::{PermanentType, TargetSpecPredicate, TargetSpecPredicateInput};
    use vizier_rules::ObjectPredicate;

    let compiled = compile("Enchant artifact you control", "Enchantment — Aura");
    let TargetSpecPredicate::ObjectMatching {
        domain,
        predicate,
        inputs,
    } = &compiled.abilities[0].spec.targets[0].predicate
    else {
        panic!("expected a controlled artifact target");
    };
    assert_eq!(*domain, vizier_content_magic::TargetObjectDomain::Permanent);
    let controller = u16::try_from(
        inputs
            .iter()
            .position(|input| *input == TargetSpecPredicateInput::Controller)
            .expect("controller input"),
    )
    .unwrap();
    let ObjectPredicate::All(parts) = predicate else {
        panic!("expected artifact and controller predicates");
    };
    assert_eq!(inputs.len(), 1);
    assert_eq!(parts.len(), 2);
    assert!(parts.contains(&ObjectPredicate::CardTypes(
        PermanentType::Artifact.runtime_bit()
    )));
    assert!(parts.contains(&ObjectPredicate::ControlledBy(controller)));
}

pub(crate) fn attached_base_power_toughness_compiles_and_renders() {
    for stats in ["4/5", "0/0"] {
        assert_renders(
            &format!("Enchant creature\nEnchanted creature has base power and toughness {stats}."),
            "Enchantment — Aura",
        );
    }
    assert_renders(
        "Enchant creature\nEnchanted creature has base power and toughness 0/2.",
        "Enchantment — Aura",
    );
}

pub(crate) fn attached_ward_compiles_as_a_granted_trigger_and_renders() {
    for (subject, enchant) in [("creature", "creature"), ("permanent", "artifact")] {
        assert_renders(
            &format!("Enchant {enchant}\nEnchanted {subject} has ward {{2}}."),
            "Enchantment — Aura",
        );
    }
    assert_renders(
        "Enchant artifact you control\nEnchanted permanent has ward {1}.",
        "Enchantment — Aura",
    );
}

pub(crate) fn conditional_attached_flying_accepts_either_color() {
    for (keyword, colors) in [("vigilance", "green or blue"), ("flying", "white or red")] {
        assert_renders(
            &format!(
                "Enchant creature\nEnchanted creature has {keyword} as long as you control a {colors} permanent."
            ),
            "Enchantment — Aura",
        );
    }
    assert_renders(
        "Enchant creature\nEnchanted creature gets +2/+2.\nEnchanted creature has flying as long as you control a red or white permanent.",
        "Enchantment — Aura",
    );
}

pub(crate) fn assigned_aura_sources_compile_to_cardpacks() {
    let mut sources = Vec::new();
    let mut compiled_cards = Vec::new();
    for (oracle_id, name, mana_cost, text) in [
        (
            "8054092a-1940-4f4b-991d-81f4d384cdb1",
            "Hardlight Containment",
            "{W}",
            "Enchant artifact you control\nWhen this Aura enters, exile target creature an opponent controls until this Aura leaves the battlefield.\nEnchanted permanent has ward {1}.",
        ),
        (
            "bda363b6-4be1-4415-8b3e-92882df1f630",
            "Illusory Wrappings",
            "{2}{U}",
            "Enchant creature\nEnchanted creature has base power and toughness 0/2.",
        ),
        (
            "7ebaeef0-4e4c-4bf0-85dd-07c6b6be0741",
            "Reduce in Stature",
            "{2}{U}",
            "Enchant creature\nEnchanted creature has base power and toughness 0/2.",
        ),
        (
            "5fe13418-c63c-4f3c-9a42-7ab06949e3cd",
            "Jeskai Runemark",
            "{2}{U}",
            "Enchant creature\nEnchanted creature gets +2/+2.\nEnchanted creature has flying as long as you control a red or white permanent.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "mana_cost": mana_cost,
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let compiled = compile_json_line(&source, &default_ruleset().expect("ruleset"))
            .unwrap_or_else(|failure| panic!("{name}: {:#?}", failure.diagnostics));
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed, "{name}");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
            .unwrap_or_else(|failure| panic!("{name}: {failure}"));
        crate::compile_cardpack_artifact(&source, &evidence)
            .unwrap_or_else(|failure| panic!("{name}: {failure}"));
        sources.push(source);
        compiled_cards.push(compiled);
    }
    let evidence = crate::draft_evidence(&compiled_cards).expect("combined card evidence");
    crate::compile_cardpack_artifact(&sources.join("\n"), &evidence)
        .expect("combined assigned cardpack artifact");
}
