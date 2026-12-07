//! Chroma is an ability word. Colored symbols are a typed quantity, independent
//! of the instruction consuming them and of mana paid to cast the card.
use crate::{AbilityAst, CharacteristicCount, EffectSpec};
use vizier_content_text::effect::CountBasis;
use vizier_rules::{Operation, Register, ValueType};

pub(crate) fn subject_mana_cost_pump(
    selector: crate::StaticPermanentSelector,
    color: crate::ManaColor,
    power: i64,
    toughness: i64,
    labelled: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            crate::EffectPrimitive::ScaleCharacteristics {
                count: CountBasis::SubjectMeasure(CharacteristicCount::OwnManaSymbols(color)),
                changes: crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
                selector,
            },
        )),
        "static.chroma_subject_cost",
        if labelled {
            "chroma.subject_cost"
        } else {
            "mana_symbols.subject_cost"
        },
    )
}

pub(super) fn lower_static(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
        count: CountBasis::SubjectMeasure(count),
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                ..
            },
        ..
    }) = effect
    else {
        return None;
    };
    let mut program =
        crate::compiler_count_scaled::static_power_toughness_program(*count, *power, *toughness);
    let subject = Register::new(7, ValueType::Object);
    program.parameters.push(subject);
    let Operation::Query { inputs, .. } = &mut program.operations[1] else {
        return None;
    };
    inputs[0] = subject;
    Some(program)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
        count: CountBasis::SubjectMeasure(count),
        changes,
        selector,
    }) = effect
    else {
        return false;
    };
    // The subject binding is part of the semantic structure, separate from source measures.
    hash.bytes(b"subject-characteristic-measure-v1");
    hash.i64(count.runtime_tag());
    for amount in changes.values {
        hash.i64(amount);
    }
    crate::hash::hash_static_selector(hash, selector);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn chroma_generic_forms_compile_render_and_round_trip() {
        let ruleset = default_ruleset().unwrap();
        for (index, (kind, text, power, toughness)) in [
            ("Sorcery", "Reveal any number of cards in your hand. You gain 2 life for each green mana symbol in those cards' mana costs.", None, None),
            ("Enchantment", "Each creature you control gets +1/+1 for each white mana symbol in its mana cost.", None, None),
            ("Creature — Elemental", "Generic's power and toughness are each equal to the number of black mana symbols in the mana costs of cards in your graveyard.", Some("*"), Some("*")),
            ("Creature — Wizard", "When this creature enters, create a 0/1 white Goat creature token for each white mana symbol in the mana costs of permanents you control.", Some("1"), Some("2")),
        ].into_iter().enumerate() {
            for label in [false, true] {
                let oracle = format!("{}{text}", if label { "Chroma — " } else { "" });
                let mut source = serde_json::json!({
                    "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 9000 + index),
                    "name": "Generic", "layout": "normal", "mana_cost": "{3}{W}",
                    "type_line": kind, "oracle_text": oracle, "keywords": if label { vec!["Chroma"] } else { vec![] },
                });
                if let Some(power) = power { source["power"] = power.into(); }
                if let Some(toughness) = toughness { source["toughness"] = toughness.into(); }
                let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("chroma compiles");
                let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
                let artifact = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
                let loaded = crate::load_cardpack(&artifact).unwrap();
                let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
                let catalog = build_catalog(vec![card], &linked).unwrap();
                assert_eq!(catalog.canonical_hash(), loaded.catalog.canonical_hash());
                let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
            }
        }
    }
}
