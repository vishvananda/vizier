//! Rendering for generic resolution-time movement compositions.

use vizier_rules::{
    ActionKind, IterationAuthority, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind,
    ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, CardDeckRestriction, CounterKind,
    DefinitionCatalog, ResolutionObjectDefinition, ResolutionPaymentCost, ResolutionPaymentOutcome,
    TargetOwnerRelation, TargetPredicate, TriggerPlayer,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_attached_owner_hand(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || !ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
    {
        return invalid("attached return ability shape");
    }
    let program = resolution_program(catalog, ability)?;
    let [attached] = program.parameters.as_slice() else {
        return invalid("attached return parameter");
    };
    let [
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("attached return operations");
    };
    if attached.value_type != ValueType::Target
        || owner_inputs.as_slice() != [*attached]
        || owner != hand_owner
        || inputs.as_slice() != [*attached, *hand, *owner]
    {
        return invalid("attached return operands");
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Return enchanted creature to its owner's hand.");
    Ok(output.finish())
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        .ok_or(RulesTextErrorKind::MissingMechanic)?;
    match mechanic {
        "zone.move_source_owner_hand" => render_source_owner_hand(catalog, face, ability),
        "zone.optional_hand_card_to_battlefield" => {
            render_optional_hand_card_to_battlefield(catalog, face, ability)
        }
        "zone.conditional_source_move_then_effects" => {
            render_source_move_then(catalog, face, ability)
        }
        "zone.resolution_payment_ownership_exchange" => {
            render_life_payment_exchange(catalog, face, ability)
        }
        "zone.simultaneous_exile" => render_simultaneous_exile(catalog, face, ability),
        "zone.return_source_to_battlefield" => {
            render_source_return_to_battlefield(catalog, face, ability)
        }
        "zone.return_exiled_cost_creature_conditional_counter" => {
            render_exile_cost_return_conditional_counter(catalog, ability)
        }
        _ => Err(RulesTextErrorKind::UnsupportedMechanic),
    }
}

fn render_exile_cost_return_conditional_counter(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell || ability.targets.len() != 1 {
        return invalid("additional-cost creature return ability shape");
    }
    let program = resolution_program(catalog, ability)?;
    let [
        Operation::ValidateTarget { .. },
        Operation::AsObjectSet { .. },
        Operation::ConstSubtype { value: subtype, .. },
        Operation::Select {
            selector: SelectorKind::ObjectsInSetWithSubtype,
            maximum: 1,
            ..
        },
        Operation::Query {
            kind: QueryKind::ObjectSetSize,
            ..
        },
        Operation::ConstInt { value: 0, .. },
        Operation::CompareInt { .. },
        Operation::ResolveRegion {
            kind: RegionKind::Battlefield,
            owner: None,
            ..
        },
        Operation::ConstInt { value: counter, .. },
        Operation::ConstInt { value: 1, .. },
        Operation::ConstInt { value: 0, .. },
        Operation::ConstBool { value: false, .. },
        Operation::ConstBool { value: false, .. },
        Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("additional-cost creature return program");
    };
    let counter = CounterKind::from_runtime_tag(*counter).ok_or(
        RulesTextErrorKind::InvalidProgramShape("additional-cost counter kind"),
    )?;
    let subtype = catalog.registries.subtypes.id_for(subtype).ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Subtype),
    )?;
    let mut output = TokenBuilder::default();
    output.text("As an additional cost to cast this spell, exile a creature you control.\nReturn target creature card from your graveyard to the battlefield. Put a ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" on that creature if the exiled creature was a ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(".");
    Ok(output.finish())
}

fn render_source_owner_hand(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || !ability.resolution_objects.is_empty()
    {
        return invalid("source return ability shape");
    }
    let program = resolution_program(catalog, ability)?;
    let [source, controller] = program.parameters.as_slice() else {
        return invalid("source return parameters");
    };
    let [
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("source return program");
    };
    if source.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || owner_inputs.as_slice() != [*source]
        || owner != hand_owner
        || move_inputs.as_slice() != [*source, *hand, *controller]
    {
        return invalid("typed source return operands");
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    if ability.active_zones.zones == [crate::AbilityZone::Graveyard] {
        output.text("Return this card from your graveyard to your hand.");
    } else {
        output.text("Return ");
        output.extend(object_subject(catalog, face, false));
        output.text(" to its owner's hand.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_optional_hand_card_to_battlefield(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || !ability.resolution_objects.is_empty()
    {
        return invalid("optional hand movement ability shape");
    }
    let Some(choice) = &ability.resolution_object_choice else {
        return invalid("optional hand movement choice");
    };
    if choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return invalid("optional hand movement choice shape");
    }
    let TargetPredicate::ZoneCards {
        zone: crate::AbilityZone::Hand,
        card_types,
        required_supertypes,
        required_subtypes,
    } = &choice.predicate
    else {
        return invalid("optional hand movement hand predicate");
    };
    let program = resolution_program(catalog, ability)?;
    super::selected_movement_decode::validate(program, RegionKind::Hand, false)?;

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("You may put ");
    if is_basic_subtype_land(catalog, card_types, required_supertypes, required_subtypes) {
        output.text("a basic ");
        output.token(RulesTextToken::Subtype(
            required_subtypes[0],
            TermCase::Canonical,
        ));
        output.text(" card");
    } else if required_supertypes.is_empty()
        && is_permanent_subtype(catalog, card_types, required_subtypes)
    {
        output.text("a ");
        output.token(RulesTextToken::Subtype(
            required_subtypes[0],
            TermCase::Canonical,
        ));
        output.text(" permanent card");
    } else {
        return invalid("optional hand movement card predicate");
    }
    output.text(" from your hand onto the battlefield.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn is_basic_subtype_land(
    catalog: &DefinitionCatalog,
    card_types: &[crate::CardTypeId],
    required_supertypes: &[crate::SupertypeId],
    required_subtypes: &[crate::SubtypeId],
) -> bool {
    let Some(land) = catalog.registries.card_types.id_for("Land") else {
        return false;
    };
    let Some(basic) = catalog.registries.supertypes.id_for("Basic") else {
        return false;
    };
    card_types == [land] && required_supertypes == [basic] && required_subtypes.len() == 1
}

fn is_permanent_subtype(
    catalog: &DefinitionCatalog,
    card_types: &[crate::CardTypeId],
    required_subtypes: &[crate::SubtypeId],
) -> bool {
    let matches_types = |names: &[&str]| {
        card_types.len() == names.len()
            && names.iter().all(|name| {
                catalog
                    .registries
                    .card_types
                    .id_for(name)
                    .is_some_and(|id| card_types.contains(&id))
            })
    };
    required_subtypes.len() == 1
        && (matches_types(&crate::MAGIC_PERMANENT_CARD_TYPES)
            || matches_types(&["Artifact", "Creature", "Enchantment", "Land"]))
}

fn render_simultaneous_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated {
        return invalid("activated simultaneous source and target exile");
    }
    let [target] = ability.targets.as_slice() else {
        return invalid("one attacking creature target");
    };
    let TargetPredicate::AttackingSourceControllerCreature { excluded_keywords } =
        &target.predicate
    else {
        return invalid("attacking creature without flying target");
    };
    let Some(flying) = catalog.registries.keywords.id_for("Flying") else {
        return invalid("registered flying keyword");
    };
    if excluded_keywords.as_slice() != [flying] {
        return invalid("flying-excluded attacking creature target");
    }
    require_exile_target_and_source(resolution_program(catalog, ability)?)?;

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile ");
    output.extend(object_subject(catalog, face, false));
    output.text(" and target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_source_return_to_battlefield(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones.as_slice() != [crate::AbilityZone::Graveyard]
    {
        return invalid("graveyard-active source return ability");
    }
    let program = resolution_program(catalog, ability)?;
    let [source, controller] = program.parameters.as_slice() else {
        return invalid("source and controller return parameters");
    };
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("source-to-battlefield return program");
    };
    if source.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || inputs.as_slice() != [*source, *battlefield, *controller]
    {
        return invalid("typed source-to-battlefield return operands");
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Return this card from your graveyard to the battlefield.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_return_with_upkeep_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return invalid("one graveyard creature target");
    };
    if ability.kind != AbilityKind::Activated
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || ability.resolution_payment.is_some()
    {
        return invalid("activated single-target graveyard return");
    }
    let program = resolution_program(catalog, ability)?;
    let [parameter, controller, ability_parameter] = program.parameters.as_slice() else {
        return invalid("graveyard return target and ability parameters");
    };
    let decoder = super::decode::ProgramDecoder::new(program)?;
    let [
        action_target,
        destination,
        action_controller,
        action_ability,
        granted_ordinal,
        grant,
        exile,
        _counter,
        _counter_amount,
        counter_enabled,
    ] = decoder.unique_action(ActionKind::CounteredObjectRelocation)?
    else {
        return invalid("graveyard return action");
    };
    if action_ability != ability_parameter
        || action_target != parameter
        || action_controller != controller
        || controller.value_type != ValueType::Player
        || !decoder.resolves_region(*destination, RegionKind::Battlefield, None)
        || !decoder.boolean(*grant)?
        || !decoder.boolean(*exile)?
        || decoder.boolean(*counter_enabled)?
    {
        return invalid("graveyard return action operands");
    }
    decoder.require_validated_target(*parameter)?;
    if !ability.programs.continuous.is_empty() {
        return invalid("returned ability action owns its grant");
    }
    let ordinal = u32::try_from(decoder.integer(*granted_ordinal)?)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("returned ability ordinal"))?;
    let granted = catalog
        .abilities
        .iter()
        .find(|candidate| candidate.owner == face.id && candidate.ordinal == ordinal)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered returned ability",
        ))?;
    let nested = super::RulesTextRenderer::new(catalog, super::ReminderPolicy::None)
        .render_current(face.name, &[granted.id], &[], &[]);
    if let Some(error) = nested.errors.first() {
        return Err(error.kind.clone());
    }
    let [nested] = nested.blocks.as_slice() else {
        return invalid("one returned ability rules-text block");
    };
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Return target ");
    output.extend(returned_card_target_phrase(target)?);
    output.text(" to the battlefield. That creature gains \"");
    output.extend(nested.tokens.clone());
    output.text(".\" If the creature would leave the battlefield, exile it instead of putting it anywhere else.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn returned_card_target_phrase(
    target: &crate::TargetGroupDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let TargetPredicate::SourceControllerZoneCardsWithColors {
        zone,
        card_types,
        colors,
    } = &target.predicate
    else {
        return invalid("white or black creature card target");
    };
    if *zone != crate::AbilityZone::Graveyard || card_types.is_empty() || colors.is_empty() {
        return invalid("white or black creature card target");
    }
    let mut output = TokenBuilder::default();
    for (index, color) in colors.iter().enumerate() {
        if index != 0 {
            output.text(" or ");
        }
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
    }
    output.text(" ");
    super::fragments::append_card_type_list(&mut output, card_types, "or");
    output.text(" card from your ");
    output.token(RulesTextToken::Zone(*zone));
    Ok(output.finish())
}

fn render_source_move_then(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_ante_card(catalog, face)?;
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || !ability.resolution_objects.is_empty()
    {
        return invalid("activated source movement without targets or staging");
    }
    let program = resolution_program(catalog, ability)?;
    let [source, controller] = program.parameters.as_slice() else {
        return invalid("source and controller parameters");
    };
    let [
        Operation::ResolveRegion {
            out: ante,
            kind: RegionKind::Ante,
            owner: None,
        },
        Operation::ProposeZoneMoveThen { inputs, operations },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("conditional source-to-ante program");
    };
    if source.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || inputs.as_slice() != [*source, *ante, *controller]
        || !is_owned_ante_cleanup_then_draw(operations, *controller)
    {
        return invalid("owned ante cleanup followed by controller draw");
    }

    let mut output = TokenBuilder::default();
    append_ante_restriction(&mut output);
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Ante ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If you do, put all other cards you own from the ante into your graveyard, then draw a card.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn is_owned_ante_cleanup_then_draw(
    operations: &[Operation],
    controller: vizier_rules::Register,
) -> bool {
    let [
        Operation::ResolveRegion {
            out: ante,
            kind: RegionKind::Ante,
            owner: None,
        },
        Operation::Select {
            out: all,
            selector: SelectorKind::ObjectsInRegion,
            inputs: all_inputs,
            ..
        },
        Operation::Select {
            out: owned_cards,
            selector: SelectorKind::ObjectsInSetOwnedByPlayer,
            inputs: owned_card_inputs,
            ..
        },
        Operation::Simultaneous {
            operations: simultaneous,
            ..
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw_inputs,
        },
    ] = operations
    else {
        return false;
    };
    let [
        Operation::ForEach {
            collection,
            item,
            authority: IterationAuthority::FiniteCollection,
            operations: moves,
            ..
        },
    ] = simultaneous.as_slice()
    else {
        return false;
    };
    let [
        Operation::Query {
            out: card_owner,
            kind: QueryKind::ObjectOwner,
            inputs: card_owner_inputs,
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(graveyard_owner),
        },
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
    ] = moves.as_slice()
    else {
        return false;
    };
    all_inputs.as_slice() == [*ante]
        && owned_card_inputs.as_slice() == [*all, controller]
        && *collection == *owned_cards
        && card_owner_inputs.as_slice() == [*item]
        && *graveyard_owner == *card_owner
        && *input == *item
        && move_inputs.as_slice() == [*target, *graveyard, controller]
        && draw_inputs.as_slice() == [controller, *one]
}

fn render_life_payment_exchange(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_ante_card(catalog, face)?;
    let [target] = ability.targets.as_slice() else {
        return invalid("one exchange target");
    };
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner: TargetOwnerRelation::OpponentOfSourceController,
        nontoken: true,
        attacking: None,
        exclude_source: false,
        comparisons,
        ..
    } = &target.predicate
    else {
        return invalid("opponent-owned nontoken permanent target");
    };
    let Some(payment) = &ability.resolution_payment else {
        return invalid("resolution life payment");
    };
    let ResolutionPaymentCost::Life { amount } = payment.cost else {
        return invalid("fixed life payment");
    };
    if ability.kind != AbilityKind::Activated
        || ability.resolution_objects
            != [
                ResolutionObjectDefinition::Source,
                ResolutionObjectDefinition::TargetGroup(1),
            ]
        || !required_types.is_empty()
        || !required_subtypes.is_empty()
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || *controller != crate::TargetControllerRelation::Any
        || !comparisons.is_empty()
        || target.minimum != 1
        || target.maximum != 1
        || payment.payer != (TriggerPlayer::TargetOwner { target_group: 1 })
        || payment.effect_on != ResolutionPaymentOutcome::Paid
    {
        return invalid("typed life-payment ownership-exchange contract");
    }
    let primary = resolution_program(catalog, ability)?;
    let preparation = payment
        .preparation_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "payment preparation program",
        ))?;
    let alternate = payment
        .alternate_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "declined payment program",
        ))?;
    require_exile_target_and_source(preparation)?;
    require_move_first_resolution_object_to_owner_graveyard(primary)?;
    require_exchange_resolution_object_owners(alternate)?;

    let mut output = TokenBuilder::default();
    append_ante_restriction(&mut output);
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile ");
    output.extend(object_subject(catalog, face, false));
    output.text(" and target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(". That player may pay ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(amount)),
        style: NumberStyle::Digits,
    }));
    output.text(" life. If they do, put this card into its owner's graveyard. Otherwise, that player owns this card and you own the other exiled card.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn require_exile_target_and_source(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [target, source, controller] = program.parameters.as_slice() else {
        return invalid("target, source, and controller preparation parameters");
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ResolveRegion {
            out: target_exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ResolveRegion {
            out: source_exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::Simultaneous { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return invalid("simultaneous target and source exile preparation");
    };
    let [
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: target_move,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: source_move,
        },
    ] = operations.as_slice()
    else {
        return invalid("two preparation zone moves");
    };
    if target.value_type == ValueType::Target
        && source.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && *validated == *target
        && target_move.as_slice() == [*target, *target_exile, *controller]
        && source_move.as_slice() == [*source, *source_exile, *controller]
    {
        Ok(())
    } else {
        invalid("typed preparation zone-move operands")
    }
}

fn require_move_first_resolution_object_to_owner_graveyard(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [source, _target, controller] = program.parameters.as_slice() else {
        return invalid("captured source, target, and controller parameters");
    };
    let (arrival, operations) = object_stage(program);
    let [
        Operation::Query {
            out: current,
            kind,
            inputs: current_inputs,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::ObjectOwner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(graveyard_owner),
        },
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return invalid("paid source-to-owner-graveyard program");
    };
    if stage_input(arrival, *source, *kind, current_inputs)
        && owner_inputs.as_slice() == [*current]
        && *graveyard_owner == *owner
        && *input == *current
        && move_inputs.as_slice() == [*target, *graveyard, *controller]
    {
        Ok(())
    } else {
        invalid("paid source movement operands")
    }
}

fn require_exchange_resolution_object_owners(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [source, other, controller] = program.parameters.as_slice() else {
        return invalid("captured exchange objects and controller parameters");
    };
    let changes = conditional_exile_owner_changes(program);
    if !matches!(program.operations.last(), Some(Operation::Return)) || changes.len() != 2 {
        return invalid("two exile-gated declined ownership changes");
    }
    let source_target = current_object_outputs(program, *source)
        .find_map(|current| target_output(program, current))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source resolution object target conversion",
        ))?;
    let other_currents = current_object_outputs(program, *other).collect::<Vec<_>>();
    let other_target = other_currents
        .iter()
        .find_map(|current| target_output(program, *current))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "other resolution object target conversion",
        ))?;
    let other_owner = other_currents
        .iter()
        .find_map(|current| object_owner_output(program, *current))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "other resolution object owner query",
        ))?;
    if changes[0] == (source_target, other_owner) && changes[1] == (other_target, *controller) {
        Ok(())
    } else {
        invalid("declined ownership-exchange operands")
    }
}

fn conditional_exile_owner_changes(
    program: &vizier_rules::Program,
) -> Vec<(vizier_rules::Register, vizier_rules::Register)> {
    program
        .operations
        .iter()
        .filter_map(|operation| {
            let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = operation
            else {
                return None;
            };
            let [
                Operation::ApplyAction {
                    kind: ActionKind::ChangeObjectOwner,
                    inputs,
                    ..
                },
            ] = then_operations.as_slice()
            else {
                return None;
            };
            let [target, owner] = inputs.as_slice() else {
                return None;
            };
            if !else_operations.is_empty() {
                return None;
            }
            let in_exile = program.operations.iter().any(|candidate| {
                let Operation::Query {
                    out,
                    kind: QueryKind::ObjectInRegion,
                    inputs,
                } = candidate
                else {
                    return false;
                };
                if out != condition {
                    return false;
                }
                let [object, region] = inputs.as_slice() else {
                    return false;
                };
                let target_matches = program.operations.iter().any(|conversion| {
                    matches!(conversion, Operation::AsTarget { out, input }
                        if out == target && input == object)
                });
                let region_is_exile = program.operations.iter().any(|resolution| {
                    matches!(resolution, Operation::ResolveRegion {
                        out,
                        kind: RegionKind::Exile,
                        owner: None,
                    } if out == region)
                });
                target_matches && region_is_exile
            });
            in_exile.then_some((*target, *owner))
        })
        .collect()
}

// Earlier catalogs follow the physical card. New programs bind the
// successor of the selected departure to the preparation's exile region.
fn object_stage(program: &vizier_rules::Program) -> (Option<vizier_rules::Register>, &[Operation]) {
    if let [
        Operation::ResolveRegion {
            out,
            kind: RegionKind::Exile,
            owner: None,
        },
        rest @ ..,
    ] = program.operations.as_slice()
    {
        (Some(*out), rest)
    } else {
        (None, &program.operations)
    }
}

fn stage_input(
    arrival: Option<vizier_rules::Register>,
    original: vizier_rules::Register,
    kind: QueryKind,
    inputs: &[vizier_rules::Register],
) -> bool {
    if let Some(region) = arrival {
        kind == QueryKind::ImmediateSuccessorInRegion && inputs == [original, region]
    } else {
        kind == QueryKind::CurrentObject && inputs == [original]
    }
}

fn current_object_outputs(
    program: &vizier_rules::Program,
    input: vizier_rules::Register,
) -> impl Iterator<Item = vizier_rules::Register> + '_ {
    let (arrival, operations) = object_stage(program);
    operations
        .iter()
        .filter_map(move |operation| match operation {
            Operation::Query { out, kind, inputs }
                if stage_input(arrival, input, *kind, inputs) =>
            {
                Some(*out)
            }
            _ => None,
        })
}

fn target_output(
    program: &vizier_rules::Program,
    input: vizier_rules::Register,
) -> Option<vizier_rules::Register> {
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::AsTarget { out, input: actual } if *actual == input => Some(*out),
            _ => None,
        })
}

fn object_owner_output(
    program: &vizier_rules::Program,
    input: vizier_rules::Register,
) -> Option<vizier_rules::Register> {
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Query {
                out,
                kind: QueryKind::ObjectOwner,
                inputs,
            } if inputs.as_slice() == [input] => Some(*out),
            _ => None,
        })
}

pub(super) fn require_ante_card(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Result<(), RulesTextErrorKind> {
    let crate::AbilityOwner::Face(id) = face.id else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "ante deck restriction",
        ));
    };
    catalog
        .face(id)
        .and_then(|face| catalog.card(face.card))
        .is_some_and(|card| {
            card.deck_restrictions
                .contains(&CardDeckRestriction::RequiresAnte)
        })
        .then_some(())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "ante deck restriction",
        ))
}

pub(super) fn append_ante_restriction(output: &mut TokenBuilder) {
    output.text("Remove this card from your deck before playing if you're not playing for ante.\n");
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution movement program",
        ))
}

fn invalid<T>(shape: &'static str) -> Result<T, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(shape))
}
