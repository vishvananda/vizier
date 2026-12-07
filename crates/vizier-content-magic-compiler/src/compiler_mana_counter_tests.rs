use vizier_rules::{
    ActionKind, Operation, ProposalKind, QueryKind, RestrictionKind, Ruleset, ValueType,
};

use crate::{
    AbilityAst, CompiledCard, CounterKind, EffectSpec, ManaColor, ReminderPolicy,
    ResolutionNumberExpression, RulesTextRenderer, StaticRestriction, UntapRestrictionSubject,
    build_catalog, decode_static_restriction, default_ruleset, ruleset_for_cards,
};

/// The four Ice Age depletion lands differ only in the two colors their mana
/// ability offers; `Veldt` also prints its colors outside canonical order.
const DEPLETION_LANDS: [(&str, &str, [ManaColor; 2]); 4] = [
    (
        "2ffb2647-60bb-4916-b919-cbcf18e5e424",
        "Lava Tubes",
        [ManaColor::Black, ManaColor::Red],
    ),
    (
        "4c6c064c-da61-4c7a-9607-8fb4490ff9a6",
        "River Delta",
        [ManaColor::Blue, ManaColor::Black],
    ),
    (
        "a597d2b7-484b-4cfd-89a6-d166cb1a3420",
        "Timberline Ridge",
        [ManaColor::Red, ManaColor::Green],
    ),
    (
        "10b9bfb3-c478-45c6-b227-9c66b63bc79b",
        "Veldt",
        [ManaColor::Green, ManaColor::White],
    ),
];

fn oracle_text(colors: [ManaColor; 2]) -> String {
    format!(
        "This land doesn't untap during your untap step if it has a depletion counter on it.\nAt the beginning of your upkeep, remove a depletion counter from this land.\n{{T}}: Add {} or {}. Put a depletion counter on this land.",
        symbol(colors[0]),
        symbol(colors[1])
    )
}

fn symbol(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "{W}",
        ManaColor::Blue => "{U}",
        ManaColor::Black => "{B}",
        ManaColor::Red => "{R}",
        ManaColor::Green => "{G}",
        ManaColor::Colorless => "{C}",
    }
}

fn source_line(oracle_id: &str, name: &str, colors: [ManaColor; 2]) -> String {
    format!(
        "{{\"oracle_id\":\"{oracle_id}\",\"name\":\"{name}\",\"layout\":\"normal\",\"mana_cost\":\"\",\"type_line\":\"Land\",\"oracle_text\":\"{}\"}}",
        oracle_text(colors).replace('\n', "\\n")
    )
}

fn rendered_text(compiled: CompiledCard, ruleset: &Ruleset) -> String {
    let linked = ruleset_for_cards(ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rules text")
}

#[test]
fn depletion_land_clauses_lower_to_typed_counter_and_mana_programs() {
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_id, name, colors) in DEPLETION_LANDS {
        let source = source_line(oracle_id, name, colors);
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("depletion land");

        let restriction = compiled
            .abilities
            .iter()
            .find(|ability| {
                matches!(
                    &ability.ast,
                    AbilityAst::StaticEffects { effects, .. }
                        if matches!(
                            effects.as_slice(),
                            [EffectSpec::StaticUntapRestriction(
                                UntapRestrictionSubject::SourceIfCounter { counter }
                            )] if *counter == CounterKind::Depletion
                        )
                )
            })
            .expect("conditional untap restriction");
        assert_eq!(
            decode_static_restriction(&restriction.program),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::SourceIfCounter {
                    counter: CounterKind::Depletion,
                },
            }),
            "{name} decodes one conditional untap prohibition"
        );
        // The counter condition is dataflow over the source, so the prohibition
        // reuses the shared untap restriction instead of a kind of its own.
        let [
            ..,
            Operation::If {
                then_operations,
                else_operations,
                ..
            },
            Operation::Return,
        ] = restriction.program.operations.as_slice()
        else {
            panic!("{name} emits its untap prohibition under a condition")
        };
        assert!(else_operations.is_empty());
        assert!(
            matches!(
                then_operations.as_slice(),
                [Operation::EmitRestriction {
                    kind: RestrictionKind::DoesNotUntapSource,
                    inputs,
                }] if inputs.is_empty()
            ),
            "{name} shares the source untap restriction kind"
        );
        assert!(restriction.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectCounterCount,
                    ..
                }
            )
        }));

        assert!(
            compiled.abilities.iter().any(|ability| {
                matches!(
                    &ability.ast,
                    AbilityAst::TriggeredEffects { effects, .. }
                        if matches!(
                            effects.as_slice(),
                            [EffectSpec::ChangeSourceCounters {
                                counter,
                                amount: ResolutionNumberExpression::Constant(-1),
                                ..
                            }] if *counter == CounterKind::Depletion
                        )
                )
            }),
            "{name} removes one depletion counter at upkeep"
        );

        let mana = compiled
            .abilities
            .iter()
            .find(|ability| {
                ability
                    .spec
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.mana_ability)
            })
            .expect("mana ability");
        assert_eq!(
            mana.spec
                .activation
                .as_ref()
                .expect("activation")
                .mana_kind_choices,
            colors.to_vec(),
            "{name} keeps its printed color order"
        );
        assert_eq!(
            mana.program
                .parameters
                .iter()
                .map(|value| value.value_type)
                .collect::<Vec<_>>(),
            vec![ValueType::Player, ValueType::Int, ValueType::Target],
            "{name} takes the chosen color and its own source"
        );
        assert!(mana.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::AddValidatedResource,
                    ..
                }
            )
        }));
        assert!(mana.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            )
        }));

        assert_eq!(rendered_text(compiled, &ruleset), oracle_text(colors));
    }

    let high_tide = crate::compile_oracle_fixture(
        r#"{"oracle_id":"dc671205-f2fa-454f-9957-921a6069ad53","name":"High Tide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Until end of turn, whenever a player taps an Island for mana, that player adds an additional {U}."}"#,
        &ruleset,
    )
    .expect("High Tide");
    let ability = high_tide.abilities.first().expect("High Tide ability");
    assert_eq!(
        ability.syntax_form,
        "spell.temporary_basic_land_mana_addition"
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert_eq!(ability.continuous_programs.len(), 1);

    let generic = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-0000000002a1","name":"Generic Temporary Forest Mana","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Until end of turn, whenever a player taps a Forest for mana, that player adds an additional {R}."}"#,
        &ruleset,
    )
    .expect("generic temporary basic-land mana addition");
    assert_eq!(
        generic
            .abilities
            .first()
            .expect("generic mana ability")
            .syntax_form,
        "spell.temporary_basic_land_mana_addition"
    );
    assert_eq!(
        rendered_text(generic, &ruleset),
        "Until end of turn, whenever a player taps a Forest for mana, that player adds an additional {R}."
    );
}
