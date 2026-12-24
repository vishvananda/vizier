use crate::ability_spec::EffectSpec;
use crate::semantic_tag::text::EFFECT_CHANGE_TEXT_WORDS;
#[cfg(test)]
use crate::{TargetSpecPredicate, TextWordDomain};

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

    #[test]
    fn word_domains_compile_to_their_typed_substitutions() {
        for (phrase, domain) in [
            ("basic land type", TextWordDomain::BasicLandType),
            ("color word", TextWordDomain::Color),
        ] {
            let oracle = format!(
                "Change the text of target spell or permanent by replacing all instances of one {phrase} with another."
            );
            let card =
                crate::compiler_activated_tests::compile_activation_fixture(&oracle, "Instant");
            assert!(card.abilities[0].display.is_some());
            let operations = &card.abilities[0].program.operations;
            assert!(operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ChooseTextWordSubstitution,
                    inputs,
                    ..
                } if operations.iter().any(|constant| matches!(
                    constant,
                    vizier_rules::Operation::ConstInt { out, value }
                        if *value == domain as i64 && inputs.contains(out)
                ))
            )));
            assert_eq!(
                card.abilities[0].spec.targets[0].predicate,
                TargetSpecPredicate::SpellOrPermanent
            );
        }
    }
}
