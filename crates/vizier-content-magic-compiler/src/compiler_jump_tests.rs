/// Equipment spells and equip abilities, as the two groups of one predicate.
fn equipment_restriction() -> crate::ManaSpendRestrictionSpec {
    use crate::{ManaPayments, ManaSpendAtom, ManaSpendQualitySpec, ManaSpendSubjectFact};
    let term = |group, payments, atom| {
        Some(crate::ManaSpendTerm {
            group,
            payments,
            negated: false,
            atom,
        })
    };
    let mut terms = [None; crate::MAXIMUM_MANA_SPEND_RESTRICTIONS];
    terms[0] = term(
        0,
        ManaPayments::CAST,
        ManaSpendAtom::Quality(ManaSpendQualitySpec::Subtype("Equipment")),
    );
    terms[1] = term(
        1,
        ManaPayments::ACTIVATE,
        ManaSpendAtom::Subject(ManaSpendSubjectFact::Equip),
    );
    crate::ManaSpendRestrictionSpec::Predicate(crate::ManaSpendPredicateSpec {
        terms,
        riders: [None; crate::MAXIMUM_MANA_SPEND_RIDERS],
    })
}

pub(crate) fn jump_and_equipment_mana_compile_roundtrip_and_render() {
    let ruleset = crate::default_ruleset().unwrap();
    for (prefix, subject) in ["", "Jump — "].into_iter().flat_map(|prefix| {
        [
            "this creature",
            "Generic Jumper, Sky Knight",
            "Generic Jumper",
        ]
        .map(|subject| (prefix, subject))
    }) {
        let text = format!(
            "{prefix}During your turn, {subject} has flying.\n{{T}}: Add {{R}}. Spend this mana only to cast an Equipment spell or activate an equip ability."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a133",
            "name": "Generic Jumper, Sky Knight", "layout": "normal", "mana_cost": "{R}",
            "type_line": "Creature — Knight", "power": "1", "toughness": "1",
            "oracle_text": text, "keywords": if prefix.is_empty() { vec![] } else { vec!["Jump"] }
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
        assert_eq!(
            compiled.abilities.len(),
            2,
            "ability word is not intrinsic flying"
        );
        assert_eq!(
            compiled.abilities[1]
                .spec
                .activation
                .as_ref()
                .unwrap()
                .mana_spend_restrictions,
            [equipment_restriction()]
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
            .render_card(decoded.catalog.cards[0].id)
            .plain_text(&decoded.catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}
