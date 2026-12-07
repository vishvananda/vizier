use crate::ability_spec::{EffectSpec, one, spell_effects};
use crate::semantic_tag::text::EFFECT_CHANGE_TEXT_WORDS;
use crate::{AbilityAst, TargetSpecPredicate, TextWordDomain};

pub(crate) fn change_text_words(
    domain: TextWordDomain,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::SpellOrPermanent)],
            vec![EffectSpec::ChangeTextWords(domain)],
            None,
        ),
        "spell.change_text_words",
        "continuous.text_word_substitution",
    )
}

pub(super) const fn structured_metadata() -> (&'static str, &'static str) {
    (
        "structured.change_text_words",
        "continuous.text_word_substitution",
    )
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::ChangeTextWords(domain) = effect else {
        return false;
    };
    hash.tag(EFFECT_CHANGE_TEXT_WORDS);
    hash.tag((*domain as u8).saturating_add(1));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_core::CanonicalHasher;

    #[test]
    fn word_domains_compile_to_their_typed_substitutions() {
        for (phrase, domain) in [
            ("basic land type", TextWordDomain::BasicLandType),
            ("color word", TextWordDomain::Color),
        ] {
            let card = crate::compiler_activated_tests::compile_activation_fixture(
                &format!(
                    "Change the text of target spell or permanent by replacing all instances of one {phrase} with another."
                ),
                "Instant",
            );
            assert_eq!(
                card.abilities[0].spec.effects,
                [EffectSpec::ChangeTextWords(domain)]
            );
            assert_eq!(
                card.abilities[0].spec.targets[0].predicate,
                TargetSpecPredicate::SpellOrPermanent
            );
        }
    }

    #[test]
    fn canonical_encoding_is_distinct_from_copy_effects() {
        let mut text_words = CanonicalHasher::new(b"effect-spec-test");
        assert!(hash_effect(
            &mut text_words,
            &EffectSpec::ChangeTextWords(TextWordDomain::Color)
        ));

        let mut copy = CanonicalHasher::new(b"effect-spec-test");
        assert!(crate::compiler_copy::hash_effect(
            &mut copy,
            &EffectSpec::BecomeCopyTargetCreature
        ));

        assert_ne!(text_words.finish(), copy.finish());
    }
}
