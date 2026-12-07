use super::TypedValue;

impl<O, C> TypedValue<O, C> {
    /// Preserve typed scalar facts while rebinding object/component references.
    /// Visibility and pinned-content validation remain the caller's responsibility.
    ///
    /// # Errors
    /// Propagates a rejected binding without changing the input.
    pub fn try_map_references<O2, C2, E>(
        &self,
        mut object: impl FnMut(&O) -> Result<O2, E>,
        mut component: impl FnMut(&C) -> Result<C2, E>,
    ) -> Result<TypedValue<O2, C2>, E> {
        Ok(match self {
            Self::Bool(value) => TypedValue::Bool(*value),
            Self::Integer(value) => TypedValue::Integer(*value),
            Self::Player(value) => TypedValue::Player(*value),
            Self::Object(value) => TypedValue::Object(object(value)?),
            Self::Component(value) => TypedValue::Component(component(value)?),
            Self::AbilityDefinition(value) => TypedValue::AbilityDefinition(*value),
            Self::BasicLandType(value) => TypedValue::BasicLandType(*value),
            Self::CardDefinition(value) => TypedValue::CardDefinition(*value),
            Self::CardName(value) => TypedValue::CardName(*value),
            Self::CreatureType(value) => TypedValue::CreatureType(*value),
            Self::CardType(value) => TypedValue::CardType(*value),
            Self::Color(value) => TypedValue::Color(*value),
            Self::KeywordAbility(value) => TypedValue::KeywordAbility(*value),
            Self::Rule(value) => TypedValue::Rule(*value),
        })
    }
}
