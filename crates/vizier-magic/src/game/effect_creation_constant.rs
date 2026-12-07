//! Instantiate constant characteristic parts using the existing layer constructors.
use super::{
    Color, ContinuousEffect, ContinuousEffectContext, ContinuousEffectMutation, ContinuousLayer,
    Duration, EffectId, EffectKind, EffectState, EngineFault, LayerPart, MagicEventKind,
    ObjectReference, RulesQuery, RulesSource, TypedValue, locked_affected_set,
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
            let color = vizier_content_magic::ManaColor::from_runtime_bit(*mask)
                .ok_or(EngineFault::Characteristics)?;
            let color = match color {
                vizier_content_magic::ManaColor::White => Color::White,
                vizier_content_magic::ManaColor::Blue => Color::Blue,
                vizier_content_magic::ManaColor::Black => Color::Black,
                vizier_content_magic::ManaColor::Red => Color::Red,
                vizier_content_magic::ManaColor::Green => Color::Green,
                vizier_content_magic::ManaColor::Colorless => {
                    return Err(EngineFault::Characteristics);
                }
            };
            engine.color_effect(effect_id, context, target, color)
        }
        Op::SetCardName(hash) => {
            let (name, _) =
                vizier_content_magic::card_name_by_semantic_hash(engine.pack.catalog(), *hash)
                    .ok_or(EngineFault::Characteristics)?;
            MagicEventKind::EffectCreated(EffectState {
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
            })
        }
        _ => return Ok(None),
    };
    Ok(Some(event))
}
