//! Instantiate constant characteristic parts using the existing layer constructors.
use super::{
    ContinuousEffect, ContinuousEffectContext, ContinuousEffectMutation, ContinuousLayer, Duration,
    EffectId, EffectKind, EffectState, EngineFault, LayerPart, MagicEventKind, ObjectReference,
    RulesQuery, RulesSource, TypedValue, locked_affected_set,
};

pub(super) fn mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    request: &ContinuousEffectMutation<'_>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    use vizier_content_magic::StaticOperation as Op;
    let Some(target) = request.target else {
        return Ok(None);
    };
    let event = match request.operation {
        Op::SetConstantBasePowerToughness { power, toughness } => engine
            .base_power_toughness_effect(
                effect_id,
                context.source_object,
                context.controller,
                context.provenance_program,
                target,
                (*power, Some(*toughness)),
            ),
        Op::SetColorSet(mask) => {
            if let Some(words) = context.color_words {
                return engine
                    .color_set_effect(effect_id, context, target, words.bits())
                    .map(Some);
            }
            let mask = text_color_mask(engine, context, request, *mask);
            engine.color_set_effect(effect_id, context, target, mask)?
        }
        Op::AddColorSet(mask) => {
            let mask = context.color_words.map_or_else(
                || text_color_mask(engine, context, request, *mask),
                vizier_content_magic::ColorSet::bits,
            );
            engine.color_addition_effect(effect_id, context, target, mask)?
        }
        Op::SetCardName(hash) => {
            let (name, _) =
                vizier_content_magic::card_name_by_semantic_hash(engine.pack.catalog(), *hash)
                    .ok_or(EngineFault::Characteristics)?;
            MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.address().game,
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(context.source_object.clone()),
                controller: Some(context.controller),
                created_at: engine.next_timestamp(),
                duration: Duration::Permanent,
                program: context.provenance_program,
                kind: EffectKind::Continuous(ContinuousEffect {
                    affected: locked_affected_set(engine, target),
                    duration_conditions: Vec::new(),
                    parts: vec![LayerPart {
                        layer: ContinuousLayer::Text,
                        operation: super::super::command::SET_CARD_NAME_EFFECT,
                        capture_range: 0..2,
                        timestamp: engine.next_timestamp(),
                        depends_on: Vec::new(),
                        reads: Vec::new(),
                        writes: Vec::new(),
                    }],
                }),
                captured: vec![
                    TypedValue::Object(ObjectReference::Live(target)),
                    TypedValue::CardName(name),
                ],
            }))
        }
        Op::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: false,
        } => MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: engine.address().game,
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(context.source_object.clone()),
            controller: Some(context.controller),
            created_at: engine.next_timestamp(),
            duration: Duration::Permanent,
            program: context.provenance_program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: locked_affected_set(engine, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::Ability,
                    operation: super::super::command::REMOVE_ALL_ABILITIES_EFFECT,
                    capture_range: 0..1,
                    timestamp: engine.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![TypedValue::Object(ObjectReference::Live(target))],
        })),
        _ => return Ok(None),
    };
    Ok(Some(event))
}

/// The color words of a resolving spell, as its text reads now (rule 612.2).
/// An ability has the words it captured, or the printed words when it
/// captured none.
fn text_color_mask(
    engine: RulesQuery<'_>,
    context: ContinuousEffectContext<'_>,
    request: &ContinuousEffectMutation<'_>,
    mask: u8,
) -> u8 {
    let is_live_spell = context.source_object == context.duration_source
        && matches!(context.duration_source, ObjectReference::Live(_))
        && engine
            .reference_object(context.duration_source)
            .is_some_and(|object| matches!(&object.role, crate::state::ObjectRole::Spell(_)));
    if !is_live_spell || !super::super::activation_announcement::spells_color_words(mask) {
        return mask;
    }
    let substitutions = super::super::text_words::ability_substitutions(
        engine,
        context.duration_source,
        request.source_ability,
    );
    super::super::text_words::color_bits(mask, &substitutions)
}
