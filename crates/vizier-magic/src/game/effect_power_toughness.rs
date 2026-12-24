use super::query::RulesQuery;
use crate::state::{
    ContinuousEffect, ContinuousLayer, Duration, EffectId, EffectKind, EffectState, LayerPart,
    MagicEventKind, ObjectReference, PowerToughnessLayer, RulesSource, TypedValue,
};
use vizier_core::{ObjectId, PlayerId};

impl RulesQuery<'_> {
    pub(super) fn switch_power_toughness_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target: ObjectId,
    ) -> MagicEventKind {
        self.power_toughness_effect_from_captures(
            effect_id,
            source_object,
            controller,
            program,
            (
                target,
                vec![TypedValue::Object(ObjectReference::Live(target))],
            ),
            (
                super::command::SWITCH_POWER_TOUGHNESS_EFFECT,
                PowerToughnessLayer::Switch,
                Duration::Permanent,
            ),
        )
    }

    pub(super) fn pump_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target: ObjectId,
        adjustment: (i64, i64),
    ) -> MagicEventKind {
        self.power_toughness_effect(
            effect_id,
            source_object,
            controller,
            program,
            (target, (adjustment.0, Some(adjustment.1))),
            (
                super::command::PUMP_EFFECT,
                PowerToughnessLayer::Modify,
                Duration::UntilEndOfTurn(crate::state::TurnIdRef {
                    game: self.address().game,
                    flow: self.active_flow_id(),
                    turn: self.active_flow().turn.turn,
                }),
            ),
        )
    }

    pub(super) fn base_power_toughness_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target: ObjectId,
        values: (i64, Option<i64>),
    ) -> MagicEventKind {
        // Retain the established replay capture layouts for these encodings.
        let operation = if values.1.is_some() {
            super::command::SET_BASE_POWER_TOUGHNESS_EFFECT
        } else {
            super::command::SET_BASE_POWER_EFFECT
        };
        self.power_toughness_effect(
            effect_id,
            source_object,
            controller,
            program,
            (target, values),
            (
                operation,
                PowerToughnessLayer::Set,
                Duration::UntilEndOfTurn(crate::state::TurnIdRef {
                    game: self.address().game,
                    flow: self.active_flow_id(),
                    turn: self.active_flow().turn.turn,
                }),
            ),
        )
    }

    pub(super) fn base_toughness_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target: ObjectId,
        toughness: i64,
    ) -> MagicEventKind {
        self.power_toughness_effect_from_captures(
            effect_id,
            source_object,
            controller,
            program,
            (
                target,
                vec![
                    TypedValue::Object(ObjectReference::Live(target)),
                    TypedValue::Integer(toughness.into()),
                ],
            ),
            (
                super::command::SET_BASE_TOUGHNESS_EFFECT,
                PowerToughnessLayer::Set,
                Duration::Permanent,
            ),
        )
    }

    fn power_toughness_effect(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target_values: (ObjectId, (i64, Option<i64>)),
        semantics: (crate::state::EffectKindId, PowerToughnessLayer, Duration),
    ) -> MagicEventKind {
        let (target, values) = target_values;
        let (power, toughness) = values;
        let mut captured = Vec::with_capacity(2 + usize::from(toughness.is_some()));
        captured.push(TypedValue::Object(ObjectReference::Live(target)));
        captured.push(TypedValue::Integer(power.into()));
        if let Some(toughness) = toughness {
            captured.push(TypedValue::Integer(toughness.into()));
        }
        self.power_toughness_effect_from_captures(
            effect_id,
            source_object,
            controller,
            program,
            (target, captured),
            semantics,
        )
    }

    fn power_toughness_effect_from_captures(
        &self,
        effect_id: EffectId,
        source_object: &ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        target_and_captures: (ObjectId, Vec<TypedValue>),
        semantics: (crate::state::EffectKindId, PowerToughnessLayer, Duration),
    ) -> MagicEventKind {
        let (target, captured) = target_and_captures;
        let (operation, layer, duration) = semantics;
        MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_id,
            game: self.address().game,
            flow: Some(self.active_flow_id()),
            source: RulesSource::Object(source_object.clone()),
            controller: Some(controller),
            created_at: self.next_timestamp(),
            duration,
            program,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: super::effect_creation::locked_affected_set(self, target),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::PowerToughness(layer),
                    operation,
                    capture_range: 0..u16::try_from(captured.len())
                        .expect("at most three captures"),
                    timestamp: self.next_timestamp(),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured,
        }))
    }
}
