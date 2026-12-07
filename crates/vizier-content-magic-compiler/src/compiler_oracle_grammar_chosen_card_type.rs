//! Exact source shapes for an entering card-type choice and dependent cost rule.
//! These predicates do not admit cards or allocate any wire tags.
use oracle_ir_grammar::model::ir;

pub(super) fn chooses_card_type_as_enters(ability: &ir::Ability) -> bool {
    use ir::{
        ChoiceCount, Expr, Instruction, ObjectFilter, ObjectRef, Operation, PlayerRef, PlayerSet,
        ReplacementActive, ReplacementEvent, ValueKind,
    };
    let ir::Ability::Replacement {
        active: ReplacementActive::SourceEntering,
        event:
            ReplacementEvent::Enter {
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
        body,
    } = ability
    else {
        return false;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseValue {
                    choosers: PlayerSet::One(PlayerRef::AbilityController),
                    kind: ValueKind::CardType,
                    terms,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    matches!(terms.count, ChoiceCount::Exactly(Expr::Constant(1)))
        && terms.options.is_empty()
        && terms.except.is_empty()
        && !terms.ordered
        && !terms.random
        && !terms.secret
        && !terms.unchosen
}

pub(super) fn chosen_type_generic_one_reduction(ability: &ir::Ability) -> bool {
    use ir::{
        Change, EffectSubjects, Expr, ObjectFilter, PlayerRef, PlayerRule, PlayerSet,
        SpellCostModifier, StaticKind, ValueKind,
    };
    let ir::Ability::Static {
        kind: StaticKind::Ordinary,
        affected: EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
        changes,
    } = ability
    else {
        return false;
    };
    let [
        Change::PlayerRule(PlayerRule::SpellCost {
            spells: ObjectFilter::Chosen(ValueKind::CardType),
            modifier:
                SpellCostModifier::Reduce {
                    reductions,
                    spill_into_generic: true,
                },
        }),
    ] = changes.as_slice()
    else {
        return false;
    };
    matches!(
        reductions.as_slice(),
        [ir::ManaReduction {
            color: None,
            amount: Expr::Constant(1)
        }]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_umori_choice_and_reduction_are_exact_and_independent() {
        let original: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("testdata/umori-v239-abilities.json")).unwrap();
        let entry: ir::Ability = serde_json::from_value(original[1].clone()).unwrap();
        let reduction: ir::Ability = serde_json::from_value(original[2].clone()).unwrap();
        assert!(chooses_card_type_as_enters(&entry));
        assert!(chosen_type_generic_one_reduction(&reduction));
        assert!(!chooses_card_type_as_enters(&reduction));
        assert!(!chosen_type_generic_one_reduction(&entry));
        let mut choice = original[1].clone();
        choice["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["kind"] =
            "CreatureType".into();
        assert!(!chooses_card_type_as_enters(
            &serde_json::from_value(choice).unwrap()
        ));
        let mut cost = original[2].clone();
        cost["args"]["changes"][0]["args"]["SpellCost"]["modifier"]["Reduce"]["reductions"][0]["amount"]
            ["args"] = 2.into();
        assert!(!chosen_type_generic_one_reduction(
            &serde_json::from_value(cost).unwrap()
        ));
        let mut spill = original[2].clone();
        spill["args"]["changes"][0]["args"]["SpellCost"]["modifier"]["Reduce"]["spill_into_generic"] =
            false.into();
        assert!(!chosen_type_generic_one_reduction(
            &serde_json::from_value(spill).unwrap()
        ));
    }

    #[test]
    fn full_s240_umori_compiles_and_renders_companion_choice_and_discount() {
        use crate::{ReminderPolicy, RulesTextRenderer};

        let source = include_str!("testdata/umori-s240.jsonl");
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("complete Umori");
        assert_eq!(compiled.abilities.len(), 3);
        let modifier = compiled
            .abilities
            .iter()
            .flat_map(|ability| {
                std::iter::once(&ability.program).chain(ability.continuous_programs.iter())
            })
            .find_map(|program| crate::decode_static_cost_modifier(program).ok())
            .expect("chosen-card-type spell discount");
        assert_eq!(
            modifier,
            crate::StaticCostModifier::SpellChosenCardTypeReduction { generic: 1 }
        );

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(source, &evidence).expect("Umori artifact");
        let loaded = crate::load_cardpack(&artifact).expect("validated cardpack");
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let rendered = rendered.plain_text(&loaded.catalog).expect("plain text");
        assert_eq!(
            rendered,
            "Companion — Each nonland card in your starting deck shares a card type.\nAs this creature enters, choose a card type.\nSpells you cast of the chosen type cost {1} less to cast."
        );
    }
}
