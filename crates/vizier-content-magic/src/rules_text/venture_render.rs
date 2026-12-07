//! Venture rules text is decoded from the typed action and trigger contract.

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, source_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("typed venture action");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [
        Operation::ApplyAction {
            kind: ActionKind::VentureIntoDungeon,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [player] = inputs.as_slice() else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || program.parameters.as_slice() != [*player]
        || !program.captures.is_empty()
        || !ability.targets.is_empty()
        || ability.mode_choice.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    let lowercase = match ability.kind {
        AbilityKind::Spell if program.kind == ProgramKind::Resolution => false,
        AbilityKind::Activated if program.kind == ProgramKind::Resolution => {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            false
        }
        AbilityKind::Triggered if program.kind == ProgramKind::TriggerResolution => {
            append_trigger(&mut output, catalog, face, ability)?;
            true
        }
        AbilityKind::Spell
        | AbilityKind::Activated
        | AbilityKind::Triggered
        | AbilityKind::Static => return Err(invalid()),
    };
    output.text(if lowercase {
        "venture into the dungeon."
    } else {
        "Venture into the dungeon."
    });
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn append_trigger(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("venture trigger contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
    {
        return Err(invalid());
    }
    let (lead, tail) = match (
        trigger.event,
        trigger.subject,
        trigger.from_zone,
        trigger.to_zone,
    ) {
        (
            TriggerEventKind::ZoneChange,
            TriggerSubject::Source,
            None,
            Some(AbilityZone::Battlefield),
        ) => ("When ", " enters, "),
        (
            TriggerEventKind::ZoneChange,
            TriggerSubject::Source,
            Some(AbilityZone::Battlefield),
            Some(AbilityZone::Graveyard),
        ) => ("When ", " dies, "),
        (TriggerEventKind::AttackersDeclared, TriggerSubject::Source, None, None) => {
            ("Whenever ", " attacks, ")
        }
        (TriggerEventKind::Damage, TriggerSubject::DamageRecipientSource, None, None) => {
            ("Whenever ", " is dealt damage, ")
        }
        _ => return Err(invalid()),
    };
    output.text(lead);
    output.extend(source_subject(catalog, face, ability, false));
    output.text(tail);
    Ok(())
}

pub(in crate::rules_text) mod exile_play_render {
    //! Render the bounded exile/play action from typed operands.
    use crate::rules_text::{
        fragments::TokenBuilder,
        token::{RulesTextErrorKind, RulesTextToken},
    };
    use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
    use vizier_rules::{
        ActionKind, DurationKind, Operation, Program, TopExilePlay, top_exile_play,
    };

    pub(in crate::rules_text) fn render_timed(
        output: &mut TokenBuilder,
        program: &Program,
        ability: &AbilityDefinition,
    ) -> Result<(), RulesTextErrorKind> {
        if !ability.targets.is_empty() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "untargeted exile play permission",
            ));
        }
        let (count, duration) = match top_exile_play(program) {
            Some(TopExilePlay::Timed { count, duration }) => (count, duration),
            Some(TopExilePlay::FreerunningTimed { ordinary_count, .. }) => {
                output.text("Exile the top ");
                if ordinary_count == 1 {
                    output.text("card");
                } else {
                    output.token(crate::rules_text::misc_render::number(
                        crate::NumberExpr::Constant(i64::from(ordinary_count)),
                        crate::rules_text::token::NumberStyle::Word,
                    ));
                    output.text(" cards");
                }
                output.text(
                    " of your library. If this spell's freerunning cost was paid, exile the top ",
                );
                output.token(crate::rules_text::misc_render::number(
                    crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                    crate::rules_text::token::NumberStyle::Digits,
                ));
                output.text(" cards of your library instead. You may play the exiled cards until the end of your next turn.");
                return Ok(());
            }
            Some(TopExilePlay::DuringResolution { .. }) | None => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "bounded timed exile play permission",
                ));
            }
        };
        let term = match duration {
            DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Upkeep,
            } => "Until the beginning of your next upkeep, you may play ",
            DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Cleanup,
            } => "Until the end of your next turn, you may play ",
            DurationKind::UntilEndOfTurn => "Until end of turn, you may play ",
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "timed exile permission duration",
                ));
            }
        };
        if count == 1 {
            output.text("Exile the top card of your library. ");
            output.text(term);
            output.text("that card.");
        } else {
            output.text("Exile the top ");
            output.token(crate::rules_text::misc_render::number(
                crate::NumberExpr::Constant(i64::from(count)),
                crate::rules_text::token::NumberStyle::Word,
            ));
            output.text(" cards of your library. ");
            output.text(term);
            output.text("those cards.");
        }
        Ok(())
    }

    pub(in crate::rules_text) fn render(
        catalog: &DefinitionCatalog,
        _: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let program = crate::rules_text::misc_render::resolution_program(catalog, ability)?;
        if let Some(TopExilePlay::DuringResolution { count }) = top_exile_play(program)
            && ability.targets.is_empty()
        {
            return text(i64::from(count));
        }
        Err(RulesTextErrorKind::InvalidProgramShape(
            "bounded exile play during resolution",
        ))
    }

    fn text(value: i64) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&value) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded exile count",
            ));
        }
        let mut output = TokenBuilder::default();
        if value == 1 {
            output.text("Exile the top card of your library. You may play it.");
        } else {
            output.text("Exile the top ");
            output.token(crate::rules_text::misc_render::number(
                crate::NumberExpr::Constant(value),
                crate::rules_text::token::NumberStyle::Word,
            ));
            output.text(" cards of your library. You may play them.");
        }
        Ok(output.finish())
    }

    pub(in crate::rules_text) fn render_draw_cast(
        catalog: &DefinitionCatalog,
        _: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("draw reveal optional casting");
        let program = crate::rules_text::misc_render::resolution_program(catalog, ability)?;
        let [player] = program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ConstInt { out: count, value },
            Operation::ConstInt {
                out: choice,
                value: disposition,
            },
            Operation::ApplyAction {
                kind: ActionKind::RevealedDraw,
                inputs,
                continuation_slot: Some(0),
                item_bound,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if inputs.as_slice() != [*player, *count, *choice]
            || *disposition
                != vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost.operand()
            || *value != i64::from(*item_bound)
            || !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(item_bound)
            || !ability.targets.is_empty()
        {
            return Err(invalid());
        }
        let mut output = TokenBuilder::default();
        if *value == 1 {
            output.text("Draw a card and reveal it. You may cast it without paying its mana cost.");
        } else {
            output.text("Draw ");
            output.token(crate::rules_text::misc_render::number(
                crate::NumberExpr::Constant(*value),
                crate::rules_text::token::NumberStyle::Word,
            ));
            output.text(
                " cards and reveal them. You may cast one of them without paying its mana cost.",
            );
        }
        Ok(output.finish())
    }
}

pub(in crate::rules_text) mod group_life_loss_render {
    //! Decode player iteration and its optional controller gain from the typed program.
    use crate::rules_text::fragments::TokenBuilder;
    use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
    use crate::rules_text::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
    use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
    use vizier_rules::{Operation, ProposalKind, QueryKind, SelectorKind};

    pub(in crate::rules_text) fn render(
        catalog: &DefinitionCatalog,
        _: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let mut output = TokenBuilder::default();
        append_group_loss(catalog, ability, &mut output, "Each")?;
        Ok(output.finish())
    }

    pub(in crate::rules_text) fn render_source_entry(
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        render_trigger(catalog, face, ability, SimpleTriggerContext::SourceEnters)
    }

    pub(in crate::rules_text) fn render_controller_upkeep(
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        render_trigger(
            catalog,
            face,
            ability,
            SimpleTriggerContext::ControllerUpkeep,
        )
    }

    fn render_trigger(
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
        context: SimpleTriggerContext,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid = RulesTextErrorKind::InvalidProgramShape("group life-loss trigger");
        let trigger = ability.trigger.as_deref().ok_or(invalid.clone())?;
        let mut output = TokenBuilder::default();
        if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)? != context {
            return Err(invalid);
        }
        output.text(", ");
        append_group_loss(catalog, ability, &mut output, "each")?;
        Ok(output.finish())
    }

    fn append_group_loss(
        catalog: &DefinitionCatalog,
        ability: &AbilityDefinition,
        output: &mut TokenBuilder,
        each: &str,
    ) -> Result<(), RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("bounded player life-loss sequence");
        if !ability.targets.is_empty() {
            return Err(invalid());
        }
        let program = crate::rules_text::misc_render::resolution_program(catalog, ability)?;
        let [controller] = program.parameters.as_slice() else {
            return Err(invalid());
        };
        let (subject, loss, tail) =
            decode_group_loss_prefix(&program.operations, Some(*controller))?;
        output.text(format!("{each} {subject} loses {loss} life"));
        match tail {
            [Operation::Return] => output.text("."),
            [
                Operation::ConstInt { out, value },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*controller, *out]
                && (0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
            {
                output.text(format!(" and you gain {value} life."));
            }
            [
                Operation::ConstInt { out, value },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*controller, *out]
                && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
            {
                output.text(". You draw ");
                super::super::zone_render::append_card_count(output, *value);
                output.text(".");
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }

    pub(in crate::rules_text) fn decode_group_loss_prefix(
        instructions: &[Operation],
        controller: Option<vizier_rules::Register>,
    ) -> Result<(&'static str, i64, &[Operation]), RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("bounded player life-loss sequence");
        let [
            Operation::ConstInt { out: loss, value },
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs,
                maximum,
            },
            Operation::ForEach {
                collection,
                item,
                operations,
                maximum: iteration_bound,
                ..
            },
            tail @ ..,
        ] = instructions
        else {
            return Err(invalid());
        };
        if !inputs.is_empty()
            || players != collection
            || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
            || maximum != iteration_bound
            || !(-i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)..=0).contains(value)
        {
            return Err(invalid());
        }
        let (subject, changes) = match operations.as_slice() {
            [Operation::ProposeEvent { .. }] => ("player", operations.as_slice()),
            [
                Operation::Query {
                    out: opponent,
                    kind: QueryKind::PlayersAreOpponents,
                    inputs,
                },
                Operation::If {
                    condition,
                    then_operations,
                    else_operations,
                },
            ] if controller.is_some_and(|controller| inputs.as_slice() == [controller, *item])
                && condition == opponent
                && else_operations.is_empty() =>
            {
                ("opponent", then_operations.as_slice())
            }
            _ => return Err(invalid()),
        };
        if !matches!(changes, [Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs }] if inputs.as_slice() == [*item, *loss])
        {
            return Err(invalid());
        }
        Ok((subject, value.checked_neg().ok_or_else(invalid)?, tail))
    }
}

pub(in crate::rules_text) mod target_rule_render {
    //! Targeted restrictions read the existing captured-rule action and its duration.
    use crate::rules_text::decode::ProgramDecoder;
    use crate::rules_text::fragments::{TokenBuilder, target_phrase};
    use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
    use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
    use vizier_rules::{ActionKind, CapturedRuleKind, Operation};

    pub(in crate::rules_text) fn render(
        catalog: &DefinitionCatalog,
        _: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("targeted attack restriction");
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        let program = crate::rules_text::misc_render::resolution_program(catalog, ability)?;
        let decoder = ProgramDecoder::new(program)?;
        let [rule, subject, duration] = decoder.unique_action(ActionKind::CreateRuleEffect)? else {
            return Err(invalid());
        };
        if !program.parameters.contains(subject) || !program.operations.iter().any(|operation| matches!(operation, Operation::ConstCapturedRule { out, value: CapturedRuleKind::CantAttack } if out == rule)) { return Err(invalid()); }
        let mut output = TokenBuilder::default();
        output.text("Target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(" can't attack ");
        crate::rules_text::decode::append_duration_words(
            &mut output,
            &decoder.duration(*duration)?,
            false,
        )?;
        output.text(".");
        Ok(output.finish())
    }
}

pub(in crate::rules_text) mod unless_resource_render {
    //! Render resource payment from its bounded typed action sequence.
    use crate::rules_text::{
        fragments::TokenBuilder,
        token::{RulesTextErrorKind, RulesTextToken},
    };
    use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
    use vizier_rules::{ActionKind, Operation, ResourcePaymentKind as Kind, SelectorKind};
    pub(in crate::rules_text) fn render(
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("resource payment sequence");
        if !ability.targets.is_empty() {
            return Err(invalid());
        }
        let program = crate::rules_text::misc_render::resolution_program(catalog, ability)?;
        let [controller] = program.parameters.as_slice() else {
            return Err(invalid());
        };
        let mut remaining = program.operations.as_slice();
        let mut decoded = Vec::new();
        while let [
            Operation::ConstInt {
                out: resource,
                value: tag,
            },
            Operation::ConstInt {
                out: loss,
                value: amount,
            },
            Operation::ConstBool {
                out: optional,
                value: may,
            },
            tail @ ..,
        ] = remaining
        {
            let kind = u8::try_from(*tag)
                .ok()
                .and_then(Kind::from_tag)
                .ok_or_else(invalid)?;
            let (player, action, each, opponent, next) = match tail {
                [Operation::ApplyAction { .. }, next @ ..] => {
                    (*controller, &tail[0], false, false, next)
                }
                [
                    Operation::Select {
                        out: players,
                        selector: SelectorKind::PlayersInTurnOrder,
                        inputs,
                        maximum,
                    },
                    Operation::ForEach {
                        collection,
                        item,
                        maximum: bound,
                        operations,
                        ..
                    },
                    next @ ..,
                ] if players == collection
                    && inputs.is_empty()
                    && *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
                    && bound == maximum =>
                {
                    let (action, opponent) = match operations.as_slice() {
                        [action @ Operation::ApplyAction { .. }] => (action, false),
                        [
                            Operation::Query {
                                out,
                                kind: vizier_rules::QueryKind::PlayersAreOpponents,
                                inputs,
                            },
                            Operation::If {
                                condition,
                                then_operations,
                                else_operations,
                            },
                        ] if out == condition
                            && inputs.as_slice() == [*controller, *item]
                            && else_operations.is_empty()
                            && then_operations.len() == 1 =>
                        {
                            (&then_operations[0], true)
                        }
                        _ => return Err(invalid()),
                    };
                    (*item, action, true, opponent, next)
                }
                _ => return Err(invalid()),
            };
            if !matches!(action,Operation::ApplyAction {kind:ActionKind::PayResourceOrLoseLife,inputs,continuation_slot:Some(_),item_bound} if inputs.as_slice()==[player,*resource,*loss,*optional] && *item_bound == kind.maximum_objects())
                || !kind.allows_terms(*amount, *may)
            {
                return Err(invalid());
            }
            decoded.push((kind, *amount, *may, each, opponent));
            remaining = next;
        }
        let Some((Operation::Return, suffix)) = remaining.split_last() else {
            return Err(invalid());
        };
        let suffix = crate::rules_text::resource_payment_gain_render::decode(suffix, *controller)?;
        let text = match decoded.as_slice() {
            [(kind, amount, true, true, opponent)] => {
                let verb = match kind {
                    Kind::DiscardCard => "discard a card",
                    Kind::SacrificeArtifactCreatureOrLand => {
                        "sacrifice a creature, artifact, or land of their choice"
                    }
                    Kind::SacrificeArtifact
                    | Kind::SacrificeCreature
                    | Kind::SacrificeLand
                    | Kind::SacrificeArtifactCreatureAndLand => {
                        return Err(invalid());
                    }
                };
                format!(
                    "Each {} loses {amount} life unless they {verb}.",
                    if *opponent { "opponent" } else { "player" }
                )
            }
            [
                (Kind::DiscardCard, 0, false, false, false),
                (Kind::SacrificeArtifact, 0, false, false, false),
                (Kind::SacrificeCreature, 0, false, false, false),
                (Kind::SacrificeLand, 0, false, false, false),
            ]
            | [
                (Kind::DiscardCard, 0, false, false, false),
                (Kind::SacrificeArtifactCreatureAndLand, 0, false, false, false),
            ] => "Discard a card and sacrifice a creature, an artifact, and a land.".to_owned(),
            _ => return Err(invalid()),
        };
        let mut output = TokenBuilder::default();
        if ability.activation.is_some() {
            output.extend(crate::rules_text::fragments::ability_activation_prefix(
                catalog, face, ability,
            )?);
        }
        output.text(text);
        output.text(suffix);
        if let Some(activation) = &ability.activation {
            output.extend(crate::rules_text::fragments::activation_suffix(
                catalog, face, activation,
            ));
        }
        Ok(output.finish())
    }
}
