use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, Register,
    RestrictionKind, ValueType,
};

use crate::AffinityQuality;
#[cfg(test)]
use crate::PermanentType;

pub(super) fn program(quality: &AffinityQuality) -> Program {
    match quality {
        AffinityQuality::PermanentType(kind) => {
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(kind.runtime_bit())],
                RestrictionKind::AffinityForPermanentType,
            )
        }
        AffinityQuality::Tokens => crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::AffinityForTokens,
        ),
        AffinityQuality::Subtype(name) => {
            let subtype = Register::new(0, ValueType::Subtype);
            Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: ProgramKind::ContinuousContribution,
                parameters: Vec::new(),
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([Capability::CostCalculation]),
                operations: vec![
                    Operation::ConstSubtype {
                        out: subtype,
                        value: name.clone(),
                    },
                    Operation::EmitRestriction {
                        kind: RestrictionKind::AffinityForSubtype,
                        inputs: vec![subtype],
                    },
                    Operation::Return,
                ],
            }
        }
    }
}

pub(super) fn hash_quality(hash: &mut vizier_core::CanonicalHasher, quality: &AffinityQuality) {
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::mana::EFFECT_AFFINITY);
    match quality {
        AffinityQuality::PermanentType(kind) => {
            hash.u32(1);
            hash.u32(u32::from(kind.runtime_bit()));
        }
        AffinityQuality::Subtype(name) => {
            hash.u32(2);
            hash.bytes(name.as_bytes());
        }
        AffinityQuality::Tokens => hash.u32(3),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{AffinityQuality, Operation, PermanentType, ProgramKind, RestrictionKind, program};
    use crate::{compile_json_line, default_ruleset};

    fn affinity_subtypes_render_singular_names_from_catalog() {
        let ruleset = default_ruleset().expect("ruleset");
        for (plural, singular) in [
            ("Plains", "Plains"),
            ("Equipment", "Equipment"),
            ("Forests", "Forest"),
            ("Islands", "Island"),
            ("Swamps", "Swamp"),
            ("Mountains", "Mountain"),
        ] {
            let oracle_text = format!(
                "Affinity for {plural} (This spell costs {{1}} less to cast for each {singular} you control.)"
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a004",
                "name": "Generic Subtype Affinity",
                "layout": "normal",
                "type_line": "Artifact Creature — Golem",
                "mana_cost": "{6}",
                "oracle_text": oracle_text,
                "power": "3",
                "toughness": "4",
                "keywords": ["Affinity"],
            });
            let compiled = crate::compiler::compile_oracle_fixture(&source.to_string(), &ruleset)
                .expect("affinity");
            assert!(
                matches!(compiled.abilities[0].program.operations.as_slice(),
                    [Operation::ConstSubtype { out, value },
                     Operation::EmitRestriction { kind: RestrictionKind::AffinityForSubtype, inputs },
                     Operation::Return] if value.as_str() == singular && inputs == &[*out]
                )
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .expect("rules text");
            assert_eq!(rendered, format!("Affinity for {plural}"));
        }
    }

    pub(crate) fn compiles_artifact_and_land_affinity_from_oracle_text() {
        affinity_subtypes_render_singular_names_from_catalog();
        affinity_keyword_order_survives_artifact_and_current_text_round_trips();
        let ruleset = default_ruleset().expect("ruleset");
        for (oracle_id, name, text, keywords) in [
            (
                "00000000-0000-4000-8000-00000000a001",
                "Generic Artifact Affinity",
                "Affinity for artifacts (This spell costs {1} less to cast for each artifact you control.)",
                "[\"Affinity\"]",
            ),
            (
                "00000000-0000-4000-8000-00000000a002",
                "Generic Forest Affinity",
                "Affinity for Forests (This spell costs {1} less to cast for each Forest you control.)",
                "[\"Affinity\"]",
            ),
            (
                "00000000-0000-4000-8000-00000000a003",
                "Generic Swamp Affinity",
                "Affinity for Swamps (This spell costs {1} less to cast for each Swamp you control.)\\nFear (This creature can't be blocked except by artifact creatures and/or black creatures.)",
                "[\"Affinity\",\"Fear\"]",
            ),
        ] {
            let source = format!(
                r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","type_line":"Artifact Creature — Golem","mana_cost":"{{5}}","oracle_text":"{text}","power":"3","toughness":"2","keywords":{keywords}}}"#,
            );
            let compiled = compile_json_line(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            assert!(compiled.coverage.diagnostics.is_empty(), "{name}");
            assert!(
                compiled
                    .card
                    .keywords
                    .iter()
                    .any(|keyword| keyword == "Affinity")
            );
        }
    }

    pub(crate) fn affinity_programs_decode_only_their_typed_quality() {
        for quality in [
            AffinityQuality::PermanentType(PermanentType::Artifact),
            AffinityQuality::Subtype("Forest".to_owned()),
            AffinityQuality::Tokens,
        ] {
            let mut encoded = program(&quality);
            assert_eq!(crate::decode_affinity(&encoded), Some(quality));
            encoded.kind = ProgramKind::Resolution;
            assert_eq!(crate::decode_affinity(&encoded), None);
        }
    }

    fn affinity_keyword_order_survives_artifact_and_current_text_round_trips() {
        use crate::{ReminderPolicy, RulesTextRenderer};

        let ruleset = default_ruleset().expect("ruleset");
        for quality in ["artifacts", "enchantments", "Citizens", "Mountains"] {
            let singular = &quality[..quality.len() - 1];
            for (leading, activated) in [(true, false), (false, false), (true, true)] {
                for keywords in [vec!["Flying"], vec!["Affinity", "Flying"]] {
                    let affinity = format!(
                        "Affinity for {quality} (This spell costs {{1}} less to cast for each {singular} you control.)"
                    );
                    let mut oracle = if leading {
                        format!("{affinity}\nFlying")
                    } else {
                        format!("Flying\n{affinity}")
                    };
                    if activated {
                        oracle.push_str("\n{R}: This creature gets +1/+0 until end of turn.");
                    }
                    let source = serde_json::json!({
                        "oracle_id": "00000000-0000-4000-8000-00000000a004",
                        "name": "Generic Flying Affinity Creature",
                        "layout": "normal", "type_line": "Artifact Creature — Golem",
                        "mana_cost": "{4}{U}", "power": "3", "toughness": "3",
                        "oracle_text": oracle, "keywords": keywords,
                    })
                    .to_string();
                    let compiled = compile_json_line(&source, &ruleset).expect("compile affinity");
                    let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
                    let artifact =
                        crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
                    let pack = crate::load_cardpack(&artifact).expect("load");
                    assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
                    let catalog = &pack.catalog;
                    let card = &catalog.cards[0];
                    let face = catalog.face(card.default_face).expect("face");
                    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
                    let report = renderer.render_card(card.id);
                    assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
                    // Node lowering keeps no reminder text.
                    let printed = oracle
                        .lines()
                        .map(|line| line.split(" (").next().unwrap_or(line))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let text = report.plain_text(catalog).expect("text");
                    assert_eq!(text, printed);
                    let current =
                        renderer.render_current(card.name, &face.abilities, &face.keywords, &[]);
                    assert!(current.is_complete(), "{oracle}: {:?}", current.errors);
                    assert_eq!(current.plain_text(catalog).expect("current text"), text);
                }
            }
        }
    }
}
