//! Meld has one printed front per source record, not two transformable faces.
use crate::{ComponentKind, source::NormalizedCard};
use std::collections::BTreeSet;

pub(crate) fn validate_layout(card: &NormalizedCard) -> Result<(), &'static str> {
    if card.faces.len() != 1 {
        return Err("a meld record needs one printed face, two meld parts and one meld result");
    }
    let mut parts = 0;
    let mut results = 0;
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for component in &card.components {
        if !names.insert(&component.name) || !ids.insert(&component.external_id) {
            return Err("meld component identities must be distinct");
        }
        match component.kind {
            ComponentKind::MeldPart => parts += 1,
            ComponentKind::MeldResult => results += 1,
            ComponentKind::ComboPiece | ComponentKind::Token => {
                // Related checklist and token metadata does not belong to the pair.
            }
        }
    }
    if parts != 2 || results != 1 || !names.contains(&card.name) {
        return Err("a meld record must belong to its two-part, one-result relationship");
    }
    Ok(())
}

pub(crate) fn validate_abilities(card: &crate::CompiledCard) -> Result<(), crate::CatalogError> {
    for ability in &card.abilities {
        for effect in &ability.spec.effects {
            if let crate::EffectSpec::Meld(meld) = effect
                && (card.card.layout != crate::Layout::Meld
                    || !card.card.components.iter().any(|part| {
                        part.kind == ComponentKind::MeldPart
                            && part.name == meld.partner
                            && part.name != card.card.name
                    })
                    || !card.card.components.iter().any(|part| {
                        part.kind == ComponentKind::MeldResult && part.name == meld.result
                    }))
            {
                return Err(crate::CatalogError::InvalidReference);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        Layout, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
        default_ruleset, ruleset_for_cards,
    };
    use serde_json::{Value, json};

    fn sources() -> [Value; 3] {
        let members = [
            "Generic Meld Left",
            "Generic Meld Right",
            "Generic Meld Result",
        ];
        let parts: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(i, name)| {
                json!({
                    "id": format!("00000000-0000-4000-8000-{i:012}"),
                    "name": name,
                    "component": if i == 2 { "meld_result" } else { "meld_part" },
                    "type_line": "Creature"
                })
            })
            .collect();
        std::array::from_fn(|i| {
            json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", i + 10),
                "name": members[i], "layout": "meld", "type_line": "Creature",
                "oracle_text": if i == 2 { "Flying" } else { "" },
                "keywords": if i == 2 { vec!["Meld", "Flying"] } else { vec!["Meld"] },
                "power": "2", "toughness": "2", "all_parts": parts
            })
        })
    }

    pub(crate) fn printed_fronts_link_without_creating_a_meld_creature_keyword() {
        printed_meld_abilities_use_typed_actions();
        entry_pump_set_uses_existing_typed_effect();
        entry_bounded_return_is_typed();
        angel_pair_clauses_are_typed();
        hanweir_pair_clauses_are_typed();
        graveyard_discard_draw_is_typed();
        entry_attack_mode_instructions_are_typed();
        let rules = default_ruleset().unwrap();
        let compiled: Vec<_> = sources()
            .iter()
            .map(|source| {
                compile_json_line(&source.to_string(), &rules)
                    .unwrap_or_else(|coverage| panic!("{:?}", coverage.diagnostics))
            })
            .collect();
        let catalog = build_catalog(
            compiled.clone(),
            &ruleset_for_cards(&rules, &compiled).unwrap(),
        )
        .unwrap();
        for card in &catalog.cards {
            assert_eq!(card.layout, Layout::Meld);
            assert_eq!(card.faces.len(), 1);
            let pair = catalog
                .meld_pair(card.id)
                .expect("complete typed relationship");
            assert_eq!(
                pair.result,
                catalog.id_for_name("Generic Meld Result").unwrap()
            );
            for keywords in [
                &card.keywords,
                &catalog.face(card.default_face).unwrap().keywords,
            ] {
                assert!(keywords.iter().all(|keyword| {
                    catalog
                        .registries
                        .keywords
                        .get(*keyword)
                        .unwrap()
                        .external_id
                        != "Meld"
                }));
            }
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_face(card.id, card.default_face);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).unwrap(),
                if card.id == pair.result { "Flying" } else { "" }
            );
        }
    }

    fn printed_meld_abilities_use_typed_actions() {
        let rules = default_ruleset().unwrap();
        for text in [
            "Whenever you attack, each opponent loses X life and you gain X life, where X is the number of attacking creatures. If Generic Meld Left and a creature named Generic Meld Right are attacking, and you both own and control them, exile them, then meld them into Generic Meld Result. It enters tapped and attacking.",
            "{0}: If you both own and control Generic Meld Left and a creature named Generic Meld Right, exile them, then meld them into Generic Meld Result.",
            "At the beginning of combat on your turn, if you both own and control Generic Meld Left and a creature named Generic Meld Right, exile them, then meld them into Generic Meld Result.",
            "At the beginning of your end step, if you both own and control Generic Meld Left and a creature named Generic Meld Right, exile them, then meld them into Generic Meld Result.",
        ] {
            let mut records = sources();
            records[0]["oracle_text"] = json!(text);
            let compiled = records
                .iter()
                .map(|source| {
                    compile_json_line(&source.to_string(), &rules)
                        .unwrap_or_else(|error| panic!("{text}: {:?}", error.diagnostics))
                })
                .collect::<Vec<_>>();
            assert!(
                compiled[0].abilities[0]
                    .program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::CoreAction(
                        vizier_rules::ActionKind::MeldObjects
                    ))
            );
            let linked = ruleset_for_cards(&rules, &compiled).unwrap();
            let catalog = build_catalog(compiled, &linked).unwrap();
            let card = catalog
                .card(catalog.id_for_name("Generic Meld Left").unwrap())
                .unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_face(card.id, card.default_face);
            assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
            assert!(
                catalog
                    .meld_pair(catalog.id_for_name("Generic Meld Left").unwrap())
                    .is_some()
            );
        }
    }

    pub(crate) fn malformed_layout_and_marker_on_an_ordinary_card_are_refused() {
        let rules = default_ruleset().unwrap();
        for mutant in 0..5 {
            let mut source = sources()[0].clone();
            match mutant {
                0 => source["all_parts"] = json!([]),
                1 => source["all_parts"][0]["component"] = json!("combo_piece"),
                2 => source["all_parts"][1]["name"] = source["all_parts"][0]["name"].clone(),
                3 => source["name"] = json!("Generic Impostor"),
                4 => source["layout"] = json!("normal"),
                _ => unreachable!(),
            }
            assert!(
                compile_json_line(&source.to_string(), &rules).is_err(),
                "mutant {mutant}"
            );
        }
    }

    pub(crate) fn catalog_round_trip_rebuilds_the_same_typed_pair() {
        let sources = sources();
        let source = sources
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let rules = default_ruleset().unwrap();
        let compiled: Vec<_> = sources
            .iter()
            .map(|value| compile_json_line(&value.to_string(), &rules).unwrap())
            .collect();
        let evidence = crate::draft_evidence(&compiled).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let left = loaded.catalog.id_for_name("Generic Meld Left").unwrap();
        let pair = loaded.catalog.meld_pair(left).unwrap();
        assert_eq!(
            pair.partner(left),
            loaded.catalog.id_for_name("Generic Meld Right")
        );
        assert_eq!(
            pair.result,
            loaded.catalog.id_for_name("Generic Meld Result").unwrap()
        );
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }

    fn entry_pump_set_uses_existing_typed_effect() {
        let rules = default_ruleset().unwrap();
        for (power, toughness, keyword) in [(1, 0, "menace"), (2, 1, "flying")] {
            let mut source = sources()[2].clone();
            source["keywords"] = json!(["Meld"]);
            source["oracle_text"] = json!(format!(
                "When this creature enters, other creatures you control get +{power}/+{toughness} and gain {keyword} until end of turn."
            ));
            let compiled = crate::compile_json_line(&source.to_string(), &rules)
                .unwrap_or_else(|e| panic!("{:?}", e.diagnostics));
            assert_eq!(
                compiled.abilities[0].program.kind,
                vizier_rules::ProgramKind::TriggerResolution
            );
            let catalog = crate::compile_catalog(
                &rules,
                vec![compiled],
                None,
                crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
            )
            .unwrap()
            .catalog;
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).unwrap(),
                source["oracle_text"].as_str().unwrap()
            );
        }
    }

    fn entry_bounded_return_is_typed() {
        let rules = default_ruleset().unwrap();
        for (kind, bound) in [("creature", 3), ("artifact", 0), ("creature", 7)] {
            let mut source = sources()[1].clone();
            source["oracle_text"] = json!(format!(
                "When this creature enters, you may return target {kind} card with mana value {bound} or less from your graveyard to your hand."
            ));
            let compiled = crate::compile_json_line(&source.to_string(), &rules)
                .unwrap_or_else(|e| panic!("{:?}", e.diagnostics));
            let catalog = crate::compile_catalog(
                &rules,
                vec![compiled],
                None,
                crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
            )
            .unwrap()
            .catalog;
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).unwrap(),
                source["oracle_text"].as_str().unwrap()
            );
            let compiled = crate::compile_json_line(&source.to_string(), &rules).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(
                loaded.catalog.abilities[0].targets,
                catalog.abilities[0].targets
            );
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        }
    }

    fn angel_pair_clauses_are_typed() {
        let rules = default_ruleset().unwrap();
        let sources = include_str!("../../../fixtures/cards/foundation-meld-exemplars.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|source| {
                matches!(
                    source["name"].as_str(),
                    Some(
                        "Gisela, the Broken Blade"
                            | "Bruna, the Fading Light"
                            | "Brisela, Voice of Nightmares"
                    )
                )
            })
            .collect::<Vec<_>>();
        let compiled = sources
            .iter()
            .map(|source| {
                compile_json_line(&source.to_string(), &rules)
                    .unwrap_or_else(|error| panic!("{}: {:?}", source["name"], error.diagnostics))
            })
            .collect::<Vec<_>>();
        let linked = ruleset_for_cards(&rules, &compiled).unwrap();
        let catalog = build_catalog(compiled, &linked).unwrap();
        for source in &sources {
            let card = catalog
                .card(
                    catalog
                        .id_for_name(source["name"].as_str().unwrap())
                        .unwrap(),
                )
                .unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_face(card.id, card.default_face);
            assert!(
                rendered.is_complete(),
                "{}: {:?}",
                source["name"],
                rendered.errors
            );
            let expected = source["oracle_text"]
                .as_str()
                .unwrap()
                .split("\n(Melds with")
                .next()
                .unwrap();
            assert_eq!(
                rendered.plain_text(&catalog).unwrap().to_lowercase(),
                expected.to_lowercase()
            );
        }
        let records = sources
            .iter()
            .map(serde_json::Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let compiled = sources
            .iter()
            .map(|source| compile_json_line(&source.to_string(), &rules).unwrap())
            .collect::<Vec<_>>();
        let evidence = crate::draft_evidence(&compiled).unwrap();
        let bytes = crate::compile_cardpack_artifact(&records, &evidence).unwrap();
        let restored = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(restored.catalog.canonical_hash(), catalog.canonical_hash());
        assert_eq!(crate::encode_cardpack(&restored).unwrap(), bytes);
    }

    fn hanweir_pair_clauses_are_typed() {
        let rules = default_ruleset().unwrap();
        let sources = include_str!("../../../fixtures/cards/foundation-meld-exemplars.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|source| {
                matches!(
                    source["name"].as_str(),
                    Some(
                        "Hanweir Battlements"
                            | "Hanweir Garrison"
                            | "Hanweir, the Writhing Township"
                    )
                )
            })
            .collect::<Vec<_>>();
        let compiled = sources
            .iter()
            .map(|source| {
                compile_json_line(&source.to_string(), &rules)
                    .unwrap_or_else(|error| panic!("{}: {:?}", source["name"], error.diagnostics))
            })
            .collect::<Vec<_>>();
        let linked = ruleset_for_cards(&rules, &compiled).unwrap();
        let catalog = build_catalog(compiled, &linked).unwrap();
        for source in &sources {
            let card = catalog
                .card(
                    catalog
                        .id_for_name(source["name"].as_str().unwrap())
                        .unwrap(),
                )
                .unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_face(card.id, card.default_face);
            assert!(
                rendered.is_complete(),
                "{}: {:?}",
                source["name"],
                rendered.errors
            );
            let expected = source["oracle_text"]
                .as_str()
                .unwrap()
                .split("\n(Melds with")
                .next()
                .unwrap();
            assert_eq!(
                rendered.plain_text(&catalog).unwrap().to_lowercase(),
                expected.to_lowercase()
            );
        }
        let records = sources
            .iter()
            .map(serde_json::Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let compiled = sources
            .iter()
            .map(|source| compile_json_line(&source.to_string(), &rules).unwrap())
            .collect::<Vec<_>>();
        let evidence = crate::draft_evidence(&compiled).unwrap();
        let bytes = crate::compile_cardpack_artifact(&records, &evidence).unwrap();
        let restored = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(restored.catalog.canonical_hash(), catalog.canonical_hash());
        assert_eq!(crate::encode_cardpack(&restored).unwrap(), bytes);
    }

    fn entry_attack_mode_instructions_are_typed() {
        let source: Value = include_str!("../../../fixtures/cards/foundation-meld-exemplars.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .find(|source| source["name"] == "Mishra, Lost to Phyrexia")
            .unwrap();
        let rules = default_ruleset().unwrap();
        let standard = json!({"oracle_id":"00000000-0000-4000-8000-000000000453", "name":"Generic Untapped Powerstone Creator", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{1}", "oracle_text":"Create two Powerstone tokens."});
        let mixed = [source.clone(), standard]
            .iter()
            .map(|card| crate::compile_json_line(&card.to_string(), &rules).unwrap())
            .collect::<Vec<_>>();
        let mixed_rules = ruleset_for_cards(&rules, &mixed).unwrap();
        let mixed_catalog = build_catalog(mixed, &mixed_rules).unwrap();
        assert_eq!(
            mixed_catalog.tokens.len(),
            1,
            "entry instructions share the intrinsic definition"
        );
        let compiled = crate::compile_json_line(&source.to_string(), &rules)
            .expect("complete entry/attack three-mode Oracle");
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let scoped = catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.mode_choice.as_ref())
            .flat_map(|choice| &choice.modes)
            .flat_map(|mode| &mode.continuous_programs)
            .copied()
            .collect::<Vec<_>>();
        assert!(
            !scoped.is_empty(),
            "modifiers retain mode-owned contributions"
        );
        for id in scoped {
            let mut changed = catalog.clone();
            changed.programs[usize::try_from(id.index()).unwrap()].kind =
                vizier_rules::ProgramKind::Resolution;
            assert!(
                vizier_content_magic::validate_catalog_with_policy(
                    &changed,
                    &linked,
                    vizier_content_magic::CatalogRulesTextPolicy::AllowSyntheticOverlay
                )
                .is_err()
            );
        }
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&text, &[]).unwrap(),
            crate::normalize_oracle_for_comparison(source["oracle_text"].as_str().unwrap(), &[])
                .unwrap(),
            "{text}"
        );
    }

    fn graveyard_discard_draw_is_typed() {
        for (name, count) in [
            ("Generic Graveyard Entry Alpha", "three"),
            ("Generic Graveyard Entry Beta", "two"),
            ("Generic Graveyard Entry Gamma", "a"),
        ] {
            let draw = if count == "a" {
                "a card".into()
            } else {
                format!("{count} cards")
            };
            let text = format!(
                "When this creature enters from your graveyard, you may discard your hand. If you do, draw {draw}."
            );
            let source = json!({"oracle_id":"00000000-0000-4000-8000-000000000452", "name":name, "layout":"normal", "type_line":"Creature", "mana_cost":"{3}", "power":"2", "toughness":"2", "oracle_text":text, "keywords":[]}).to_string();
            let rules = default_ruleset().unwrap();
            let card = compile_json_line(&source, &rules).expect("generic grave-entry hand reset");
            let program = &card.abilities[0].program;
            assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
            assert!(
                program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::CoreAction(
                        vizier_rules::ActionKind::DiscardHand
                    ))
            );
            let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = build_catalog(vec![card], &linked).unwrap();
            let printed = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(printed.is_complete(), "{:?}", printed.errors);
            assert_eq!(printed.plain_text(&catalog).unwrap(), text);
        }
    }
}

pub(crate) mod abilities {
    //! Meld choice and ownership conditions shared by the spell and trigger lowerers.
    use crate::{
        AbilityAst, EffectSpec, PermanentType, ResolutionObjectChoiceSpec, SourceTapCondition,
        TargetSpecPredicate, TriggerConditionSpec, TriggerPlayer,
    };

    pub(crate) fn choice() -> ResolutionObjectChoiceSpec {
        ResolutionObjectChoiceSpec {
            predicate: TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                PermanentType::Creature,
            ]),
            source_player: TriggerPlayer::AbilityController,
            chooser: TriggerPlayer::AbilityController,
            minimum: 1,
            maximum: 1,
            reveal: false,
        }
    }

    pub(crate) fn step_trigger(
        step: crate::TriggerStep,
        controller_scope: crate::TriggerControllerScope,
        effect: EffectSpec,
    ) -> (AbilityAst, &'static str, &'static str) {
        let mut trigger =
            crate::ability_spec::step_trigger_spec(step, controller_scope, SourceTapCondition::Any);
        trigger.intervening_condition = Some(TriggerConditionSpec::MeldPartners);
        (
            crate::ability_spec::trigger_ast(trigger, vec![effect]),
            "trigger.meld",
            "layout.meld",
        )
    }

    pub(crate) fn activated(
        mut activation: crate::ActivationSpec,
        additional: Vec<crate::AdditionalCostSpec>,
        effect: EffectSpec,
    ) -> (AbilityAst, &'static str, &'static str) {
        activation.resolution_object_choice = Some(Box::new(choice()));
        let mut ast =
            crate::ability_spec::activated_effects(activation, Vec::new(), vec![effect], None);
        if let AbilityAst::ActivatedEffects {
            additional_costs, ..
        } = &mut ast
        {
            *additional_costs = additional;
        }
        (ast, "activated.meld", "layout.meld")
    }
}

pub(crate) mod attack {
    //! A declared-attack life change followed by the conditional attacking meld.
    use crate::{AbilityAst, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};
    use vizier_rules::{Capability, Program, ProgramKind};

    pub(crate) fn ability(meld: crate::MeldSpec) -> (AbilityAst, &'static str, &'static str) {
        let amount = NumberExpr::Extension(NumberQuery::ControllerAttackingCreatureCount);
        let trigger = crate::TriggerSpec {
            event: crate::TriggerEventKind::AttackersDeclared,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: crate::SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: crate::TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: crate::TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        };
        (
            crate::ability_spec::trigger_ast(
                trigger,
                vec![
                    EffectSpec::LoseLife {
                        amount: amount.clone(),
                        recipient: EffectRecipient::OpponentsOfAbilityController,
                    },
                    EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                        amount,
                        recipient: EffectRecipient::AbilityController,
                    }),
                    EffectSpec::Meld(meld),
                ],
            ),
            "trigger.attacking_meld",
            "layout.meld",
        )
    }

    pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
        let [
            EffectSpec::LoseLife {
                amount: NumberExpr::Extension(NumberQuery::ControllerAttackingCreatureCount),
                recipient: EffectRecipient::OpponentsOfAbilityController,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Extension(NumberQuery::ControllerAttackingCreatureCount),
                recipient: EffectRecipient::AbilityController,
            }),
            EffectSpec::Meld(meld),
        ] = spec.effects.as_slice()
        else {
            return None;
        };
        if !meld.attacking || spec.kind != crate::AbilityKind::Triggered {
            return None;
        }
        let mut program =
            crate::compiler_meld_program::resolution(true, ProgramKind::TriggerResolution);
        program.operations.splice(
            0..0,
            vizier_content_magic::meld_attack_life_prefix(program.parameters[1]),
        );
        program.required_capabilities.extend([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]);
        Some(program)
    }
}

pub(crate) mod program {
    //! Typed source and selected-part operands, with no runtime text lookup.
    use std::collections::BTreeSet;
    use vizier_rules::{
        ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
        QueryKind, Register, ValueType,
    };

    pub(crate) fn resolution(attacking: bool, kind: ProgramKind) -> Program {
        let source = Register::new(0, ValueType::Object);
        let player = Register::new(1, ValueType::Player);
        let ability = Register::new(2, ValueType::Ability);
        let chosen = Register::new(3, ValueType::ObjectSet);
        let source_target = Register::new(4, ValueType::Target);
        let attacks = Register::new(5, ValueType::Bool);
        let partner = Register::new(6, ValueType::Object);
        let partner_target = Register::new(7, ValueType::Target);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind,
            parameters: vec![source, player, ability, chosen],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CoreAction(ActionKind::MeldObjects),
                Capability::ZoneMoveProposal,
            ]),
            operations: vec![
                Operation::AsTarget {
                    out: source_target,
                    input: source,
                },
                Operation::ConstBool {
                    out: attacks,
                    value: attacking,
                },
                Operation::ForEach {
                    collection: chosen,
                    item: partner,
                    maximum: 1,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: partner_target,
                            input: partner,
                        },
                        Operation::ApplyAction {
                            kind: ActionKind::MeldObjects,
                            inputs: vec![source_target, partner_target, ability, player, attacks],
                            continuation_slot: None,
                            item_bound: 1,
                        },
                    ],
                },
                Operation::Return,
            ],
        }
    }

    pub(crate) fn condition() -> Program {
        let source = Register::new(0, ValueType::Object);
        let player = Register::new(1, ValueType::Player);
        let ability = Register::new(2, ValueType::Ability);
        let attacking = Register::new(3, ValueType::Bool);
        let partners = Register::new(4, ValueType::ObjectSet);
        let count = Register::new(5, ValueType::Int);
        let zero = Register::new(6, ValueType::Int);
        let exists = Register::new(7, ValueType::Bool);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerCondition,
            parameters: vec![source, player, ability],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::StateQuery]),
            operations: vec![
                Operation::ConstBool {
                    out: attacking,
                    value: false,
                },
                Operation::Query {
                    out: partners,
                    kind: QueryKind::MeldCandidates,
                    inputs: vec![source, player, ability, attacking],
                },
                Operation::Query {
                    out: count,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![partners],
                },
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CompareInt {
                    out: exists,
                    left: count,
                    right: zero,
                    comparison: vizier_rules::IntegerComparison::GreaterThan,
                },
                Operation::If {
                    condition: exists,
                    then_operations: Vec::new(),
                    else_operations: vec![Operation::Fail { code: 1 }],
                },
                Operation::Return,
            ],
        }
    }
}

pub(crate) mod sources {
    //! Cold catalog selection must retain all three records of a printed meld pair.
    use crate::CardSource;
    use std::collections::BTreeSet;

    pub(crate) fn evidence_graph(
        card: &crate::CompiledCard,
        cards: &[crate::CompiledCard],
    ) -> Vec<crate::CompiledCard> {
        if card.card.layout != crate::Layout::Meld {
            return vec![card.clone()];
        }
        let mut names = BTreeSet::from([card.card.name.clone()]);
        loop {
            let before = names.len();
            for member in cards
                .iter()
                .filter(|member| names.contains(&member.card.name))
                .collect::<Vec<_>>()
            {
                if member.card.layout == crate::Layout::Meld {
                    names.extend(
                        member
                            .card
                            .components
                            .iter()
                            .map(|component| component.name.clone()),
                    );
                }
            }
            if names.len() == before {
                break;
            }
        }
        let mut graph = cards
            .iter()
            .filter(|member| names.contains(&member.card.name))
            .cloned()
            .collect::<Vec<_>>();
        graph.sort_by(|a, b| a.card.name.cmp(&b.card.name));
        graph
    }

    /// Include the source records referenced by meld metadata, even when only the
    /// two physical fronts are named by a deck or a compliance fixture. This is a
    /// source dependency closure; executable relationships use `MeldPair` IDs.
    #[must_use]
    pub fn meld_source_names(sources: &[CardSource], names: &BTreeSet<String>) -> BTreeSet<String> {
        let mut selected = names.clone();
        loop {
            let before = selected.len();
            for source in sources {
                if source.layout == "meld" && selected.contains(&source.name) {
                    selected.extend(
                        source
                            .all_parts
                            .iter()
                            .filter(|part| {
                                matches!(part.component.as_str(), "meld_part" | "meld_result")
                            })
                            .map(|part| part.name.clone()),
                    );
                }
            }
            if selected.len() == before {
                return selected;
            }
        }
    }
}
