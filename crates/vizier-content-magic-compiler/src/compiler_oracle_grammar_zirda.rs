//! Pinned controller activation-cost shape for the complete Zirda lowering.
//!
//! The payment owner checks the activating player and excludes mana abilities
//! independently of the source object’s zone.
use oracle_ir_grammar::model::ir;

pub(super) fn controlled_nonmana_reduction(ability: &ir::Ability) -> Option<(u32, u32)> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        changes,
    } = ability
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::ActivationCost {
            abilities: ir::ObjectFilter::Not(filter),
            change: ir::ActivationCostChange::Reduce(value),
            floor: Some(1),
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(
        filter.as_ref(),
        ir::ObjectFilter::OnStack(ir::StackTrait::Mana)
    ) {
        return None;
    }
    let ir::Operand::List(symbols) = value.as_ref() else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = symbols.as_slice()
    else {
        return None;
    };
    (family == "CostReductionSymbol"
        && form == "CostReduceGeneric"
        && matches!(operands.as_slice(), [ir::Operand::Integer(2)]))
    .then_some((2, 1))
}

#[test]
fn pinned_zirda_source_requires_its_controller_nonmana_and_the_one_mana_floor() {
    use serde_json::{Value, from_value, json};
    let pinned: Value = serde_json::from_str(include_str!("testdata/zirda-nonmana-cost-ast.json"))
        .expect("pinned Zirda static ability AST");
    let classify = |value: Value| {
        controlled_nonmana_reduction(&from_value(value).expect("typed Oracle mutation"))
    };
    assert_eq!(classify(pinned.clone()), Some((2, 1)));

    let at = |part: &str| format!("/args/changes/0/args/ActivationCost/{part}");
    let mut mana_only = pinned.clone();
    *mana_only.pointer_mut(&at("abilities")).unwrap() = json!({"kind":"OnStack","args":"Mana"});
    assert_eq!(classify(mana_only), None);
    let mut no_floor = pinned.clone();
    *no_floor.pointer_mut(&at("floor")).unwrap() = Value::Null;
    assert_eq!(classify(no_floor), None);
    let mut wrong_amount = pinned.clone();
    *wrong_amount
        .pointer_mut(&at("change/Reduce/args/0/args/operands/0/args"))
        .unwrap() = json!(1);
    assert_eq!(classify(wrong_amount), None);
    let mut all_players = pinned.clone();
    *all_players.pointer_mut("/args/affected/Players").unwrap() = json!({"kind":"All"});
    assert_eq!(classify(all_players), None);
}

#[test]
fn complete_zirda_compiles_with_a_typed_discount_and_renders_without_source_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled =
        crate::compile_oracle_fixture(include_str!("testdata/zirda-exact.jsonl"), &ruleset)
            .expect("complete pinned Zirda");
    let modifiers = compiled
        .abilities
        .iter()
        .filter_map(|ability| crate::decode_static_cost_modifier(&ability.program).ok())
        .collect::<Vec<_>>();
    assert_eq!(
        modifiers,
        [crate::StaticCostModifier::ControllerNonmanaActivationReduction { generic: 2 }]
    );
    // Evidence and artifact construction are part of admission: parsing the
    // printed ability alone does not establish a loadable production card.
    let evidence =
        crate::draft_evidence(std::slice::from_ref(&compiled)).expect("complete evidence");
    let bytes =
        crate::compile_cardpack_artifact(include_str!("testdata/zirda-exact.jsonl"), &evidence)
            .expect("admitted artifact");
    let pack = crate::load_cardpack(&bytes).expect("artifact decodes");
    assert_eq!(
        crate::encode_cardpack(&pack).expect("artifact reencodes"),
        bytes
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("typed card catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).expect("typed text");
    assert_eq!(
        text,
        "Companion — Each permanent card in your starting deck has an activated ability.\nAbilities you activate that aren't mana abilities cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana.\n{1}, {T}: Target creature can't block this turn."
    );
}
