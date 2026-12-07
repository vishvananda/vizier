use crate::{AbilitySpec, TriggerEventKind};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};
// Saga frames compile their chapter bodies through the ordinary effect owner.
#[cfg(test)]
use crate::CardCoverage;
use crate::{AbilityAst, EffectSpec};

pub(crate) fn chapter_line(clause: &str) -> Option<(u32, &str)> {
    let (symbols, body) = clause.split_once(" — ")?;
    let mut mask = 0_u32;
    let mut previous = 0;
    for symbol in symbols.split(", ") {
        let chapter = (1..=32).find(|chapter| roman(*chapter) == symbol)?;
        if chapter <= previous {
            return None;
        }
        previous = chapter;
        let bit = 1 << (chapter - 1);
        if mask & bit != 0 {
            return None;
        }
        mask |= bit;
    }
    // Ability words are presentation, never a second semantic dispatch.
    let body = body.split_once(" — ").map_or(body, |(_, body)| body);
    Some((mask, body))
}

/// Chapter ability words label the effect but do not change its rules.
pub(crate) fn comparison_line(clause: &str) -> Option<String> {
    let (symbols, _) = clause.split_once(" — ")?;
    let (_, body) = chapter_line(clause)?;
    Some(format!("{symbols} — {body}"))
}

pub(crate) fn read_ahead(final_chapter: u32) -> Option<(AbilityAst, &'static str, &'static str)> {
    let choice = vizier_content_magic::read_ahead::choice(final_chapter)?;
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            crate::EffectPrimitive::ChooseStoredInteger {
                timing: crate::StoredIntegerTiming::Entry,
                recipient: crate::EffectRecipient::Source,
                slot: choice.slot,
                minimum: choice.minimum,
                maximum: choice.maximum,
                optional: false,
            },
        )),
        "static.saga_read_ahead",
        "layout.saga_read_ahead",
    ))
}

pub(crate) fn chapter_trigger(chapters: u32) -> Option<crate::TriggerSpec> {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    let mut numbers = (1..=32).filter(|chapter| chapters & (1 << (chapter - 1)) != 0);
    trigger.event = crate::TriggerEventKind::SagaChapter(numbers.next()?);
    trigger.additional_events = numbers.map(crate::TriggerEventKind::SagaChapter).collect();
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    Some(trigger)
}

pub(crate) fn chapter_from_spell(
    trigger: crate::TriggerSpec,
    lowered: (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let (AbilityAst::SpellEffects(spec), syntax, mechanic) = lowered else {
        return None;
    };
    // Chapter triggers cannot inherit spell-only announcement or resolution metadata.
    if !spec.additional_costs.is_empty()
        || spec.target_count_cost_increase.is_some()
        || spec.casting_restriction.is_some()
        || spec.variable_mana_requirement.is_some()
        || spec.variable_maximum.is_some()
        || spec.variable_definition.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || spec.mode_choice.is_some()
    {
        return None;
    }
    let ast = AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: spec.targets,
        mode_choice: spec.mode_choice,
        effects: spec.effects,
        duration: spec.duration,
    };
    // Parsing a spell body does not prove that the same composition has a
    // trigger lowering. Reject it before the infallible ordinary lowerer.
    crate::compiler::lower_one_effect_spec(&AbilitySpec::from_ast(&ast))?;
    Some((ast, syntax, mechanic))
}

pub(crate) fn transformed_return(trigger: crate::TriggerSpec) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        trigger,
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ManageLinkedExile {
                recipient: crate::EffectRecipient::Source,
                kind: vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformed,
            },
        )],
    )
}

fn roman(mut number: u32) -> String {
    let mut text = String::new();
    for (value, symbol) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while number >= value {
            text.push_str(symbol);
            number -= value;
        }
    }
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    fn compile(text: &str) -> Result<crate::CompiledCard, Box<CardCoverage>> {
        crate::compile_json_line(
            &serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000714",
                "name": "Generic Saga", "layout": "saga", "type_line": "Enchantment — Saga",
                "oracle_text": text, "keywords": [], "mana_cost": "{W}"
            })
            .to_string(),
            &crate::default_ruleset().unwrap(),
        )
    }
    pub(crate) fn chapters_and_read_ahead_lower_to_typed_effects() {
        let card = compile("Read ahead\nI, II — You gain 1 life.\nIII — Create a 1/1 white Soldier creature token.").unwrap();
        assert_eq!(card.abilities.len(), 3);
        assert_eq!(
            card.abilities[1].spec.trigger.as_ref().unwrap().event,
            crate::TriggerEventKind::SagaChapter(1)
        );
        assert_eq!(card.abilities[2].spec.kind, crate::AbilityKind::Triggered);
        assert!(compile("I, II, III, IV — Stampede! — Other creatures you control get +1/+0 until end of turn.").is_ok());
    }
    pub(crate) fn malformed_symbols_and_missing_chapters_are_refused() {
        for text in [
            "Read ahead",
            "IIII — You gain 1 life.",
            "I, I — You gain 1 life.",
            "I, II extra — You gain 1 life.",
            "I — As an additional cost to cast this spell, discard a card. Draw a card.",
        ] {
            assert!(compile(text).is_err(), "{text}");
        }
        assert_eq!(
            chapter_line("IX, X — You gain 1 life."),
            Some((768, "You gain 1 life."))
        );
    }
}

#[cfg(test)]
pub(crate) mod roundtrip_tests {
    pub(crate) fn chapter_frames_render_and_decode() {
        for (type_line, power, text) in [
            (
                "Enchantment Creature — Saga Bird Moogle",
                Some("3"),
                "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II, III, IV — Stampede! — Other creatures you control get +1/+0 until end of turn.",
            ),
            (
                "Enchantment — Saga",
                None,
                "Read ahead\nI — Create a 1/1 white Soldier creature token.\nII — You gain 2 life.",
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000714", "name": "Generic Saga",
                "layout": "saga", "type_line": type_line, "mana_cost": "{2}{W}",
                "power": power, "toughness": power, "keywords": [], "oracle_text": text,
            });
            let base = crate::default_ruleset().unwrap();
            let original = crate::compile_json_line(&source.to_string(), &base).unwrap();
            assert!(!original.abilities.is_empty(), "{original:?}");
            let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&original)).unwrap();
            let catalog = crate::build_catalog(vec![original], &ruleset).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            assert_eq!(
                crate::normalize_oracle_for_comparison(text, &[]).unwrap(),
                crate::normalize_oracle_for_comparison(&rendered, &[]).unwrap(),
            );
            assert!(rendered.contains('I'), "{rendered}");
        }
        assert!(super::comparison_line("Stampede! — You gain 1 life.").is_none());
        assert!(super::comparison_line("IIII — Stampede! — You gain 1 life.").is_none());
        assert_ne!(
            super::comparison_line("I — Stampede! — You gain 1 life."),
            super::comparison_line("II — Stampede! — You gain 1 life."),
        );
    }
}

pub(super) fn lower_effect(spec: &AbilitySpec) -> Option<Program> {
    if spec
        .trigger
        .as_ref()
        .is_some_and(|trigger| matches!(trigger.event, TriggerEventKind::SagaChapter(_)))
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::DrawThenDiscardChosen {
                    only_if_drawn: false,
                    optional: false,
                    ..
                }
            )]
        )
    {
        let mut program = crate::compiler_discard::lower_effect(&spec.effects[0], spec.kind)?;
        program.kind = ProgramKind::TriggerResolution;
        return Some(program);
    }
    if spec
        .trigger
        .as_ref()
        .is_some_and(|trigger| matches!(trigger.event, TriggerEventKind::SagaChapter(_)))
        && let [
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count,
                recipient: crate::EffectRecipient::AbilityController,
            }),
        ] = spec.effects.as_slice()
        && spec.targets.is_empty()
    {
        let mut program = crate::compiler_numeric::targeted_draw(count, false);
        program.kind = ProgramKind::TriggerResolution;
        return Some(program);
    }
    if !matches!(
        spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ManageLinkedExile {
                recipient: crate::EffectRecipient::Source,
                kind: vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformed,
            }
        )]
    ) || !spec.targets.is_empty()
    {
        return None;
    }
    let source = Register::new(0, ValueType::Target);
    let procedure = Register::new(1, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::CoreAction(ActionKind::ManageLinkedExile),
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: procedure,
                value: i64::from(
                    vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformed.tag(),
                ),
            },
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs: vec![source, procedure],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
#[path = "compiler_saga_tests.rs"]
pub(crate) mod prior_tests;

pub(super) fn remove_lowered_keyword(card: &mut crate::source::NormalizedCard) {
    if card.faces.iter().any(|face| {
        face.type_line
            .subtypes
            .iter()
            .any(|subtype| subtype == "Saga")
    }) {
        card.keywords
            .retain(|keyword| !keyword.eq_ignore_ascii_case("Read ahead"));
    }
}
