use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

use super::{CharacteristicError, CharacteristicRules, apply_effect_operation, layer_order};
use crate::state::{
    ContinuousLayer, CurrentCharacteristics, MagicState, PowerToughnessLayer, Timestamp,
};

#[path = "effect_application_static_base.rs"]
mod static_base;

pub(super) struct CharacteristicEffectApplication<'a> {
    pub(super) state: &'a MagicState,
    pub(super) catalog: &'a DefinitionCatalog,
    pub(super) rules: &'a CharacteristicRules,
    pub(super) object: ObjectId,
}

impl CharacteristicEffectApplication<'_> {
    pub(super) fn apply_with_static_base_before_counters(
        &self,
        query: &mut super::CharacteristicQuery<'_>,
        effects: &[layer_order::ApplicableEffectPart<'_>],
        current: &mut CurrentCharacteristics,
        include_retained: bool,
        base: &mut Option<super::power_toughness::Values>,
    ) -> Result<usize, CharacteristicError> {
        static_base::apply(self, query, effects, current, include_retained, base)
    }

    pub(super) fn apply_before_counter_sublayer(
        &self,
        effects: &[layer_order::ApplicableEffectPart<'_>],
        current: &mut CurrentCharacteristics,
    ) -> Result<usize, CharacteristicError> {
        self.apply_before_layer(
            effects,
            current,
            ContinuousLayer::PowerToughness(PowerToughnessLayer::Counters),
        )
    }

    pub(super) fn apply_before_layer_with_statics_deferred(
        &self,
        effects: &[layer_order::ApplicableEffectPart<'_>],
        current: &mut CurrentCharacteristics,
        boundary: ContinuousLayer,
    ) -> Result<usize, CharacteristicError> {
        for (index, effect) in effects.iter().enumerate() {
            if effect.layer >= boundary {
                return Ok(index);
            }
            if !matches!(
                effect.layer,
                ContinuousLayer::Type | ContinuousLayer::Color | ContinuousLayer::Ability
            ) {
                self.apply_one(effect, current, None)?;
            }
        }
        Ok(effects.len())
    }

    pub(super) fn apply_before_layer(
        &self,
        effects: &[layer_order::ApplicableEffectPart<'_>],
        current: &mut CurrentCharacteristics,
        boundary: ContinuousLayer,
    ) -> Result<usize, CharacteristicError> {
        let mut pending = (boundary > ContinuousLayer::Ability)
            .then(|| super::rules_grants::Pending::new(self.state, self.object));
        let mut record = super::perpetual_layers::Pending::all(self.state, self.object);
        for (index, effect) in effects.iter().enumerate() {
            if effect.layer >= boundary {
                record.apply_before(boundary, Some(Timestamp(0)), self.catalog, current);
                if let Some(pending) = &mut pending {
                    pending.grant_before(None, self.catalog, current);
                }
                return Ok(index);
            }
            if effect.layer == ContinuousLayer::Ability
                && let Some(pending) = &mut pending
            {
                pending.grant_before(Some(effect.timestamp), self.catalog, current);
            }
            record.apply_before(effect.layer, Some(effect.timestamp), self.catalog, current);
            self.apply_one(effect, current, None)?;
        }
        record.apply_before(boundary, Some(Timestamp(0)), self.catalog, current);
        if let Some(pending) = &mut pending {
            pending.grant_before(None, self.catalog, current);
        }
        Ok(effects.len())
    }

    #[inline]
    pub(super) fn apply(
        &self,
        effects: &[layer_order::ApplicableEffectPart<'_>],
        current: &mut CurrentCharacteristics,
        mut controlled_since: Option<&mut Timestamp>,
    ) -> Result<(), CharacteristicError> {
        for effect in effects {
            self.apply_one(effect, current, controlled_since.as_deref_mut())?;
        }
        Ok(())
    }

    #[inline]
    pub(super) fn apply_one(
        &self,
        effect: &layer_order::ApplicableEffectPart<'_>,
        current: &mut CurrentCharacteristics,
        controlled_since: Option<&mut Timestamp>,
    ) -> Result<(), CharacteristicError> {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_characteristic_effect_application();
        let Some(operation) = self.rules.effect_operation(effect.operation) else {
            return Err(CharacteristicError::UnknownEffectOperation);
        };
        let prior_controller = current.controller;
        apply_effect_operation(
            self.state,
            self.catalog,
            self.rules,
            operation,
            effect.captures,
            self.object,
            current,
        )?;
        if current.controller != prior_controller
            && let Some(since) = controlled_since
        {
            *since = effect.timestamp;
        }
        Ok(())
    }
}

pub(in crate::state) fn apply_effects_tracking_control(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    controlled_since: Option<&mut Timestamp>,
) -> Result<(), CharacteristicError> {
    let effects = layer_order::ordered_applicable_effects(state, object)?;
    CharacteristicEffectApplication {
        state,
        catalog,
        rules,
        object,
    }
    .apply(&effects, current, controlled_since)
}
