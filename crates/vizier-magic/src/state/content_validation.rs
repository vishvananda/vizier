use std::fmt;

use vizier_content_magic::{
    CardDefId, CardNameId, DefinitionCatalog, ProgramId, TokenDefId, TypeLine,
};

use super::{
    CardSubstrate, ExecutionState, MagicState, ObjectRole, RecordValue, Representation, TypedValue,
};
use crate::CardPack;

const CORE_PROGRAM_INDEX: u32 = u32::MAX;

/// Checks every content-backed reference against the match's frozen cardpack.
///
/// # Errors
///
/// Returns a typed error for a mismatched header or an unknown content ID.
pub fn validate_pinned_content(
    state: &MagicState,
    pack: &CardPack,
) -> Result<(), StateContentError> {
    if state.header.cardpack_hash != pack.canonical_hash()
        || state.header.ruleset_hash != pack.ruleset().hash()
    {
        return Err(StateContentError::HeaderMismatch);
    }
    let catalog = pack.catalog();
    for component in state.components.values() {
        if pack.physical_card(component.definition).is_none() {
            return Err(StateContentError::UnknownCardDefinition);
        }
        validate_designations(catalog, &component.designations)?;
    }
    for (_, object) in state.objects().iter() {
        validate_representation(catalog, &object.representation)?;
        if let Some(card) = object.representation.card_like() {
            super::melded_components::parts(state, catalog, card)
                .map_err(|_| StateContentError::UnknownCardDefinition)?;
        }
        validate_role(catalog, &object.role)?;
        validate_designations(catalog, &object.designations)?;
    }
    for (_, effect) in state.effects().iter() {
        require_program(catalog, effect.program)?;
        if super::retained_static::is_retained(effect) {
            let source = super::retained_static::source(state, effect)
                .ok_or(StateContentError::UnknownSemantic)?;
            super::retained_static::definition(catalog, source, effect.program)
                .ok_or(StateContentError::UnknownSemantic)?;
        }
        validate_values(catalog, &effect.captured)?;
    }
    for (_, game) in state.instances.iter() {
        validate_designations(catalog, &game.designations)?;
        if !game
            .dungeons
            .values()
            .all(|progress| super::dungeon_progress::valid_content(catalog, progress))
        {
            return Err(StateContentError::UnknownCardDefinition);
        }
        for player in game.players.values() {
            validate_designations(catalog, &player.designations)?;
            for mana in &player.mana {
                validate_mana_restrictions(catalog, &mana.restrictions)?;
            }
        }
        for team in game.teams.values() {
            validate_designations(catalog, &team.designations)?;
        }
        for (_, flow) in game.flows.iter() {
            for trigger in &flow.pending_triggers {
                if let super::PendingTriggerOrigin::Card {
                    ability, program, ..
                } = trigger.origin
                {
                    if catalog.ability(ability).is_none() {
                        return Err(StateContentError::UnknownAbility);
                    }
                    require_program(catalog, program)?;
                }
                validate_values(catalog, &trigger.captured)?;
            }
        }
        validate_execution(catalog, &game.execution)?;
    }
    for lki in state.last_known.values() {
        validate_characteristics(catalog, &lki.characteristics)?;
    }
    for record in state.records().values() {
        for value in record.fields.iter().flatten() {
            validate_record_value(catalog, value)?;
        }
    }
    Ok(())
}

fn validate_representation(
    catalog: &DefinitionCatalog,
    representation: &Representation,
) -> Result<(), StateContentError> {
    match representation {
        Representation::CardLike(card_like) => {
            validate_card_like_content(catalog, card_like)?;
        }
        Representation::Ability { definition, .. } => {
            if catalog.ability(*definition).is_none() {
                return Err(StateContentError::UnknownAbility);
            }
        }
        Representation::Emblem { definition, .. } => {
            if super::emblem::ability_face(catalog, *definition).is_none() {
                return Err(StateContentError::UnknownCardDefinition);
            }
        }
        Representation::InherentAbility(_) => {}
    }
    Ok(())
}

pub(crate) fn validate_card_like_content<O, C, T, E>(
    catalog: &DefinitionCatalog,
    card_like: &super::CardLikeRepresentation<O, C, T, E>,
) -> Result<(), StateContentError> {
    if let Some(copy) = &card_like.copy {
        if copy
            .copiable
            .mana_cost
            .is_some_and(|cost| catalog.cost(cost).is_none())
        {
            return Err(StateContentError::UnknownSemantic);
        }
        validate_name(catalog, copy.copiable.name)?;
        if copy
            .copiable
            .mana_cost
            .is_some_and(|cost| catalog.cost(cost).is_none())
        {
            return Err(StateContentError::UnknownSemantic);
        }
        validate_type_line(catalog, &copy.copiable.type_line)?;
        validate_abilities(catalog, &copy.copiable.abilities)?;
        validate_keywords(catalog, &copy.copiable.keywords)?;
    }
    if let Some(payment) = &card_like.face.mask_payment {
        if payment.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
            return Err(StateContentError::UnknownSemantic);
        }
        for unit in payment {
            if unit.amount.get() <= 0 {
                return Err(StateContentError::UnknownSemantic);
            }
            validate_mana_restrictions(catalog, &unit.restrictions)?;
        }
    }
    if let CardSubstrate::Components {
        definition,
        components,
        arrangement: super::ComponentArrangement::Melded { result },
    } = &card_like.substrate
    {
        require_card(catalog, *result)?;
        if *definition != *result
            || components.len() != 2
            || catalog
                .meld_pair(*result)
                .is_none_or(|pair| pair.result != *result)
        {
            return Err(StateContentError::UnknownCardDefinition);
        }
    }
    if let CardSubstrate::Components {
        arrangement: super::ComponentArrangement::Mutated { parts, .. },
        ..
    } = &card_like.substrate
    {
        for part in parts.iter() {
            validate_card_like_content(catalog, part)?;
        }
        if let Some(definition) = card_like.card_definition() {
            let face = catalog
                .face(card_like.face.face)
                .ok_or(StateContentError::UnknownFace)?;
            if face.card != definition {
                return Err(StateContentError::FaceDefinitionMismatch);
            }
        }
        return Ok(());
    }
    let definition = match &card_like.substrate {
        CardSubstrate::Opaque { .. } => {
            if card_like.face.face_down.is_none() || card_like.copy.is_some() {
                return Err(StateContentError::UnknownSemantic);
            }
            None
        }
        CardSubstrate::Components {
            definition,
            components: _,
            arrangement: _,
        }
        | CardSubstrate::Virtual { definition, .. } => {
            require_card(catalog, *definition)?;
            Some(*definition)
        }
        CardSubstrate::Token { definition, .. } => {
            require_token(catalog, *definition)?;
            None
        }
    };
    if let Some(definition) = definition {
        let face = catalog
            .face(card_like.face.face)
            .ok_or(StateContentError::UnknownFace)?;
        if face.card != definition {
            return Err(StateContentError::FaceDefinitionMismatch);
        }
    }
    Ok(())
}

fn validate_role(catalog: &DefinitionCatalog, role: &ObjectRole) -> Result<(), StateContentError> {
    match role {
        ObjectRole::Spell(spell) => {
            require_program(catalog, spell.program)?;
            validate_payment(catalog, &spell.payment)
        }
        ObjectRole::StackAbility(ability) => {
            let definition = catalog
                .ability(ability.definition)
                .ok_or(StateContentError::UnknownAbility)?;
            if ability.choices.empty_modes_selected
                && (definition.chooses_modes_on_resolution()
                    || definition
                        .mode_choice
                        .as_ref()
                        .is_none_or(|choice| choice.minimum != 0))
            {
                return Err(StateContentError::UnknownSemantic);
            }
            require_program(catalog, ability.program)?;
            validate_values(catalog, &ability.captured)?;
            validate_payment(catalog, &ability.payment)
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Ok(()),
    }
}

fn validate_payment(
    catalog: &DefinitionCatalog,
    payment: &super::PaymentRecord,
) -> Result<(), StateContentError> {
    for entry in &payment.payments {
        validate_mana_restrictions(catalog, &entry.restrictions)?;
    }
    Ok(())
}

fn validate_mana_restrictions(
    catalog: &DefinitionCatalog,
    restrictions: &[super::ManaRestrictionId],
) -> Result<(), StateContentError> {
    for restriction in restrictions {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
        match restriction
            .definition()
            .ok_or(StateContentError::UnknownSemantic)?
        {
            Restriction::CastSpellWithCardType(card_type)
            | Restriction::CastSpellWithCardTypeOrNonSpellCosts(card_type)
            | Restriction::ActivateAbilityOfCardType(card_type) => {
                if catalog.registries.card_types.get(card_type).is_none() {
                    return Err(StateContentError::UnknownSemantic);
                }
            }
            Restriction::PayCumulativeUpkeep
            | Restriction::CastEquipmentOrActivateEquip
            | Restriction::NotForGenericCosts
            | Restriction::CastAnySpell
            | Restriction::ActivateAbility => {}
        }
    }
    Ok(())
}

fn validate_execution(
    catalog: &DefinitionCatalog,
    execution: &ExecutionState,
) -> Result<(), StateContentError> {
    match execution {
        ExecutionState::Running { transaction, .. } => validate_transaction(catalog, transaction),
        ExecutionState::AwaitingDecision {
            transaction,
            decision,
            continuation,
            ..
        } => {
            validate_transaction(catalog, transaction)?;
            validate_values(catalog, &decision.choices)?;
            require_program(catalog, continuation.program)?;
            validate_values(catalog, &continuation.registers)
        }
        ExecutionState::Ready
        | ExecutionState::BoundaryWork { .. }
        | ExecutionState::Faulted { .. } => Ok(()),
        ExecutionState::SuspendedBySubgame { continuation, .. } => {
            require_program(catalog, continuation.program)?;
            validate_values(catalog, &continuation.registers)
        }
    }
}

fn validate_transaction(
    catalog: &DefinitionCatalog,
    transaction: &super::TransactionState,
) -> Result<(), StateContentError> {
    for proposal in &transaction.proposals {
        if let super::EventProposalKind::CreateToken { definition, .. } = &proposal.kind {
            require_token(catalog, *definition)?;
        }
        if let super::EventProposalKind::ZoneChange(batch) = &proposal.kind {
            for transition in &batch.transitions {
                for successor in &transition.successors {
                    validate_representation(catalog, &successor.object.representation)?;
                    validate_role(catalog, &successor.object.role)?;
                    validate_designations(catalog, &successor.object.designations)?;
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_designations(
    catalog: &DefinitionCatalog,
    values: &[super::DesignationState],
) -> Result<(), StateContentError> {
    for value in values {
        validate_value(catalog, &value.value)?;
    }
    Ok(())
}

fn validate_record_value(
    catalog: &DefinitionCatalog,
    value: &RecordValue,
) -> Result<(), StateContentError> {
    match value {
        RecordValue::Scalar(value) => validate_value(catalog, value),
        RecordValue::List(values) => validate_values(catalog, values),
        RecordValue::Record(_) => Ok(()),
    }
}

fn validate_values(
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> Result<(), StateContentError> {
    for value in values {
        validate_value(catalog, value)?;
    }
    Ok(())
}

fn validate_creature_type(
    catalog: &DefinitionCatalog,
    subtype: vizier_content_magic::SubtypeId,
) -> Result<(), StateContentError> {
    let entry = catalog
        .registries
        .subtypes
        .get(subtype)
        .ok_or(StateContentError::UnknownSemantic)?;
    if vizier_content_magic::is_creature_subtype(&entry.external_id) {
        Ok(())
    } else {
        Err(StateContentError::UnknownSemantic)
    }
}

fn validate_value(
    catalog: &DefinitionCatalog,
    value: &TypedValue,
) -> Result<(), StateContentError> {
    match value {
        TypedValue::AbilityDefinition(definition) => catalog
            .ability(*definition)
            .map(|_| ())
            .ok_or(StateContentError::UnknownAbility),
        TypedValue::CardDefinition(definition) => require_card(catalog, *definition),
        TypedValue::CardName(name) => validate_name(catalog, *name),
        TypedValue::CreatureType(subtype) => validate_creature_type(catalog, *subtype),
        TypedValue::CardType(card_type) => catalog
            .registries
            .card_types
            .get(*card_type)
            .map(|_| ())
            .ok_or(StateContentError::UnknownSemantic),
        TypedValue::KeywordAbility(keyword) => validate_keywords(catalog, &[*keyword]),
        TypedValue::Player(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::Bool(_)
        | TypedValue::Integer(_)
        | TypedValue::Color(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::Rule(_) => Ok(()),
    }
}

pub(crate) fn validate_characteristics(
    catalog: &DefinitionCatalog,
    value: &super::CurrentCharacteristics,
) -> Result<(), StateContentError> {
    validate_name(catalog, value.name)?;
    validate_type_line(catalog, &value.type_line)?;
    validate_abilities(catalog, &value.abilities)?;
    validate_keywords(catalog, &value.keywords)
}

fn validate_type_line(
    catalog: &DefinitionCatalog,
    value: &TypeLine,
) -> Result<(), StateContentError> {
    if value
        .supertypes
        .iter()
        .any(|id| catalog.registries.supertypes.get(*id).is_none())
        || value
            .card_types
            .iter()
            .any(|id| catalog.registries.card_types.get(*id).is_none())
        || value
            .subtypes
            .iter()
            .any(|id| catalog.registries.subtypes.get(*id).is_none())
    {
        Err(StateContentError::UnknownSemantic)
    } else {
        Ok(())
    }
}

fn validate_abilities(
    catalog: &DefinitionCatalog,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Result<(), StateContentError> {
    if abilities
        .iter()
        .any(|ability| catalog.ability(*ability).is_none())
    {
        Err(StateContentError::UnknownAbility)
    } else {
        Ok(())
    }
}

fn validate_keywords(
    catalog: &DefinitionCatalog,
    keywords: &[vizier_content_magic::KeywordAbilityId],
) -> Result<(), StateContentError> {
    if keywords
        .iter()
        .any(|keyword| catalog.registries.keywords.get(*keyword).is_none())
    {
        Err(StateContentError::UnknownSemantic)
    } else {
        Ok(())
    }
}

fn require_card(
    catalog: &DefinitionCatalog,
    definition: CardDefId,
) -> Result<(), StateContentError> {
    if catalog.card(definition).is_some() {
        Ok(())
    } else {
        Err(StateContentError::UnknownCardDefinition)
    }
}

fn require_token(
    catalog: &DefinitionCatalog,
    definition: TokenDefId,
) -> Result<(), StateContentError> {
    if catalog.token(definition).is_some() {
        Ok(())
    } else {
        Err(StateContentError::UnknownCardDefinition)
    }
}

fn require_program(
    catalog: &DefinitionCatalog,
    program: ProgramId,
) -> Result<(), StateContentError> {
    if program.index() == CORE_PROGRAM_INDEX || catalog.program(program).is_some() {
        Ok(())
    } else {
        Err(StateContentError::UnknownProgram)
    }
}

fn validate_name(catalog: &DefinitionCatalog, name: CardNameId) -> Result<(), StateContentError> {
    if catalog.registries.card_names.get(name).is_some() {
        Ok(())
    } else {
        Err(StateContentError::UnknownCardName)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateContentError {
    FaceDefinitionMismatch,
    HeaderMismatch,
    UnknownAbility,
    UnknownCardDefinition,
    UnknownCardName,
    UnknownFace,
    UnknownProgram,
    UnknownSemantic,
}

impl fmt::Display for StateContentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "MTG state content validation failed: {self:?}")
    }
}

impl std::error::Error for StateContentError {}

#[cfg(test)]
mod tests {
    use vizier_content_magic::{CardDefId, CardTypeId};
    use vizier_core::{DeterministicRng, EventSeq, MatchId, ObjectId, PlayerId};

    use super::{StateContentError, validate_pinned_content};
    use crate::CardPack;
    use crate::state::{
        CardComponentState, ComponentOrigin, ComponentOwner, GameInt, MagicState, ManaExpiry,
        ManaKind, ManaRestrictionId, ManaUnit, ObjectReference, SeatId,
    };

    const CARD: &str = r#"{"id":"00000000-0000-0000-0000-000000000001","oracle_id":"00000000-0000-0000-0000-000000000002","name":"Audit Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","colors":["G"],"color_identity":["G"]}"#;

    #[test]
    fn pinned_content_rejects_unknown_definitions() {
        let pack = CardPack::from_json_lines(CARD).expect("cardpack");
        let match_id = MatchId([7; 16]);
        let rng = DeterministicRng::new(match_id, [8; 32], 1).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        state.header.cardpack_hash = pack.canonical_hash();
        state.header.ruleset_hash = pack.ruleset().hash();
        std::sync::Arc::make_mut(&mut state.components)
            .insert_with(|id| CardComponentState {
                id,
                owner: ComponentOwner::Player(PlayerId(1)),
                definition: CardDefId::from_index(99),
                origin: ComponentOrigin::Deck {
                    seat: SeatId(0),
                    slot: 0,
                },
                current_object: None,
                designations: Vec::new(),
            })
            .expect("component");

        assert_eq!(
            validate_pinned_content(&state, &pack),
            Err(StateContentError::UnknownCardDefinition)
        );
    }

    #[test]
    fn pinned_content_rejects_unknown_mana_restriction_card_types() {
        let pack = CardPack::from_json_lines(CARD).expect("cardpack");
        let match_id = MatchId([9; 16]);
        let rng = DeterministicRng::new(match_id, [10; 32], 1).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        state.header.cardpack_hash = pack.canonical_hash();
        state.header.ruleset_hash = pack.ruleset().hash();
        let restriction = ManaRestrictionId::cast_spell_with_card_type(CardTypeId::from_index(99))
            .expect("encodable card type");
        state
            .instances
            .get_mut(state.root_game)
            .expect("root game")
            .players
            .get_mut(&PlayerId(1))
            .expect("player")
            .mana
            .push(ManaUnit {
                kind: ManaKind::Colorless,
                amount: GameInt::new(1),
                source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
                produced_by: EventSeq(0),
                restrictions: vec![restriction],
                riders: Vec::new(),
                snow: false,
                cast_only: None,
                expires: ManaExpiry::Never,
            });

        assert_eq!(
            validate_pinned_content(&state, &pack),
            Err(StateContentError::UnknownSemantic)
        );
    }
}
