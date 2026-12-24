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

/// Intrinsic abilities follow the face's last printed ability.
pub(super) fn next_ordinal(abilities: &[CompiledAbility], face_index: usize) -> usize {
    let face_index_u32 = u32::try_from(face_index).expect("source face index fits u32");
    abilities
        .iter()
        // Companions count down from the end of the range, and a paradigm
        // trigger has its own number. The next printed place is before both.
        .filter(|ability| {
            ability.face_index == face_index_u32
                && ability.ordinal < vizier_content_magic::cipher_program::PARADIGM_ORDINAL
        })
        .map(|ability| usize::try_from(ability.ordinal).expect("ability ordinal fits usize"))
        .max()
        .map_or(0, |ordinal| {
            ordinal
                .checked_add(1)
                .expect("card ability ordinal has room for intrinsic mana")
        })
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
    let mut next_ordinal = next_ordinal(abilities, face_index);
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
        let compiled = crate::compiler::compile_oracle_fixture(
            source,
            &default_ruleset().expect("default ruleset"),
        )
        .expect("triome compiles");

        assert_eq!(compiled.abilities.len(), 5);
        for (ability, color) in
            compiled.abilities[2..]
                .iter()
                .zip([ManaColor::White, ManaColor::Black, ManaColor::Red])
        {
            let [player] = ability.program.parameters.as_slice() else {
                panic!("one controller");
            };
            let [
                vizier_rules::Operation::ConstInt { out: kind, value },
                vizier_rules::Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::AddResource,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                vizier_rules::Operation::Return,
            ] = ability.program.operations.as_slice()
            else {
                panic!("intrinsic mana program: {:?}", ability.program);
            };
            assert_eq!(*value, color as i64);
            assert_eq!(inputs.as_slice(), [*player, *kind, *count]);
            let activation = ability.spec.activation.as_ref().unwrap();
            assert!(activation.mana_ability && activation.taps_source);
        }
        let cycling = &compiled.abilities[1];
        assert_eq!(cycling.ordinal, 1);
        assert_eq!(cycling.spec.active_zones, [crate::AbilityZone::Hand]);
        let activation = cycling
            .spec
            .activation
            .as_ref()
            .expect("cycling activation");
        assert_eq!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::Cycle
        );
        assert_eq!(
            activation.mana_cost.as_ref().unwrap().symbols,
            [crate::ManaSymbol::Generic(3)]
        );
        equivalent_mana_is_deduplicated_without_losing_unrestricted_mana();
    }

    fn equivalent_mana_is_deduplicated_without_losing_unrestricted_mana() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Generic Plains","layout":"normal","type_line":"Land — Plains"}"#;
        let intrinsic =
            crate::ability_spec::mana_ability(None, true, false, vec![ManaColor::White], 1, false);
        let mut intrinsic_program = None;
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
            let added = compiled.abilities.last().expect("intrinsic");
            assert_eq!(added.ast, intrinsic);
            intrinsic_program.get_or_insert_with(|| added.program.clone());
        }
        let explicit = r#"{"oracle_id":"00000000-0000-4000-8000-000000000003","name":"Generic Plains","layout":"normal","type_line":"Land — Plains","oracle_text":"{T}: Add {W}."}"#;
        let compiled = crate::compile_oracle_fixture(explicit, &ruleset).expect("explicit mana");
        // Node lowering compiles the printed ability to the intrinsic
        // ability's program, so no second one is added.
        assert_eq!(compiled.abilities.len(), 1);
        assert!(crate::catalog_builder::display::is_node_lowered(
            &compiled.abilities[0]
        ));
        assert_eq!(
            Some(&compiled.abilities[0].program),
            intrinsic_program.as_ref()
        );
    }
}
