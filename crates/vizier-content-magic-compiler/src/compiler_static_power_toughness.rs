use crate::{
    AbilityAst, EffectSpec, ManaColor, PermanentType, StaticControllerScope,
    StaticPermanentSelector,
};

#[cfg(test)]
pub(crate) fn compile_static_fixture(text: &str, type_line: &str) -> crate::CompiledAbility {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000a47",
        "name": "Generic Static Fixture",
        "layout": "normal",
        "type_line": type_line,
        "mana_cost": "{2}",
        "oracle_text": text,
    });
    let ruleset = crate::default_ruleset().expect("ruleset");
    let mut card = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
        .unwrap_or_else(|coverage| panic!("compile {text}: {:?}", coverage.diagnostics));
    assert_eq!(card.abilities.len(), 1, "{text}");
    card.abilities.pop().expect("static ability")
}

#[cfg(test)]
#[path = "compiler_static_attached_graveyard_count.rs"]
mod attached_graveyard_count;

#[cfg(test)]
pub(crate) fn assert_attached_graveyard_count_support() {
    attached_graveyard_count::assert_support();
}

pub(crate) fn global_source_counter_pump(
    counter: crate::CounterKind,
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            crate::EffectPrimitive::ScaleCharacteristicsByCounters {
                changes: crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
                counter,
                selector: creature_selector(None),
                count_source: crate::ability_spec::CounterCountSource::Source,
            },
        )),
        "static.modify_power_toughness_by_source_counters",
        "continuous.source_counter_power_toughness",
    )
}

pub(super) fn creature_selector(color: Option<ManaColor>) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Creature],
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Any,
    }
}
