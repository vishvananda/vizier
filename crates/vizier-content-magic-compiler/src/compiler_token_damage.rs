//! One trigger per player for a batch of controlled creature-token combat damage.
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, TriggerSubject};
fn exile_effect() -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::MoveTarget(crate::TargetMoveSpec::from(
        crate::ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: crate::ZoneMovePlacement::Top,
        },
    )))
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    if !spec.trigger.as_ref().is_some_and(|trigger| {
        trigger.subject == TriggerSubject::ControlledCreatureTokensCombatDamage
    }) {
        return None;
    }
    if spec.effects == [exile_effect()] {
        return Some(vizier_content_magic::convert_program::token_damage_exile());
    }
    if spec.effects
        == [
            exile_effect(),
            EffectSpec::Primitive(EffectPrimitive::CopyObject { object: 0 }),
            EffectSpec::CopiedCardCastThenConvertSource,
        ]
    {
        return Some(vizier_content_magic::convert_program::token_damage_copy_cast());
    }
    if spec.effects
        == [EffectSpec::Primitive(EffectPrimitive::Draw {
            count: crate::NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        })]
    {
        return Some(vizier_content_magic::convert_program::token_damage_draw());
    }
    None
}

#[cfg(test)]
pub(crate) fn assertions() {
    let source = include_str!("../../../fixtures/cards/foundation-token-damage.jsonl");
    let rules = crate::default_ruleset().unwrap();
    let compiled = source
        .lines()
        .map(|line| crate::compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = crate::draft_evidence(&compiled).unwrap();
    let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
    let pack = crate::load_cardpack(&artifact).unwrap();
    let card = &pack.catalog.cards[0];
    for face in &card.faces {
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_face(card.id, *face);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
}
