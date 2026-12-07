use crate::{AbilityAst, compile_json_line, default_ruleset};

pub(crate) fn conditional_discounts_preserve_programs_and_hashes() {
    use crate::self_spell_cost_reduction::{hash_effect, parts, program};
    use vizier_core::CanonicalHasher;
    use vizier_rules::RestrictionKind;

    for amount in [1, 2, 7] {
        for (clause, restriction, bargained) in [
            (
                format!("This spell costs {{{amount}}} less to cast if it's bargained."),
                RestrictionKind::SelfSpellCostReductionIfBargained,
                true,
            ),
            (
                format!(
                    "Raid — This spell costs {{{amount}}} less to cast if you attacked this turn."
                ),
                RestrictionKind::SelfSpellCostReductionIfControllerAttacked,
                false,
            ),
        ] {
            let text = if bargained {
                format!("Bargain\n{clause}\nTrample")
            } else {
                clause
            };
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000003900",
                "name": "Generic Conditional Discount", "layout": "normal",
                "mana_cost": "{3}{G}", "type_line": "Creature — Pirate",
                "oracle_text": text, "power": "3", "toughness": "3",
            })
            .to_string();
            let card = compile_json_line(&source, &default_ruleset().unwrap())
                .expect("conditional discount");
            let effect = card
                .abilities
                .iter()
                .find_map(|ability| {
                    let AbilityAst::StaticEffects { effects, .. } = &ability.ast else {
                        return None;
                    };
                    effects.iter().find(|effect| parts(effect).is_some())
                })
                .expect("static discount");
            let (parsed_amount, basis) = parts(effect).expect("typed discount");
            assert_eq!(parsed_amount, amount);
            assert_eq!(
                program(parsed_amount, basis),
                crate::compiler_effects::constant_restriction_program(
                    vec![i64::from(amount)],
                    restriction,
                ),
            );
            let mut actual = CanonicalHasher::new(b"conditional-discount-regression");
            assert!(hash_effect(&mut actual, effect));
            let mut historical = CanonicalHasher::new(b"conditional-discount-regression");
            if bargained {
                crate::semantic_tag::hash_extended_tag(
                    &mut historical,
                    crate::semantic_tag::mana::EFFECT_SELF_SPELL_COST_REDUCTION_IF_BARGAINED,
                );
            } else {
                historical.tag(250);
            }
            historical.u32(amount);
            assert_eq!(actual.finish(), historical.finish());
        }
    }
}
