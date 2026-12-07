//! Render typed Food creation contracts from their artifact token definition.

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, ActivationSourceDisposition, DefinitionCatalog,
    ManaCostExpr, ManaSymbol, NumberExpr, TargetPredicate, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProposalKind};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::misc_render::resolution_program;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::token::{RulesTextBlock, RulesTextBlockSource};

pub(super) fn render_entry_or_death_group(
    catalog: &DefinitionCatalog,
    ability_ids: &[crate::AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [first_id, second_id] = ability_ids else {
        return Ok(None);
    };
    let first = catalog
        .ability(*first_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let second = catalog
        .ability(*second_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if super::artifact_animation_render::mechanic_name(catalog, first)
        != Some("object.create_food_trigger")
        || super::artifact_animation_render::mechanic_name(catalog, second)
            != Some("object.create_food_trigger")
    {
        return Ok(None);
    }
    for ability in [first, second] {
        food_token(catalog, ability)?;
        if ProgramDecoder::new(resolution_program(catalog, ability)?)?.create_token_count()?
            != crate::ResolutionNumberExpression::Constant(1)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape("one Food creation"));
        }
    }
    let first_trigger = first
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Food trigger"))?;
    let second_trigger = second
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Food trigger"))?;
    let ending = match (
        first_trigger.from_zone,
        first_trigger.to_zone,
        second_trigger.from_zone,
        second_trigger.to_zone,
    ) {
        (
            None,
            Some(AbilityZone::Battlefield),
            Some(AbilityZone::Battlefield),
            Some(AbilityZone::Graveyard),
        ) => "dies",
        (None, Some(AbilityZone::Battlefield), Some(AbilityZone::Battlefield), None) => {
            "leaves the battlefield"
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "Food entry and departure pair",
            ));
        }
    };
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens: vec![RulesTextToken::Text(format!(
            "When this creature enters or {ending}, {CREATE}"
        ))],
    }))
}

pub(super) fn food_token<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a crate::TokenDefinition, RulesTextErrorKind> {
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Food token definition",
        ));
    };
    let token = catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered Food token",
        ))?;
    let artifact = catalog
        .registries
        .card_types
        .id_for("Artifact")
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Artifact type"))?;
    let food = catalog
        .registries
        .subtypes
        .id_for("Food")
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Food subtype"))?;
    if token.type_line.card_types != [artifact]
        || token.type_line.subtypes != [food]
        || token.colors.bits() != 0
        || token.power.is_some()
        || token.toughness.is_some()
        || token.abilities.len() != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Food artifact with one ability",
        ));
    }
    let token_ability =
        catalog
            .ability(token.abilities[0])
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "Food token activation",
            ))?;
    let activation =
        token_ability
            .activation
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "activated Food ability",
            ))?;
    let mana = activation.mana_cost.and_then(|id| catalog.cost(id));
    if mana
        != Some(&ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(2)],
        })
        || !activation.taps_source
        || activation.source_disposition != ActivationSourceDisposition::Sacrifice
        || !token_ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Food payment and sacrifice",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, token_ability)?)?;
    let [player, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("Food life gain"));
    };
    decoder.require_player_parameter(*player)?;
    if decoder.number(*amount)? != NumberExpr::Constant(3) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Food gains three life",
        ));
    }
    Ok(token)
}

const CREATE: &str = "create a Food token. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")";

pub(super) fn creation_tokens(
    count: i64,
    capitalized: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if count <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive Food token count",
        ));
    }
    let mut output = TokenBuilder::default();
    if count == 1 {
        output.text(if capitalized { "Create a Food token. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")" } else { CREATE });
    } else {
        output.text(if capitalized { "Create " } else { "create " });
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(count),
            style: NumberStyle::Word,
        }));
        output.text(" Food tokens. (They're artifacts with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")");
    }
    Ok(output.finish())
}

fn constant_count(count: &crate::ResolutionNumberExpression) -> Result<i64, RulesTextErrorKind> {
    match count {
        crate::ResolutionNumberExpression::Constant(value) => Ok(*value),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed Food token count",
        )),
    }
}

pub(super) fn render_spell(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    food_token(catalog, ability)?;
    if ability.trigger.is_some() || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Food creation spell",
        ));
    }
    let count = constant_count(
        &ProgramDecoder::new(resolution_program(catalog, ability)?)?.create_token_count()?,
    )?;
    creation_tokens(count, true)
}

pub(super) fn render_creation(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let tokens = render_spell(catalog, face, ability)?;
    let Some(activation) = &ability.activation else {
        return Ok(tokens);
    };
    let mut rendered = super::fragments::ability_activation_prefix(catalog, face, ability)?;
    rendered.extend(tokens);
    rendered.extend(super::fragments::activation_suffix(
        catalog, face, activation,
    ));
    Ok(rendered)
}

pub(super) fn render_destroy_then_create(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    food_token(catalog, ability)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Creature type"))?;
    if !matches!(ability.targets.as_slice(), [target] if target.predicate == TargetPredicate::PermanentTypes(vec![creature]))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one creature target",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let destroy_index = program.operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                ..
            }
        )
    });
    let create_index = program.operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )
    });
    if !matches!((destroy_index, create_index), (Some(destroy), Some(create)) if destroy < create) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy followed by Food creation",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    let Operation::ProposeEvent { inputs, .. } =
        &program.operations[create_index.expect("checked above")]
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("Food proposal"));
    };
    let [_, _, count_register] = inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Food creation quantity",
        ));
    };
    let NumberExpr::Constant(count) = decoder.number(*count_register)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed Food creation quantity",
        ));
    };
    let mut tokens = vec![RulesTextToken::Text("Destroy target creature. ".to_owned())];
    tokens.extend(creation_tokens(count, true)?);
    Ok(tokens)
}

/// Render only the ordered, target-validated destruction followed by a fixed token creation.
pub(super) fn render_destroy_then_create_creature_token(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("destroy then create creature token");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token_id).ok_or_else(invalid)?;
    let program = resolution_program(catalog, ability)?;
    let [target_reg, definition, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || target.maximum_source_counter.is_some()
    {
        return Err(invalid());
    }
    let operations = match (
        ability.kind,
        program.kind,
        program.captures.as_slice(),
        program.operations.as_slice(),
    ) {
        (crate::AbilityKind::Spell, vizier_rules::ProgramKind::Resolution, [], operations) => {
            operations
        }
        (
            crate::AbilityKind::Triggered,
            vizier_rules::ProgramKind::TriggerResolution,
            [
                vizier_rules::CaptureSpec {
                    tag,
                    kind: vizier_rules::CaptureKind::ControllerAtCreation,
                    value_type: vizier_rules::ValueType::Player,
                },
            ],
            [Operation::Capture { capture_tag, value }, rest @ ..],
        ) if tag == capture_tag && value == controller => rest,
        _ => return Err(invalid()),
    };
    let [
        Operation::ValidateTarget {
            target: checked,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstInt {
            out: quantity,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: create_inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    if *checked != *target_reg
        || destroy_inputs.as_slice() != [*target_reg, *regeneration]
        || create_inputs.as_slice() != [*definition, *controller, *quantity]
        || *count <= 0
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Destroy target ");
    output.extend(super::fragments::target_phrase(catalog, target)?);
    output.text(". ");
    super::misc_render::append_token_creation(
        &mut output,
        catalog,
        face,
        super::misc_render::TokenQuantity::Fixed(*count),
        token,
        true,
        true,
    )?;
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    food_token(catalog, ability)?;
    let count = constant_count(
        &ProgramDecoder::new(resolution_program(catalog, ability)?)?.create_token_count()?,
    )?;
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "Food source trigger",
        ))?;
    if matches!(
        trigger.event,
        TriggerEventKind::AttackersDeclared | TriggerEventKind::Damage
    ) {
        let mut output = TokenBuilder::default();
        if trigger.event == TriggerEventKind::Damage {
            super::misc_render::append_combat_damage_token_prefix(
                &mut output,
                catalog,
                face,
                trigger,
            )?;
        } else {
            super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
        }
        output.text(", ");
        output.extend(creation_tokens(count, false)?);
        return Ok(output.finish());
    }
    if trigger.event != TriggerEventKind::ZoneChange || trigger.subject != TriggerSubject::Source {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Food source zone change",
        ));
    }
    let prefix = match (trigger.from_zone, trigger.to_zone) {
        (None, Some(AbilityZone::Battlefield)) => "When this creature enters, ",
        (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => {
            "When this creature dies, "
        }
        (Some(AbilityZone::Battlefield), None) => {
            let mut output = TokenBuilder::default();
            if super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )? != super::trigger_render::SimpleTriggerContext::SourceLeaves
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "Food source departure",
                ));
            }
            output.text(", ");
            output.extend(creation_tokens(count, false)?);
            return Ok(output.finish());
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "Food entry or death trigger",
            ));
        }
    };
    let mut tokens = vec![RulesTextToken::Text(prefix.to_owned())];
    tokens.extend(creation_tokens(count, false)?);
    Ok(tokens)
}
