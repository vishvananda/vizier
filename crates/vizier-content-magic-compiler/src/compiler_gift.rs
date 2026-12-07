//! Oracle recognition for the parameterized gift keyword (CR 702.174).

use vizier_content_magic::GiftKind;

fn registry() -> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::new(vec![SyntaxForm {
            id: "mtg.frame.gift",
            mechanic: "keyword.gift",
            recognizer: (),
            fixtures: &["fixtures/cards/supported-playtest.jsonl"],
        }])
        .expect("gift registration has fixtures")
    })
}
pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}

pub(crate) fn gift_effect(kind: GiftKind) -> crate::EffectSpec {
    let token = match kind {
        GiftKind::Card | GiftKind::ExtraTurn => None,
        GiftKind::Food => Some(crate::compiler_food::token()),
        GiftKind::Treasure => Some(crate::compiler_token::treasure::token()),
        GiftKind::Octopus => Some(crate::compiler_token::creature_token(
            "Octopus Token",
            vec![crate::ManaColor::Blue],
            &["Octopus"],
            8,
            8,
        )),
        GiftKind::TappedFish => Some(crate::compiler_token::creature_token(
            "Fish Token",
            vec![crate::ManaColor::Blue],
            &["Fish"],
            1,
            1,
        )),
    };
    crate::EffectSpec::Gift { kind, token }
}

#[cfg(feature = "oracle-grammar")]
pub(crate) fn frame(
    kind: GiftKind,
    clause: &str,
    position: (usize, usize, usize),
) -> Option<crate::FrameSyntax> {
    let parsed = registry().recognize(|()| (clause == kind.oracle_text()).then_some(()))?;
    Some(crate::compiler::frame_syntax::locate(
        parsed
            .into_registered()
            .map(|()| crate::FrameSyntaxSubject::Gift),
        clause,
        position,
    ))
}

pub(super) fn augment(
    card: &crate::NormalizedCard,
    abilities: &mut [crate::CompiledAbility],
    ruleset: &vizier_rules::Ruleset,
    coverage: &mut crate::CardCoverage,
) {
    for ability in abilities.iter_mut() {
        let Some(kind) = card.faces[ability.face_index as usize].gift else {
            continue;
        };
        let crate::AbilityAst::SpellEffects(spell) = &mut ability.ast else {
            continue;
        };
        let gift = gift_effect(kind);
        if spell.effects.first() != Some(&gift) {
            spell.effects.insert(0, gift);
        }
        ability.spec = crate::AbilitySpec::from_ast(&ability.ast);
        let lowered = crate::compiler::lower_resolution_programs(&ability.spec).and_then(
            |(program, _, continuous)| {
                let verification = ruleset
                    .verify(&program)
                    .map_err(|error| error.to_string())?;
                Ok((program, verification, continuous))
            },
        );
        let (program, verification, continuous) = match lowered {
            Ok(value) => value,
            Err(detail) => {
                coverage.diagnostics.push(crate::Diagnostic {
                    reason: crate::UnsupportedReason::InvalidIr,
                    face: Some(ability.face_index as usize),
                    ability: None,
                    source_start: 0,
                    source_end: 0,
                    detail,
                });
                continue;
            }
        };
        coverage
            .required_capabilities
            .extend(program.required_capabilities.iter().copied());
        ability.program = program;
        ability.verification = verification;
        ability.continuous_programs = continuous;
    }
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
        ValueType,
    };
    let (crate::EffectSpec::Gift { kind, token }, rest) = spec.effects.split_first()? else {
        return None;
    };
    if spec.kind == crate::AbilityKind::Spell
        && *kind == GiftKind::ExtraTurn
        && token.is_none()
        && spec.targets.is_empty()
        && spec.mode_choice.is_none()
        && spec.activation.is_none()
        && spec.trigger.is_none()
        && spec.additional_costs.is_empty()
        && spec.target_count_cost_increase.is_none()
        && spec.variable_mana_requirement.is_none()
        && spec.variable_maximum.is_none()
        && spec.variable_definition.is_none()
        && spec.resolution_payment.is_none()
        && spec.resolution_sacrifice.is_none()
        && spec.resolution_object_choice.is_none()
        && spec.resolution_objects.is_empty()
        && spec.resolution_mana_spend_restrictions.is_empty()
        && spec.duration.is_none()
        && let Some(program) = ordered_phase_program(rest)
    {
        return Some(program);
    }
    let mut ordinary = spec.clone();
    ordinary.effects = rest.to_vec();
    let mut program = if rest.is_empty() || spec.mode_choice.is_some() {
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: if spec.kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::default(),
            operations: vec![Operation::Return],
        }
    } else {
        crate::compiler::lower_spec(&ordinary)
    };
    let next = crate::compiler_schedule::plan::maximum_register_index(&program) + 1;
    let promised = Register::new(next, ValueType::Bool);
    let opponent = Register::new(next + 1, ValueType::Player);
    let count = Register::new(next + 2, ValueType::Int);
    let mut delivery = vec![
        Operation::Query {
            out: opponent,
            kind: QueryKind::GiftRecipient,
            inputs: Vec::new(),
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
    ];
    if spec.kind != crate::AbilityKind::Triggered {
        program.required_capabilities.insert(Capability::StateQuery);
    }
    match kind {
        GiftKind::Card => {
            program
                .required_capabilities
                .insert(Capability::DrawProposal);
            delivery.push(Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![opponent, count],
            });
        }
        GiftKind::ExtraTurn => {
            program
                .required_capabilities
                .insert(Capability::CoreAction(ActionKind::GrantExtraTurn));
            delivery.push(Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs: vec![opponent],
                continuation_slot: None,
                item_bound: 1,
            });
        }
        GiftKind::Food | GiftKind::Treasure | GiftKind::Octopus | GiftKind::TappedFish => {
            token.as_ref()?;
            let definition = Register::new(next + 3, ValueType::Definition);
            program.parameters.insert(0, definition);
            program
                .required_capabilities
                .insert(Capability::CreateTokenProposal);
            let inputs = if *kind == GiftKind::TappedFish {
                let tapped = Register::new(next + 4, ValueType::Bool);
                delivery.push(Operation::ConstBool {
                    out: tapped,
                    value: true,
                });
                vec![definition, opponent, count, tapped]
            } else {
                vec![definition, opponent, count]
            };
            delivery.push(Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            });
        }
    }
    if spec.kind == crate::AbilityKind::Triggered {
        program.parameters.push(opponent);
        delivery.remove(0);
        program.operations.splice(0..0, delivery);
        return Some(program);
    }
    program.operations.splice(
        0..0,
        [
            Operation::Query {
                out: promised,
                kind: QueryKind::GiftWasPromised,
                inputs: Vec::new(),
            },
            Operation::If {
                condition: promised,
                then_operations: delivery,
                else_operations: Vec::new(),
            },
        ],
    );
    Some(program)
}

/// Decode an ordered controller-token / conditional player-rule sequence.
pub(super) fn ordered_phase_program(
    effects: &[crate::EffectSpec],
) -> Option<vizier_rules::Program> {
    use crate::{
        EffectCondition, EffectDuration, EffectPlayer, EffectPrimitive, EffectRecipient,
        EffectSpec, PhasingReturn, PhasingSubject, SourceMovement, ZoneMoveDestination,
        ZoneMovePlacement,
    };
    use vizier_content_text::effect::SourceMovementObject;
    use vizier_rules::{CapturedRuleKind, DurationPlayer, RegionKind};
    let [
        EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpressionSpec::Constant(count),
            ..
        },
        EffectSpec::Conditional {
            condition: phase_condition,
            effect: phase,
            otherwise: None,
        },
        EffectSpec::Conditional {
            condition: life_condition,
            effect: life,
            otherwise: None,
        },
        EffectSpec::Conditional {
            condition: protection_condition,
            effect: protection,
            otherwise: None,
        },
        EffectSpec::Primitive(EffectPrimitive::MoveSource(SourceMovement {
            object: SourceMovementObject::Source,
            optional: false,
            destination:
                ZoneMoveDestination::SharedRegion {
                    region: RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                },
            followup: None,
        })),
    ] = effects
    else {
        return None;
    };
    if [phase_condition, life_condition, protection_condition]
        .iter()
        .any(|condition| **condition != EffectCondition::GiftWasPromised)
        || **phase
            != (EffectSpec::Phasing {
                recipient: PhasingSubject::ControlledPermanents(EffectPlayer::AbilityController),
                return_condition: PhasingReturn::NextUntap,
            })
    {
        return None;
    }
    let expected = |rule| EffectSpec::CreateRuleEffect {
        rule,
        recipient: EffectRecipient::AbilityController,
        duration: EffectDuration::UntilNextTurn {
            player: DurationPlayer::EffectController,
        },
    };
    if **life != expected(CapturedRuleKind::PlayerLifeTotalLocked)
        || **protection != expected(CapturedRuleKind::PlayerProtectionFromEverything)
    {
        return None;
    }
    vizier_content_magic::ordered_gift_phase_program::program(*count)
}

#[cfg(test)]
pub(crate) mod tests {

    #[test]
    fn printed_starforged_sword_gift_attach_compiles_and_renders() {
        let source = r#"{"id":"c23d8e96-b972-4c6c-b0c4-b6627621f048","oracle_id":"2cdc1d82-30dc-4f0a-af20-33dde90269b1","name":"Starforged Sword","layout":"normal","mana_cost":"{4}","type_line":"Artifact — Equipment","oracle_text":"Gift a tapped Fish (You may promise an opponent a gift as you cast this spell. If you do, when it enters, they create a tapped 1/1 blue Fish creature token.)\nWhen this Equipment enters, if the gift was promised, attach this Equipment to target creature you control.\nEquipped creature gets +3/+3 and loses flying.\nEquip {3}","colors":[],"color_identity":[],"keywords":["Gift","Equip"],"games":["paper","mtgo","arena"],"set":"blb","collector_number":"249"}"#;
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(source, &rules)
            .expect("complete printed Starforged Sword");
        let ability = &card.abilities[1];
        assert!(
            matches!(&ability.ast, crate::AbilityAst::TriggeredEffects { trigger, targets, effects, .. }
            if trigger.intervening_condition == Some(crate::TriggerConditionSpec::SourceGiftPromised)
            && targets.len() == 1 && targets[0].minimum == 1 && targets[0].maximum == 1
            && matches!(effects.as_slice(), [crate::EffectSpec::AttachSourceToTarget { optional: false }]))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Gift a tapped Fish\n\nWhen this Equipment enters, if the gift was promised, attach it to target creature you control.\nEquipped creature gets +3/+3 and loses flying.\nEquip {3}"
        );
    }

    pub(crate) fn gift_costs_and_riders_compile_through_oracle() {
        let ruleset = crate::default_ruleset().unwrap();
        for (gift, body) in [
            ("Gift a card", "Draw a card."),
            ("Gift a Food", "Destroy target creature."),
            ("Gift a Treasure", "Draw two cards."),
        ] {
            let source = serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-000000009174", "name": "Generic Offering", "layout": "normal", "mana_cost": "{1}", "type_line": "Instant", "oracle_text": format!("{gift}\n{body}") });
            let card =
                crate::compile_json_line(&source.to_string(), &ruleset).expect("gift lowers");
            assert!(card.card.faces[0].gift.is_some());
            assert!(matches!(
                card.abilities[0].spec.effects[0],
                crate::EffectSpec::Gift { .. }
            ));
            assert!(
                card.abilities[0]
                    .program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::StateQuery)
            );
        }
        for (body, kind) in [
            (
                "Gift a Food\nDestroy target creature. If the gift wasn't promised, you lose 2 life.",
                "Instant",
            ),
            (
                "Gift a card\nCounter target creature spell. If the gift was promised, instead counter target spell.",
                "Instant",
            ),
            (
                "Gift a Treasure\nReturn target spell to its owner's hand. If the gift was promised, players can't cast spells this turn.",
                "Instant",
            ),
            (
                "Gift a card\nReach\nWhen this creature enters, if the gift was promised, destroy target artifact or enchantment an opponent controls.",
                "Creature — Raccoon Archer",
            ),
        ] {
            let mut source = serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-000000009175", "name": "Generic Gift Contract", "layout": "normal", "mana_cost": "{1}", "type_line": kind, "oracle_text": body, "keywords": ["Gift", "Treasure"] });
            if kind.starts_with("Creature") {
                source["power"] = "4".into();
                source["toughness"] = "4".into();
                source["keywords"] = serde_json::json!(["Reach", "Gift"]);
            }
            let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("{body}: {error:?}"));
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence)
                .unwrap_or_else(|error| panic!("{body}: {error:?}"));
            crate::load_cardpack(&bytes)
                .expect("gift artifact admits its continuous contributions");
        }
        let unsupported_rider = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009176",
            "name": "Generic Conditional Offering",
            "layout": "normal",
            "mana_cost": "{1}",
            "type_line": "Instant",
            "oracle_text": "Gift a card\nCreatures you control get +2/+0 until end of turn. If the gift was promised, those creatures gain first strike until end of turn."
        });
        assert!(crate::compile_json_line(&unsupported_rider.to_string(), &ruleset).is_err());
    }
}
