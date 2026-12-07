//! Decode bounded optional graveyard returns without consulting Oracle text.
use super::fragments::{TokenBuilder, target_zone_card_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("source entry optional bounded return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if !matches!(
        target.predicate,
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone: AbilityZone::Graveyard,
            ..
        }
    ) || target.minimum != 1
        || target.maximum != 1
        || ability.activation.is_some()
    {
        return Err(invalid());
    }
    super::optional_target_move_decode::validate(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if !matches!(
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger
        )?,
        super::trigger_render::SimpleTriggerContext::SourceEnters
    ) {
        return Err(invalid());
    }
    output.text(", you may return target ");
    output.extend(target_zone_card_phrase(catalog, target, "from")?);
    output.text(" to your hand.");
    Ok(output.finish())
}

pub(super) fn render_discard_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use vizier_rules::{
        ActionKind, CaptureKind, CaptureSpec, DecisionKind, Operation, ProgramKind, ProposalKind,
        SelectorKind, ValueType,
    };
    let invalid = || {
        RulesTextErrorKind::InvalidProgramShape("source graveyard optional hand discard and draw")
    };
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Capture {
            capture_tag: 0,
            value: captured,
        },
        Operation::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            inputs: empty,
            maximum: 2,
        },
        Operation::Choose {
            out: answer,
            player: chooser,
            options: selected,
            kind: DecisionKind::Boolean,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::If {
            condition,
            then_operations: body,
            else_operations: decline,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::DiscardHand,
            inputs: discarded,
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: number,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: drawn,
        },
    ] = body.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || player.value_type != ValueType::Player
        || captured != player
        || chooser != player
        || selected != options
        || condition != answer
        || !empty.is_empty()
        || !decline.is_empty()
        || discarded.as_slice() != [*player]
        || drawn.as_slice() != [*player, *number]
        || program.captures
            != [CaptureSpec {
                tag: 0,
                kind: CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }]
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count)
        || trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.from_zone != Some(AbilityZone::Graveyard)
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition
            != Some(crate::TriggerObservationCondition::FromSourceControllersZone)
        || !ability.targets.is_empty()
        || ability.activation.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    output.text(" enters from your graveyard, you may discard your hand. If you do, draw ");
    if *count == 1 {
        output.text("a card.");
    } else {
        output.token(RulesTextToken::Number(super::token::NumberToken {
            expression: crate::NumberExpr::Constant(*count),
            style: super::token::NumberStyle::Word,
        }));
        output.text(" cards.");
    }
    Ok(output.finish())
}

pub(crate) mod spell_return {
    //! Canonical decoding of optional subtype-union cast reanimation.
    use crate::rules_text::fragments::{TokenBuilder, target_zone_card_phrase};
    use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
    use crate::{
        AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
        TriggerControllerScope, TriggerEventKind, TriggerSubject,
    };
    use vizier_rules::{ActionKind, Operation, ProgramKind, RegionKind, ValueType};
    pub(crate) fn render(
        catalog: &DefinitionCatalog,
        _face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("optional cast reanimation");
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        let program = catalog
            .program(ability.programs.resolution.ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        let [subject, controller] = program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayMoveObject,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if program.kind != ProgramKind::TriggerResolution
            || subject.value_type != ValueType::Target
            || controller.value_type != ValueType::Player
            || validated != subject
            || inputs.as_slice() != [*controller, *subject, *region, *controller]
            || !program.captures.is_empty()
            || trigger.event != TriggerEventKind::SpellCast
            || trigger.subject != TriggerSubject::Source
            || trigger.controller_scope != TriggerControllerScope::SourceController
            || !trigger.additional_events.is_empty()
            || trigger.intervening_condition.is_some()
            || trigger.observation_condition.is_some()
            || ability.resolution_payment.is_some()
            || ability.resolution_sacrifice.is_some()
            || ability.activation.is_some()
            || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
            || target.minimum != 1
            || target.maximum != 1
            || !matches!(
                target.predicate,
                TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
                    zone: AbilityZone::Graveyard,
                    ..
                }
            )
        {
            return Err(invalid());
        }
        let mut output = TokenBuilder::default();
        output.text("When you cast this spell, you may return target ");
        output.extend(target_zone_card_phrase(catalog, target, "from")?);
        output.text(" to the battlefield.");
        Ok(output.finish())
    }
}

pub(crate) mod pump_set {
    //! Decode the source entry trigger around the ordinary locked object-set effect.
    use crate::rules_text::fragments::TokenBuilder;
    use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
    use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

    pub(crate) fn render(
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "entry pump trigger",
            ))?;
        let mut output = TokenBuilder::default();
        let context = crate::rules_text::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        if !matches!(
            context,
            crate::rules_text::trigger_render::SimpleTriggerContext::SourceEnters
        ) || ability.activation.is_some()
            || !ability.targets.is_empty()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape("source entry pump"));
        }
        output.text(", ");
        let mut effect =
            crate::rules_text::action_render::render_object_set_pump(catalog, face, ability)?;
        if let Some(RulesTextToken::Text(text)) = effect.first_mut()
            && let Some(first) = text.get_mut(..1)
        {
            first.make_ascii_lowercase();
        }
        output.extend(effect);
        Ok(output.finish())
    }

    pub(crate) fn render_keyword_pair(
        catalog: &DefinitionCatalog,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid = || {
            RulesTextErrorKind::InvalidProgramShape(
                "two keywords on the same controlled creature set",
            )
        };
        if ability.programs.continuous.len() != 2 {
            return Err(invalid());
        }
        let decoder = crate::rules_text::decode::ProgramDecoder::new(
            crate::rules_text::misc_render::resolution_program(catalog, ability)?,
        )?;
        let pumps = decoder.object_set_pumps(0, 1, 2, false, false)?;
        let [first, second] = pumps.as_slice() else {
            return Err(invalid());
        };
        let mut output = TokenBuilder::default();
        output.text("Creatures you control gain ");
        for (index, pump) in [first, second].into_iter().enumerate() {
            let (power, toughness, role, controlled, color, keyword, subtype, shared_type) = pump;
            if *power != crate::NumberExpr::Constant(0)
                || *toughness != crate::NumberExpr::Constant(0)
                || *role != crate::rules_text::decode_numeric::CombatRoleFilter::All
                || *controlled != crate::rules_text::decode_numeric::ObjectSetControllerFilter::You
                || color.is_some()
                || subtype.is_some()
                || *shared_type
            {
                return Err(invalid());
            }
            if index != 0 {
                output.text(" and ");
            }
            output.token(RulesTextToken::Keyword(
                crate::rules_text::modal_render::keyword_id(catalog, keyword.ok_or_else(invalid)?)?,
                crate::rules_text::token::TermCase::Lowercase,
            ));
        }
        output.text(" until end of turn.");
        Ok(output.finish())
    }
}

pub(crate) mod attack_tokens {
    //! Source attacks with tokens entering attacking, decoded from typed proposals.
    use crate::rules_text::fragments::{TokenBuilder, source_subject};
    use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
    use crate::{
        AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerControllerScope,
        TriggerEventKind, TriggerSubject,
    };
    use vizier_rules::{Operation, ProposalKind, ValueType};
    pub(crate) fn render(
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("source attack tapped attacking tokens");
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if trigger.event != TriggerEventKind::AttackersDeclared
            || trigger.subject != TriggerSubject::Source
            || trigger.controller_scope != TriggerControllerScope::SourceController
            || !trigger.additional_events.is_empty()
            || trigger.condition_program.is_some()
            || trigger.intervening_condition.is_some()
            || trigger.from_zone.is_some()
            || trigger.to_zone.is_some()
            || trigger.object_filter.is_some()
            || trigger.exclude_source
            || !trigger.captures.is_empty()
            || trigger.observation_condition.is_some()
            || ability.resolution_payment.is_some()
            || ability.resolution_sacrifice.is_some()
            || ability.resolution_object_choice.is_some()
            || !ability.targets.is_empty()
        {
            return Err(invalid());
        }
        let program = catalog
            .program(ability.programs.resolution.ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        let [definition, controller] = program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ConstInt {
                out: count_register,
                value: count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if definition.value_type != ValueType::Definition
            || controller.value_type != ValueType::Player
            || tapped.value_type != ValueType::Bool
            || count_register.value_type != ValueType::Int
            || *count < 1
            || inputs.as_slice() != [*definition, *controller, *count_register, *tapped, *tapped]
        {
            return Err(invalid());
        }
        let [token] = ability.token_definitions.as_slice() else {
            return Err(invalid());
        };
        let token = catalog.token(*token).ok_or_else(invalid)?;
        let mut output = TokenBuilder::default();
        output.text("Whenever ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" attacks, ");
        crate::rules_text::misc_render::append_token_creation(
            &mut output,
            catalog,
            face,
            crate::rules_text::misc_render::TokenQuantity::Fixed(*count),
            token,
            false,
            false,
        )?;
        output.text(" that are tapped and attacking.");
        Ok(output.finish())
    }
}
