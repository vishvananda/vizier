use crate::{EffectSpec, PermanentType};

#[test]
fn additive_hand_count_reads_cardinality_without_selecting_cards() {
    use crate::ability_spec::{ObjectCount, ObjectCountAmount, ObjectCountConsumer};
    use vizier_rules::{Capability, Operation, ProposalKind, QueryKind};

    let effect = EffectSpec::CountedObjects {
        amount: ObjectCountAmount::Add(
            Box::new(ObjectCountAmount::Count(Box::new(
                ObjectCount::ControllerHandSize,
            ))),
            Box::new(ObjectCountAmount::Constant(1)),
        ),
        consumer: ObjectCountConsumer::Draw,
    };
    let program = super::effect(&effect, crate::AbilityKind::Spell).unwrap();
    assert_eq!(
        program.required_capabilities,
        std::collections::BTreeSet::from([Capability::StateQuery, Capability::DrawProposal])
    );
    let [
        Operation::Query {
            out: hand,
            kind: QueryKind::PlayerHandSize,
            inputs: controller,
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::CheckedAdd {
            out: total,
            left,
            right,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("draw amount must use the public hand-size query");
    };
    assert_eq!(controller, &program.parameters);
    assert_eq!((*left, *right), (*hand, *one));
    assert_eq!(inputs, &[controller[0], *total]);
}

#[test]
fn equal_stat_amounts_share_one_count_and_capture_its_value() {
    use crate::ability_spec::{ObjectCount, ObjectCountAmount, ObjectCountConsumer};
    use vizier_rules::{Operation, QueryKind};

    let amount = ObjectCountAmount::Count(Box::new(ObjectCount::ControllerHandSize));
    let effect = EffectSpec::CountedObjects {
        amount: amount.clone(),
        consumer: ObjectCountConsumer::ModifyPowerToughness {
            toughness: amount,
            recipient: crate::EffectRecipient::Target,
        },
    };
    let program = crate::compiler_continuous_effect::counted_pump_resolution(
        &effect,
        crate::AbilityKind::Spell,
        crate::EffectDuration::UntilEndOfTurn,
    )
    .unwrap();
    let producers: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::Query {
                out,
                kind: QueryKind::PlayerHandSize,
                ..
            } => Some(*out),
            _ => None,
        })
        .collect();
    let captured: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::Capture {
                capture_tag: 1 | 2,
                value,
            } => Some(*value),
            _ => None,
        })
        .collect();
    let [count] = producers.as_slice() else {
        panic!("both axes should share a single amount producer");
    };
    assert_eq!(captured, [*count, *count]);
}

#[test]
fn named_count_registers_all_referenced_names() {
    use crate::ability_spec::{ObjectCount, ObjectCountAmount, ObjectCountConsumer, spell_effects};
    use vizier_content_magic::bound_library_search::NameFilter;

    let named_graveyard = |names: &[&str]| {
        ObjectCountAmount::Count(Box::new(ObjectCount::PlayerCards {
            region: vizier_rules::RegionKind::Graveyard,
            owner: crate::EffectPlayer::AbilityController,
            card_types: Vec::new(),
            names: Some(NameFilter {
                exclude: false,
                names: names.iter().map(|name| (*name).to_owned()).collect(),
            }),
        }))
    };
    let ability = spell_effects(
        Vec::new(),
        vec![EffectSpec::CountedObjects {
            amount: ObjectCountAmount::Add(
                Box::new(named_graveyard(&["Lightning Bolt", "Shock"])),
                Box::new(named_graveyard(&["Unsummon"])),
            ),
            consumer: ObjectCountConsumer::Draw,
        }],
        None,
    );
    let spec = crate::AbilitySpec::from_ast(&ability);
    assert_eq!(
        spec.referenced_card_names().collect::<Vec<_>>(),
        ["Lightning Bolt", "Shock", "Unsummon"]
    );
}

pub(crate) fn colored_draws_compile_decode_and_render() {
    let rules = crate::default_ruleset().unwrap();
    for (label, color) in [
        ("white", crate::ManaColor::White),
        ("blue", crate::ManaColor::Blue),
        ("black", crate::ManaColor::Black),
        ("red", crate::ManaColor::Red),
        ("green", crate::ManaColor::Green),
    ] {
        let text = format!("−6: Draw a card for each {label} creature you control.");
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000cc02",
            "name":"Any Colored Sage", "layout":"normal", "type_line":"Planeswalker",
            "loyalty":"6", "oracle_text":text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert_eq!(compiled.abilities.len(), 1);
        assert!(compiled.abilities[0].display.is_some());
        // The grammar can put either the color or the card type first.
        let terms = [
            vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
            vizier_rules::ObjectPredicate::Colors(color.runtime_bit()),
            vizier_rules::ObjectPredicate::ControlledBy(0),
        ];
        assert!(
            compiled.abilities[0].program.operations.iter().any(|op| {
                matches!(op, vizier_rules::Operation::SelectMatching {
                predicate: vizier_rules::ObjectPredicate::All(actual), ..
            } if actual.len() == terms.len() && terms.iter().all(|term| actual.contains(term)))
            }),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        crate::catalog_ability_shapes(&catalog).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
