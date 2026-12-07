//! Intrinsic mana abilities granted by basic land subtypes.

use crate::CardCoverage;
use crate::source::NormalizedFace;
use vizier_rules::Ruleset;

use super::{CompiledAbility, LowerRequest, lower_and_record};

pub(super) fn has_intrinsic_mana(face: &NormalizedFace) -> bool {
    face.type_line
        .card_types
        .iter()
        .any(|value| value == "Land")
        && !crate::compiler_numeric::basic_land_colors(&face.type_line.subtypes).is_empty()
}

pub(super) fn lower_for_face(
    face: &NormalizedFace,
    face_index: usize,
    ruleset: &Ruleset,
    abilities: &mut Vec<CompiledAbility>,
    coverage: &mut CardCoverage,
) {
    if !has_intrinsic_mana(face) {
        return;
    }
    let intrinsic_mana = crate::compiler_numeric::basic_land_colors(&face.type_line.subtypes);
    if intrinsic_mana.is_empty() {
        return;
    }

    let face_index_u32 = u32::try_from(face_index).expect("source face index fits u32");
    let mut next_ordinal = abilities
        .iter()
        .filter(|ability| ability.face_index == face_index_u32)
        .map(|ability| usize::try_from(ability.ordinal).expect("ability ordinal fits usize"))
        .max()
        .map_or(0, |ordinal| {
            ordinal
                .checked_add(1)
                .expect("card ability ordinal has room for intrinsic mana")
        });

    for color in intrinsic_mana {
        let ast = crate::ability_spec::mana_ability(None, true, false, vec![color], 1, false);
        // Only an equivalent unrestricted ability supplies the intrinsic one.
        // A printed ability with extra costs or conditions must coexist with it.
        if abilities
            .iter()
            .any(|ability| ability.face_index == face_index_u32 && ability.ast == ast)
        {
            continue;
        }
        lower_and_record(
            LowerRequest {
                ast,
                syntax: "structured.basic_land_mana",
                mechanic: "mana.add_one",
                source: String::new(),
                face: face_index,
                ability: next_ordinal,
            },
            ruleset,
            abilities,
            coverage,
        );
        next_ordinal = next_ordinal
            .checked_add(1)
            .expect("card ability ordinal has room for intrinsic mana");
    }
}

#[cfg(test)]
pub(super) mod tests {
    use crate::default_ruleset;
    use crate::{AbilityAst, ManaColor};

    pub(crate) fn basic_land_subtypes_add_mana_abilities_alongside_oracle_abilities() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Triome","layout":"normal","type_line":"Land — Mountain Plains Swamp","oracle_text":"({T}: Add {R}, {W}, or {B}.)\nThis land enters tapped.\nCycling {3} ({3}, Discard this card: Draw a card.)","keywords":["Cycling"]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &default_ruleset().expect("default ruleset"))
                .expect("triome compiles");

        let mana_abilities = compiled
            .abilities
            .iter()
            .filter_map(|ability| {
                let AbilityAst::ActivatedEffects {
                    activation,
                    effects,
                    ..
                } = &ability.ast
                else {
                    return None;
                };
                if !activation.mana_ability {
                    return None;
                }
                let [
                    crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                        choices,
                        ..
                    }),
                ] = effects.as_slice()
                else {
                    panic!("mana ability adds mana");
                };
                assert_eq!(choices.len(), 1);
                assert_eq!(choices[0].len(), 1);
                Some((ability.ordinal, choices[0][0]))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            mana_abilities,
            vec![
                (2, ManaColor::White),
                (3, ManaColor::Black),
                (4, ManaColor::Red),
            ],
        );
        let cycling = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "card_flow.cycling")
            .expect("cycling ability");
        assert_eq!(cycling.ordinal, 1);
        assert!(matches!(&cycling.ast,
            AbilityAst::ActivatedEffects { activation, .. }
                if activation.mana_cost.as_ref().is_some_and(|cost|
                    cost.symbols == [crate::ManaSymbol::Generic(3)])
                    && activation.active_zones == Some(vec![crate::AbilityZone::Hand])
                    && activation.source_disposition == crate::ActivationSourceDisposition::Discard
        ));
        let mut typed_source: crate::CardSource = serde_json::from_str(source).expect("source");
        typed_source.oracle_text = Some(String::new());
        let structured = compiled.abilities[..2]
            .iter()
            .map(|ability| crate::StructuredAbility {
                face_index: ability.face_index,
                ordinal: ability.ordinal,
                ast: ability.ast.clone(),
            })
            .collect::<Vec<_>>();
        let typed = crate::compile_structured_card(
            typed_source,
            &structured,
            &default_ruleset().expect("ruleset"),
        )
        .expect("structured triome");
        assert_eq!(typed.abilities.len(), compiled.abilities.len());
        for (oracle, structured) in compiled.abilities.iter().zip(&typed.abilities) {
            assert_eq!(oracle.spec, structured.spec);
            assert_eq!(oracle.program, structured.program);
        }
        equivalent_mana_is_deduplicated_without_losing_unrestricted_mana();
    }

    fn equivalent_mana_is_deduplicated_without_losing_unrestricted_mana() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Generic Plains","layout":"normal","type_line":"Land — Plains"}"#;
        let intrinsic =
            crate::ability_spec::mana_ability(None, true, false, vec![ManaColor::White], 1, false);
        for variant in 0..4 {
            let mut ast = intrinsic.clone();
            let AbilityAst::ActivatedEffects { activation, .. } = &mut ast else {
                panic!("mana activation");
            };
            match variant {
                0 => {}
                1 => activation.source_disposition = crate::ActivationSourceDisposition::Sacrifice,
                2 => activation.active_zones = Some(vec![crate::AbilityZone::Hand]),
                _ => activation.timing = crate::ActivationTiming::Sorcery,
            }
            let compiled = crate::compile_structured_card(
                serde_json::from_str(source).expect("source"),
                &[crate::StructuredAbility {
                    face_index: 0,
                    ordinal: 0,
                    ast,
                }],
                &ruleset,
            )
            .expect("typed land");
            assert_eq!(compiled.abilities.len(), if variant == 0 { 1 } else { 2 });
            assert_eq!(compiled.abilities.last().expect("intrinsic").ast, intrinsic);
        }
        let explicit = r#"{"oracle_id":"00000000-0000-4000-8000-000000000003","name":"Generic Plains","layout":"normal","type_line":"Land — Plains","oracle_text":"{T}: Add {W}."}"#;
        let compiled = crate::compile_oracle_fixture(explicit, &ruleset).expect("explicit mana");
        assert_eq!(compiled.abilities.len(), 1);
        assert_eq!(compiled.abilities[0].ast, intrinsic);
    }
}
