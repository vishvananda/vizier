//! Restore the public lit numbers of an Attraction card in a fresh
//! independent root.
use super::{SemanticSetup, SemanticSetupError};
use crate::state::{
    ATTRACTION_LIGHTS, DesignationOccurrenceId, DesignationState, Duration, RuleTag, RulesSource,
    TypedValue,
};
use std::sync::Arc;
use vizier_content_magic::CardDeckRestriction;
use vizier_core::{CheckedI64, ObjectId};

impl SemanticSetup {
    pub(in crate::game) fn restore_attraction_lights(
        &mut self,
        object: ObjectId,
        row: &crate::SemanticAttractionLights,
    ) -> Result<(), SemanticSetupError> {
        let component = self
            .engine
            .state
            .objects()
            .get(object)
            .and_then(|object| object.representation.card_like())
            .and_then(|card| card.components().get(row.component_index as usize))
            .copied()
            .filter(|_| !self.failed)
            .ok_or(SemanticSetupError::Content)?;
        let created_at = self.engine.state.next_timestamp;
        let catalog = self.engine.pack.clone();
        let component = Arc::make_mut(&mut self.engine.state.components)
            .get_mut(component)
            .ok_or(SemanticSetupError::Content)?;
        // Some printing of the card must show these numbers.
        let printed = catalog
            .catalog()
            .card(component.definition)
            .is_some_and(|card| {
                card.deck_restrictions
                    .contains(&CardDeckRestriction::AttractionLights(row.lights))
            });
        if !printed
            || component
                .designations
                .iter()
                .any(|record| record.kind == ATTRACTION_LIGHTS)
        {
            return Err(SemanticSetupError::Content);
        }
        component.designations.push(DesignationState {
            id: DesignationOccurrenceId(u64::from(component.id.index()) + 1),
            kind: ATTRACTION_LIGHTS,
            slot: 0,
            value: TypedValue::Integer(CheckedI64::new(i64::from(row.lights))),
            source: RulesSource::Rule(RuleTag(717)),
            created_at,
            duration: Duration::Permanent,
        });
        // A lit number can change a trigger without changing a live object's
        // fields.
        self.engine.state.objects_mut();
        Ok(())
    }
}
