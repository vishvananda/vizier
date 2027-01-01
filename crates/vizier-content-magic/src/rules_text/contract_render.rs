#[path = "contract_untap_render.rs"]
mod untap;

use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, Operation, ProgramKind, Register, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, CardTypeId, DefinitionCatalog,
    GrantedKeyword, ResolutionNumberExpression, ResolutionPaymentCost, ResolutionPaymentOutcome,
    ResolutionSacrificeChooser, ResolutionSacrificeOutcome, RetargetChange, RetargetRule,
    StaticOperation, TargetChooser, TargetGroupDefinition, TargetPredicate, TermCase,
    TriggerEventKind, TriggerPlayer, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_card_type_list,
    indefinite_article, mana_cost_tokens, object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::counter_payment::CounterPaymentAmount;

#[path = "contract_attached_library_render.rs"]
mod attached_library;
#[path = "contract_attachment_render.rs"]
mod attachment;
#[path = "contract_attachment_target_creature_render.rs"]
mod attachment_target_creature;
#[path = "contract_copy_target_render.rs"]
mod copy_target;
#[path = "contract_counter_source_render.rs"]
mod counter_source;
#[path = "contract_destroy_surveil_render.rs"]
mod destroy_surveil;
#[path = "contract_hideaway_render.rs"]
mod hideaway;
#[path = "contract_inspected_library_hand_render.rs"]
mod inspected_library_hand;
pub(super) use inspected_library_hand::render_body as inspected_library_body;
#[path = "contract_keyword_render.rs"]
mod keyword;
#[path = "contract_library_reorder_render.rs"]
mod library_reorder;
#[path = "contract_manifest_render.rs"]
mod manifest;
pub(super) use manifest::render as render_manifest;
#[path = "contract_morph_render.rs"]
mod morph;
#[path = "contract_move_surveil_render.rs"]
mod move_surveil;
#[path = "contract_owner_library_render.rs"]
mod owner_library;
pub(super) use owner_library::render_bottom_mode as render_library_bottom_mode;
#[path = "contract_scry_render.rs"]
mod scry;
#[path = "contract_support_temporary_control_render.rs"]
mod support_temporary_control;
#[path = "contract_surveil_render.rs"]
mod surveil;
#[path = "contract_target_group_move_render.rs"]
mod target_group_move;

pub(super) fn render_registered_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) = keyword::render(catalog, face, ability, mechanic, reminder)? {
        return Ok(rendered);
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    if let Some(rendered) = render_specialized_contract(catalog, face, ability, mechanic, &decoder)?
    {
        return Ok(rendered);
    }
    if let Some(rendered) = render_library_top_contract(catalog, face, ability, &decoder, mechanic)?
    {
        return Ok(rendered);
    }
    let mut output = TokenBuilder::default();
    match mechanic {
        "counter.remove_all_target" => {
            let program = resolution_program(catalog, ability)?;
            if program != &crate::target_remove_all_counters_program()
                || !matches!(ability.targets.as_slice(), [target]
                    if target.predicate == TargetPredicate::Permanent
                        && target.minimum == 1 && target.maximum == 1)
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "target remove all counters",
                ));
            }
            append_activation(&mut output, catalog, face, ability)?;
            output.text("Remove all counters from target permanent.");
            if let Some(activation) = &ability.activation {
                output.extend(activation_suffix(catalog, face, activation));
            }
        }
        "ascend.spell" => return super::ascend_render::render(catalog, ability),
        "continuous.set_controller_to_unique_greatest_life_player" => {
            return super::controller_render::render_unique_life_leader_control(
                catalog, face, ability,
            );
        }
        "continuous.gain_control_while_conditions" => {
            return super::controller_render::render_gain_control(catalog, face, ability);
        }
        "continuous.gain_control_and_delayed_destroy_on_source_release" => {
            return super::controller_render::render_gain_control_and_delayed_destroy(
                catalog, face, ability,
            );
        }
        "continuous.gain_control_keyword_and_tap_on_control_loss" => {
            return render_untap_and_borrow(catalog, face, ability);
        }
        "replacement.library_selection_draw" => {
            return render_library_selection_draw_replacement(catalog, face, ability, &decoder);
        }
        "replacement.outside_game_card_draw" => {
            return render_outside_game_draw_replacement(catalog, face, ability, &decoder);
        }
        "replacement.land_mana_kind_override" => {
            return render_land_mana_kind_override(catalog, face, ability, &decoder);
        }
        "casting.face_down" => {
            decoder.require_action(ActionKind::MayCastCreatureCardFaceDown)?;
            append_activation(&mut output, catalog, face, ability)?;
            output.text("You may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped.");
            append_activation_timing(&mut output, catalog, face, ability);
        }
        "mana.forced_land_activations_and_pool_transfer" => {
            decoder.require_action(ActionKind::ForceLandManaAbilitiesAndTransferPool)?;
            output.text("Target player activates a mana ability of each land they control. Then that player loses all unspent mana and you add the mana lost this way.");
        }
        "multiplayer.apnap_simultaneous_equalization" => {
            decoder.require_action(ActionKind::EqualizeLandHandCreatureCounts)?;
            output.text("Each player chooses a number of lands they control equal to the number of lands controlled by the player who controls the fewest, then sacrifices the rest. Players discard cards and sacrifice creatures the same way.");
        }
        "combat.reassign_defending_blocker" => {
            decoder.require_combat_reassignment(false)?;
            output.text("Remove target creature defending player controls from combat. Creatures it was blocking that had become blocked by only that creature this combat become unblocked. You may have it block an attacking creature of your choice.");
        }
        "combat.reassign_blocks_between_attackers" => {
            return render_reassign_blocks_between_attackers(catalog, face, ability);
        }
        "combat.reassign_blocks_between_blockers" => {
            return render_reassign_blocks_between_blockers(catalog, face, ability);
        }
        "stack.counter_unless_payment"
        | "stack.counter_unless_payment_and_mana.empty"
        | "stack.counter_unless_payment_alternatives" => {
            return render_counter_payment(catalog, face, ability, &decoder, mechanic);
        }
        "activated.counter_unless_target_controller_pays" => {
            return render_activated_counter_payment(catalog, face, ability, &decoder);
        }
        "mana.target_player_land_tap_and_pool_empty" => {
            decoder.require_action(ActionKind::TapLandsControlledByTargetPlayer)?;
            decoder.require_action(ActionKind::EmptyTargetPlayerManaPool)?;
            output.text(
                "Tap all lands target player controls and that player loses all unspent mana.",
            );
        }
        "copy.spell_with_target_replacement" => {
            decoder.require_action(ActionKind::CopyTargetSpell)?;
            output.text("Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy.");
        }
        "attachment.destroy_then_optional_reattach" => {
            if !crate::attached_destroy_damage_program::is_optional_reattachment(
                resolution_program(catalog, ability)?,
            ) {
                decoder.require_action(ActionKind::DestroyObject)?;
                decoder.require_action(ActionKind::MayAttachObject)?;
            }
            output.text("When enchanted land becomes tapped, destroy it. That land's controller may attach this Aura to a land of their choice.");
        }
        "zone.power_destroy_then_scry" => {
            return super::power_destroy_rider_render::render_destroy_then_scry(catalog, ability);
        }
        "zone.scry" | "zone.draw_then_scry" => {
            scry::append(&mut output, &decoder, catalog, face, ability, mechanic)?;
        }
        "zone.staged_filtered_region_choice_dynamic_payment" => {
            return render_staged_filtered_region_choice_dynamic_payment(
                catalog, ability, &decoder,
            );
        }
        "zone.move_target_group_in_chosen_order" => {
            return target_group_move::render_target_group_move(ability, &decoder);
        }
        "zone.move_region_then_shuffle" => {
            decoder
                .move_owned_region_to_library_then_shuffle(vizier_rules::RegionKind::Graveyard)?;
            append_activation(&mut output, catalog, face, ability)?;
            output.text("Shuffle your graveyard into your library.");
            append_activation_timing(&mut output, catalog, face, ability);
        }
        "ante.exchange" => {
            decoder.require_action(ActionKind::ChangeObjectOwner)?;
            output.text("Remove this card from your deck before playing if you're not playing for ante.\nYou own target card in the ante. Exchange that card with the top card of your library.");
        }
        "combat.random_pile_assignment" => {
            decoder.require_action(ActionKind::CreateRandomPileBlockDeclarationReplacement)?;
            output.text("This turn, instead of declaring blockers, each defending player chooses any number of creatures they control and divides them into a number of piles equal to the number of attacking creatures for whom that player is the defending player. Creatures those players control that can block additional creatures may likewise be put into additional piles. Assign each pile to a different one of those attacking creatures at random. Each creature in a pile that can block the creature that pile is assigned to does so.");
        }
        "combat.left_right_partition" => {
            decoder.require_action(ActionKind::PartitionDefendersAndRestrictBlocks)?;
            output.text("Whenever one or more creatures you control attack, each defending player divides all creatures without flying they control into a \"left\" pile and a \"right\" pile. Then, for each attacking creature you control, choose \"left\" or \"right.\" That creature can't be blocked this combat except by creatures with flying and creatures in a pile with the chosen label.");
        }
        "combat.force_block_all_attackers" => render_force_block_all(&decoder, &mut output)?,
        "combat.control_blockers" => render_control_blockers(&decoder, &mut output)?,
        "combat.cant_attack_this_turn" => {
            super::combat_global_render::render_cant_attack_this_turn(&decoder, &mut output)?;
        }
        "control.temporary_player_decision_authority" => {
            decoder.require_action(ActionKind::ControlPlayerToPlayChosenHandCard)?;
            output.text("Look at target opponent's hand and choose a card from it. You control that player until ");
            let name = face.card_name;
            output.token(RulesTextToken::CardName(name));
            output.text(" finishes resolving. The player plays that card if able. While doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card. If the chosen card is cast as a spell, you control the player while that spell is resolving.");
        }
        "continuous.text_word_substitution" => {
            let domain = decoder.action_integer(ActionKind::ChooseTextWordSubstitution, 1)?;
            output.text(
                "Change the text of target spell or permanent by replacing all instances of one ",
            );
            output.text(match domain {
                1 => "color word with another.",
                0 => "basic land type with another.",
                _ => {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "registered text-substitution domain",
                    ));
                }
            });
        }
        "continuous.text_word_substitution_and_grant_ability" => {
            return render_text_word_substitution_and_grant_ability(
                catalog, face, ability, &decoder,
            );
        }
        "continuous.target_grant_protection_until_end_of_turn" => {
            return render_target_grant_protection(catalog, face, ability, &decoder);
        }
        "target.change_single_target_spell_to_player" => {
            return render_target_change_to_player(catalog, face, ability, &decoder);
        }
        "mana.permission.life_payment_until_end_of_turn" => {
            decoder.require_action(ActionKind::CreateLifePaidManaPermission)?;
            output.text("Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}.");
        }
        _ => return Err(RulesTextErrorKind::UnsupportedMechanic),
    }
    Ok(output.finish())
}

fn render_library_top_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    mechanic: &str,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match mechanic {
        "zone.choose_inspected_top_placement" => {
            let (card_type, tapped, crate::inspected_top_placement::Fallback::MayBottom) =
                crate::inspected_top_placement::decode(decoder.program).ok_or(
                    RulesTextErrorKind::InvalidProgramShape("inspected top card placement"),
                )?
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "inspected bottom fallback",
                ));
            };
            append_activation(&mut output, catalog, face, ability)?;
            super::inspected_placement_render::append_offer(&mut output, card_type, tapped, true);
            output.text(" If you don't put the card onto the battlefield, you may put it on the bottom of your library.");
            append_activation_timing(&mut output, catalog, face, ability);
        }
        "zone.library_top_reorder_optional_shuffle" => {
            decoder.require_action(ActionKind::ReorderRegionTop)?;
            decoder.require_action(ActionKind::MayShuffleLibrary)?;
            output.text("Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle.");
        }
        "zone.inspected_library_card_to_hand" => {
            return inspected_library_hand::render(catalog, face, ability, decoder).map(Some);
        }
        "zone.library_top_reorder" => {
            return library_reorder::render(catalog, face, ability, decoder).map(Some);
        }
        "zone.library_top_look" => {
            return super::private_inspection_render::library(catalog, face, ability, decoder)
                .map(Some);
        }
        "zone.library_top_look_may_shuffle" => {
            decoder.require_action(ActionKind::InspectLibraryTop)?;
            decoder.require_action(ActionKind::MayShuffleLibrary)?;
            output.text("Look at the top five cards of target player's library. You may then have that player shuffle that library.");
        }
        "zone.exile_top_until_next_exile" => {
            return super::top_exile_grant_render::render(catalog, face, ability, decoder.program)
                .map(Some);
        }
        "zone.exile_top_card_for_play" => {
            if ability.kind == AbilityKind::Activated {
                append_activation(&mut output, catalog, face, ability)?;
            }
            super::venture_render::exile_play_render::render_timed(
                &mut output,
                decoder.program,
                ability,
            )?;
        }
        "zone.random_exile_top_then_reorder" => {
            decoder.require_action(ActionKind::RandomlyExileTopCards)?;
            decoder.require_action(ActionKind::ReorderRegionTop)?;
            append_activation(&mut output, catalog, face, ability)?;
            output.text("Look at the top eight cards of your library. Exile four of them at random, then put the rest on top of your library in any order.");
        }
        "zone.library_top_choose_one_reorder" => {
            decoder.choose_top_region_object_to_hand_and_reorder(5)?;
            output.text("Look at the top five cards of your library. Put one of them into your hand and the rest on top of your library in any order.");
        }
        _ => return Ok(None),
    }
    Ok(Some(output.finish()))
}

fn render_specialized_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    decoder: &ProgramDecoder<'_>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if mechanic == "copy.target_spell_with_optional_new_targets" {
        return copy_target::render(catalog, face, ability, decoder).map(Some);
    }
    if mechanic == "continuous.cast_temporary_control_and_abilities" {
        return super::annihilator_control_render::render(catalog, ability).map(Some);
    }
    if matches!(
        mechanic,
        "zone.move_target_owner_library_top" | "zone.move_target_owner_library_bottom"
    ) {
        return owner_library::render(
            catalog,
            face,
            ability,
            decoder.program,
            mechanic == "zone.move_target_owner_library_bottom",
        )
        .map(Some);
    }
    if mechanic == "continuous.temporary_control_untap_haste" {
        if ability.targets.len() == 2 {
            return support_temporary_control::render(catalog, ability).map(Some);
        }
        return super::temporary_control_render::render(catalog, face, ability).map(Some);
    }
    if matches!(
        mechanic,
        "zone.destroy_then_surveil" | "zone.destroy_then_surveil_clauses"
    ) {
        return destroy_surveil::render(
            catalog,
            face,
            ability,
            decoder,
            mechanic == "zone.destroy_then_surveil_clauses",
        )
        .map(Some);
    }
    if mechanic == "zone.shuffle_attached_object_into_owner_library" {
        return attached_library::render(catalog, face, ability, decoder).map(Some);
    }
    if mechanic == "attachment.attach_aura_to_other_creature" {
        return attachment::render_aura_attach_to_other_creature(catalog, face, ability, decoder)
            .map(Some);
    }
    if mechanic == "attachment.attach_source_to_target_creature" {
        return attachment_target_creature::render(catalog, face, ability, decoder).map(Some);
    }
    if mechanic == "zone.move_then_surveil" {
        return move_surveil::render(catalog, face, ability, decoder).map(Some);
    }
    if mechanic == "zone.surveil" {
        return surveil::render(catalog, face, ability, decoder).map(Some);
    }
    if is_extended_contract(mechanic) {
        return render_ice_card_capability(catalog, face, ability, mechanic, decoder).map(Some);
    }
    if matches!(
        mechanic,
        "untap.target_step_restriction"
            | "untap.target_next_step_restriction"
            | "untap.tap_target_next_step_restriction"
            | "untap.tap_target_next_step_restriction.named_target"
            | "untap.tap_target_next_step_restriction.cold_breath"
    ) {
        return untap::render(catalog, face, ability, mechanic, decoder).map(Some);
    }
    counter_source::render(catalog, face, ability, mechanic, decoder)
}

fn is_extended_contract(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "zone.exile_target_until_source_leaves"
            | "zone.return_target_and_white_auras_to_hands"
            | "card_flow.named_library_consultation"
            | "trigger.resolution_any_player_payment"
            | "target.change_single_target_spell"
            | "attachment.attach_target_to_target"
            | "attachment.equip_target_creature"
            | "mana.life.for_each_object"
            | "mana.for_each_object"
            | "counter.distribute_chosen_x_counters"
    )
}

fn render_library_selection_draw_replacement(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    decoder.require_action(ActionKind::CreateReplacementEffect)?;
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("The next time you would draw a card this turn, instead look at the top X cards of your library, put all but one of them on the bottom of your library in a random order, then draw a card. X can't be 0.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn render_land_mana_kind_override(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    decoder.require_action(ActionKind::CreateContinuousEffect)?;
    if decoder.action_duration(ActionKind::CreateContinuousEffect, 1)?
        != DurationKind::UntilEndOfTurn
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "until-end-of-turn land-mana replacement",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one land-mana contribution",
        ));
    };
    let operation = catalog
        .program(*contribution)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered land-mana contribution",
        ))
        .and_then(|program| {
            decode_static_operation(program).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("typed land-mana contribution")
            })
        })?;
    if let StaticOperation::ChooseLandTapColor { marker_capture } = operation {
        decoder.require_capture(marker_capture, ValueType::Int)?;
        let mut output = TokenBuilder::default();
        append_activation(&mut output, catalog, face, ability)?;
        output.text("Until end of turn, if you tap a land for mana, it produces one mana of a color of your choice instead of any other type and amount.");
        append_activation_timing(&mut output, catalog, face, ability);
        return Ok(output.finish());
    }
    let StaticOperation::ReplaceManaProduction {
        land_type: None,
        output: color,
        marker_capture,
    } = operation
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "all controlled lands mana replacement",
        ));
    };
    decoder.require_capture(marker_capture, ValueType::Int)?;
    let kind = match color {
        crate::ManaColor::White => crate::ManaKind::White,
        crate::ManaColor::Blue => crate::ManaKind::Blue,
        crate::ManaColor::Black => crate::ManaKind::Black,
        crate::ManaColor::Red => crate::ManaKind::Red,
        crate::ManaColor::Green => crate::ManaKind::Green,
        crate::ManaColor::Colorless => crate::ManaKind::Colorless,
    };
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("Until end of turn, if you tap a land you control for mana, it produces ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    output.text(" instead of any other type.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn render_untap_and_borrow(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one borrowed permanent target",
        ));
    };
    let borrowed_type = borrow_target_type(target)?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("borrow resolution"))?;
    let decoder = ProgramDecoder::new(resolution)?;
    if decoder.unique_set_object_tapped()? {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "borrow untaps its target",
        ));
    }
    decoder.require_action(ActionKind::CreateDelayedTriggeredAbility)?;
    if decoder.continuous_effect_duration()? != DurationKind::UntilEndOfTurn {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "borrowed control duration",
        ));
    }
    let granted = borrow_granted_keyword(catalog, ability)?;
    let keyword = super::modal_render::keyword_id(catalog, granted)?;
    verify_borrow_tap_trigger(catalog, ability)?;

    let mut output = TokenBuilder::default();
    if ability.kind != AbilityKind::Spell {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Untap target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" and gain control of it until end of turn. ");
    if ability.kind == AbilityKind::Spell {
        output.text("That ");
        output.token(RulesTextToken::CardType(borrowed_type, TermCase::Lowercase));
        output.text(" gains ");
    } else {
        output.text("It gains ");
    }
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn. When you lose control of the ");
    output.token(RulesTextToken::CardType(borrowed_type, TermCase::Lowercase));
    output.text(", tap it.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn borrow_target_type(target: &TargetGroupDefinition) -> Result<CardTypeId, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("opponent-controlled borrow target");
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes: _,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller: crate::TargetControllerRelation::OpponentOfSourceController,
        owner: crate::TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons,
        ..
    } = &target.predicate
    else {
        return Err(invalid());
    };
    let [borrowed_type] = required_types.as_slice() else {
        return Err(invalid());
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
        || !required_subtypes.is_empty()
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || !comparisons.is_empty()
    {
        return Err(invalid());
    }
    Ok(*borrowed_type)
}

fn borrow_granted_keyword(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<GrantedKeyword, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("borrow control and keyword parts");
    let mut controller = false;
    let mut granted = None;
    for id in &ability.programs.continuous {
        let program = catalog.program(*id).ok_or_else(invalid)?;
        match decode_static_operation(program).map_err(|_| invalid())? {
            StaticOperation::SetCapturedController {
                target_capture: 0,
                controller_capture: 1,
            } if !controller => controller = true,
            StaticOperation::GrantKeyword {
                target_capture: 0,
                keyword,
            } if granted.is_none() => granted = Some(keyword),
            _ => return Err(invalid()),
        }
    }
    if !controller || ability.programs.continuous.len() != 2 {
        return Err(invalid());
    }
    granted.ok_or_else(invalid)
}

fn verify_borrow_tap_trigger(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("linked controller-change tap");
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or_else(invalid)?;
    let trigger = linked
        .trigger
        .as_ref()
        .filter(|trigger| {
            trigger.event == TriggerEventKind::ControllerChanged
                && super::schedule_payload::plain_trigger(trigger)
        })
        .ok_or_else(invalid)?;
    if !linked.targets.is_empty()
        || !linked.programs.continuous.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
    {
        return Err(invalid());
    }
    let payload = linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !ProgramDecoder::new(payload)?.unique_set_object_tapped()? {
        return Err(invalid());
    }
    Ok(())
}

fn render_force_block_all(
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    decoder.require_action(ActionKind::ForceTargetBlocksAllAttackers)?;
    output.text("Target creature defending player controls can block any number of creatures this turn. It blocks each attacking creature this turn if able.");
    Ok(())
}

fn render_control_blockers(
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let [
        Operation::AsTarget {
            out: target,
            input: target_input,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfCombat,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: CapturedRuleKind::ControlBlockers,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "control-blockers resolution program",
        ));
    };
    let [controller] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "control-blockers controller parameter",
        ));
    };
    if decoder.program.kind != ProgramKind::Resolution
        || !decoder.program.captures.is_empty()
        || controller.value_type != ValueType::Player
        || target.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || rule.value_type != ValueType::CapturedRule
        || target_input != controller
        || action_inputs.as_slice() != [*rule, *target, *duration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "control-blockers typed operands",
        ));
    }
    output.text("You choose which creatures block this combat and how those creatures block.");
    Ok(())
}

fn render_ice_card_capability(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match mechanic {
        "zone.exile_target_until_source_leaves" => {
            let [target] = ability.targets.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one target exile target group",
                ));
            };
            let [action_target, mode] = decoder.unique_action(ActionKind::ManageLinkedExile)?
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one target exile action",
                ));
            };
            if decoder.program.parameters.first() != Some(action_target) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "target exile action parameter",
                ));
            }
            decoder.require_validated_target(*action_target)?;
            let procedure =
                vizier_rules::LinkedExileProcedureKind::from_operand(decoder.integer(*mode)?);
            if !matches!(
                procedure,
                Some(
                    vizier_rules::LinkedExileProcedureKind::UntilSourceLeaves
                        | vizier_rules::LinkedExileProcedureKind::WhileSourceRemains
                )
            ) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "target-only linked exile operand",
                ));
            }
            output.text("When ");
            output.extend(object_subject(catalog, face, false));
            output.text(" enters, exile target ");
            output.extend(target_phrase(catalog, target)?);
            if procedure == Some(vizier_rules::LinkedExileProcedureKind::WhileSourceRemains) {
                output.text(" until ");
                output.extend(object_subject(catalog, face, false));
                output.text(" leaves the battlefield.");
            } else {
                output.text(".\nWhen ");
                output.extend(object_subject(catalog, face, false));
                output.text(" leaves the battlefield, return the exiled card to the battlefield under its owner's control.");
            }
        }
        "zone.return_target_and_white_auras_to_hands" => {
            let colors = decoder.owned_aura_return(catalog, ability)?;
            output.text("Return target creature and all ");
            super::fragments::append_colors(&mut output, &colors);
            output.text(" Auras you own attached to it to their owners' hands.");
        }
        "card_flow.named_library_consultation" => {
            let initial_exile = decoder.named_library_consultation()?;
            output.text("Choose a card name. Exile the top ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(initial_exile),
                style: NumberStyle::Word,
            }));
            output.text(if initial_exile == 1 {
                " card"
            } else {
                " cards"
            });
            output.text(" of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.");
        }
        "trigger.resolution_any_player_payment" => {
            decoder.require_action(ActionKind::SacrificeObject)?;
            let Some(payment) = &ability.resolution_payment else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "any-player resolution payment",
                ));
            };
            let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "fixed any-player resolution payment",
                ));
            };
            if payment.payer != TriggerPlayer::AnyPlayer
                || payment.effect_on != ResolutionPaymentOutcome::Declined
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "any-player payment outcome",
                ));
            }
            output.text("At the beginning of your upkeep, sacrifice ");
            output.extend(object_subject(catalog, face, false));
            output.text(" unless any player pays ");
            output.extend(mana_cost_tokens(catalog, cost)?);
            output.text(".");
        }
        "counter.distribute_chosen_x_counters" => {
            return render_distributed_counters(ability, decoder);
        }
        "target.change_single_target_spell" => {
            let [target] = ability.targets.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one target-reassignment target",
                ));
            };
            if target.predicate != TargetPredicate::SpellWithSingleTarget
                || target.minimum != 1
                || target.maximum != 1
                || !target.distinct
                || target.chooser != TargetChooser::AbilityController
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "single-target spell reassignment contract",
                ));
            }
            decoder.require_retarget(RetargetRule::new(RetargetChange::All))?;
            output.text("Change the target of target ");
            output.extend(target_phrase(catalog, target)?);
            output.text(".");
        }
        "attachment.attach_target_to_target" => {
            attachment::render(catalog, face, ability, decoder, &mut output)?;
        }
        "attachment.equip_target_creature" => {
            attachment::render_equip(catalog, ability, decoder, &mut output)?;
        }
        "mana.life.for_each_object" => {
            let [target] = ability.targets.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one graveyard reward target",
                ));
            };
            if ability.kind != AbilityKind::Spell
                || target.predicate != TargetPredicate::OpponentPlayer
                || target.minimum != 1
                || target.maximum != 1
                || !target.distinct
                || target.chooser != TargetChooser::AbilityController
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "graveyard reward target contract",
                ));
            }
            decoder.mana_and_life_for_each()?;
            output.text("For each artifact or creature card in target opponent's graveyard, add ");
            output.token(crate::RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(
                crate::ManaKind::Colorless,
            )));
            output.text(" and you gain 1 life.");
        }
        "mana.for_each_object" => {
            if ability.kind != AbilityKind::Spell || !ability.targets.is_empty() {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "graveyard mana spell contract",
                ));
            }
            let mana = decoder.mana_for_each_object()?;
            output.text("Add ");
            output.token(crate::RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(
                mana,
            )));
            output.text(" for each creature card in your graveyard.");
        }
        _ => return Err(RulesTextErrorKind::UnsupportedMechanic),
    }
    Ok(output.finish())
}

fn render_text_word_substitution_and_grant_ability(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one text-substitution target",
        ));
    };
    let [target_register, _domain_register] =
        decoder.unique_action(ActionKind::ChooseTextWordSubstitution)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "text-substitution target and domain",
        ));
    };
    if decoder.action_integer(ActionKind::ChooseTextWordSubstitution, 1)? != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "color-word substitution domain",
        ));
    }
    decoder.require_validated_target(*target_register)?;
    decoder.require_continuous_effect(&DurationKind::Permanent)?;
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one granted-ability contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered granted-ability contribution",
            ))?;
    let StaticOperation::GrantAbility {
        independent: false,
        ordinal,
        only_if_no_rampage: false,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed targeted granted-ability contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted granted-ability contribution",
        ));
    };
    decoder.require_capture(0, ValueType::Target)?;
    let granted_id = catalog.ability_on_owner(face.id, ordinal).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered granted ability ordinal"),
    )?;
    let granted = catalog
        .ability(granted_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered granted ability",
        ))?;
    if catalog
        .registries
        .mechanics
        .get(granted.mechanic)
        .map(|entry| entry.external_id.as_str())
        != Some("upkeep.cumulative_payment")
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "cumulative-upkeep granted ability",
        ));
    }
    let granted_text = super::trigger_render::render_cumulative_upkeep(catalog, face, granted)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Change the text of target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" by replacing all instances of one color word with another. (For example, you may change \"black creatures can't attack\" to \"blue creatures can't attack.\")");
    output.text(" That enchantment gains \"");
    output.extend(granted_text);
    output.text(".\" (At the beginning of its controller's upkeep, that player puts an age counter on it, then sacrifices it unless they pay its upkeep cost for each age counter on it.)");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_target_grant_protection(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(0, ValueType::Target)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target protection group",
        ));
    };
    decoder.require_validated_target(Register::new(0, ValueType::Target))?;
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one targeted protection contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered targeted protection contribution",
            ))?;
    let StaticOperation::GrantAbility {
        independent: false,
        ordinal,
        only_if_no_rampage: false,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed targeted protection contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "targeted protection contribution",
        ));
    };
    let granted_id = catalog.ability_on_owner(face.id, ordinal).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered targeted protection ability"),
    )?;
    let granted = catalog
        .ability(granted_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "targeted protection ability",
        ))?;
    let granted_program_id =
        granted
            .primary_program()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "targeted protection program",
            ))?;
    let granted_program =
        catalog
            .program(granted_program_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered targeted protection program",
            ))?;
    let StaticOperation::ProtectionFromColor {
        color,
        source_attachment_exempt: false,
    } = decode_static_operation(granted_program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed protection ability"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "protection ability operation",
        ));
    };
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" gains protection from ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" until end of turn.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn render_target_change_to_player(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target-change spell group",
        ));
    };
    if target.predicate != TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-change spell condition",
        ));
    }
    decoder.require_retarget(RetargetRule {
        change: RetargetChange::All,
        players_only: true,
        may_decline: false,
        creatures_only: false,
        control: crate::RetargetControl::Kept,
    })?;
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("Change the target of target spell with a single target if that target is you. The new target must be a player. X is twice the mana value of that spell.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

/// Renders a spell that divides its chosen X in counters among the targets of
/// its first target group, prefixed by whatever fixes X as the spell is cast.
fn render_distributed_counters(
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let counter = decoder.distributed_counter()?;
    let [group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one divided target group",
        ));
    };
    let TargetPredicate::PermanentTypes(card_types) = &group.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "divided target permanent types",
        ));
    };
    if group.minimum != 0 || card_types.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "any number of divided targets",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability
        .traits
        .contains(&crate::AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount)
    {
        output.text(format!("{}\n", crate::OPPONENT_GRAVEYARD_X_DEFINITION));
    }
    output.text("Distribute X ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s among any number of target ");
    append_card_type_list(&mut output, card_types, "or");
    output.text("s.");
    Ok(output.finish())
}

fn render_outside_game_draw_replacement(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !matches!(
        crate::decode_created_replacement(decoder.program),
        Some(crate::CreatedReplacement::OutsideGameCardDraw)
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "outside-game draw replacement",
        ));
    }
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("The next time you would draw a card this turn, instead put a card you own from outside the game into your hand.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn render_staged_filtered_region_choice_dynamic_payment(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    primary: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(sacrifice) = ability.resolution_sacrifice.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "staged search sacrifice",
        ));
    };
    let TargetPredicate::PermanentTypes(sacrificed_types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed permanent type",
        ));
    };
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "staged library object choice",
        ));
    };
    let TargetPredicate::ZoneCards {
        zone: AbilityZone::Library,
        card_types: searched_types,
        ..
    } = &choice.predicate
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed library card choice",
        ));
    };
    let Some(payment) = ability.resolution_payment.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "staged mana-value difference payment",
        ));
    };
    let ResolutionPaymentCost::DynamicGeneric(ResolutionNumberExpression::SubtractFloorZero {
        minuend,
        subtrahend,
    }) = &payment.cost
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "selected less sacrificed mana-value difference",
        ));
    };
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.trigger.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || ability.mode_choice.is_some()
        || sacrificed_types.len() != 1
        || sacrificed_types != searched_types
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum != 1
        || choice.reveal
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || !matches!(
            minuend.as_ref(),
            ResolutionNumberExpression::ObjectManaValue { object_index: 1 }
        )
        || !matches!(
            subtrahend.as_ref(),
            ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "staged sacrifice-search contract",
        ));
    }
    primary.move_selected_region_then_shuffle(
        vizier_rules::RegionKind::Library,
        vizier_rules::RegionKind::Battlefield,
        false,
    )?;
    let alternate = payment
        .alternate_program
        .and_then(|program| catalog.program(program))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "declined staged-search program",
        ))?;
    ProgramDecoder::new(alternate)?.move_selected_region_then_shuffle(
        vizier_rules::RegionKind::Library,
        vizier_rules::RegionKind::Graveyard,
        true,
    )?;

    let mut output = TokenBuilder::default();
    output.text("Sacrifice ");
    output.text(indefinite_article(catalog, &sacrifice.predicate));
    append_card_type_list(&mut output, sacrificed_types, "or");
    output.text(". If you do, search your library for ");
    output.text(indefinite_article(catalog, &sacrifice.predicate));
    append_card_type_list(&mut output, searched_types, "or");
    output.text(" card. If that card's mana value is less than or equal to the sacrificed ");
    append_card_type_list(&mut output, sacrificed_types, "or");
    output.text("'s mana value, put it onto the battlefield. If it's greater, you may pay ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
    output.text(", where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle.");
    Ok(output.finish())
}

fn append_activation(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    Ok(())
}

fn render_reassign_blocks_between_attackers(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.require_combat_reassignment(true)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two blocked attacking creature targets",
        ));
    };
    if target.minimum != 2
        || target.maximum != 2
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
        || target.predicate != TargetPredicate::BlockedAttackingCreature
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two distinct blocked attacking creature targets",
        ));
    }
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("Choose ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(2),
        style: NumberStyle::Word,
    }));
    output.text(" target ");
    output.extend(target_phrase(catalog, target)?);
    output.text("s. If each of those creatures could be blocked by all creatures that the other is blocked by, each creature that's blocking exactly one of those attacking creatures stops blocking it and is blocking the other attacking creature.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn render_reassign_blocks_between_blockers(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.require_combat_reassignment(true)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two blocking creature targets",
        ));
    };
    let TargetPredicate::SameController(individual) = &target.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared blocker controller",
        ));
    };
    if target.minimum != 2
        || target.maximum != 2
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
        || **individual
            != TargetPredicate::BlockingCreatureControlledBy(
                crate::TargetControllerRelation::OpponentOfSourceController,
            )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two distinct blocking creature targets",
        ));
    }
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("Choose ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(2),
        style: NumberStyle::Word,
    }));
    output.text(" target ");
    let mut individual_target = target.clone();
    individual_target.predicate = individual.as_ref().clone();
    output.extend(target_phrase(catalog, &individual_target)?);
    output.text("s controlled by the same opponent. If each of those creatures could block all creatures that the other is blocking, remove both of them from combat. Each one then blocks all creatures the other was blocking.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

fn append_activation_timing(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) {
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
}

pub(super) fn render_counter_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("counter-payment spell contract");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let valid_kind = match ability.kind {
        AbilityKind::Spell => {
            ability.active_zones.zones.as_slice() == [AbilityZone::Stack]
                && ability.traits.len() == 1
                && ability.traits.contains(&crate::AbilityTrait::SpellAbility)
                && ability.activation.is_none()
        }
        AbilityKind::Activated => {
            ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
                && ability.traits.is_empty()
                && ability.activation.is_some()
        }
        _ => false,
    };
    if !valid_kind
        || !ability.additional_costs.is_empty()
        || ability.target_count_cost_increase.is_some()
        || ability.variable_mana_requirement.is_some()
        || ability.trigger.is_some()
        || ability.mode_choice.is_some()
        || !ability.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || !ability.static_contributions.is_empty()
        || (ability.link.is_some() && !decoder.has_upkeep_schedule_tail())
        || !ability.token_definitions.is_empty()
        || ability.programs.condition.is_some()
        || ability.programs.cost.is_some()
        || ability.programs.replacement.is_some()
        || !ability.programs.continuous.is_empty()
        || (!matches!(
            mechanic,
            "stack.counter_unless_payment_alternatives"
                if matches!(target.predicate, TargetPredicate::SpellColors(_))
        ) && target.predicate != TargetPredicate::Spell)
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.kind == AbilityKind::Activated {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if mechanic == "stack.counter_unless_payment_alternatives" {
        let (amount, tap, empty) = decoder.counter_payment()?;
        let CounterPaymentAmount::ManaAlternatives { colored, generic } = amount else {
            return Err(invalid());
        };
        if tap || empty || target.predicate != TargetPredicate::SpellColors(vec![colored]) {
            return Err(invalid());
        }
        let kind = match colored {
            crate::ManaColor::White => crate::ManaKind::White,
            crate::ManaColor::Blue => crate::ManaKind::Blue,
            crate::ManaColor::Black => crate::ManaKind::Black,
            crate::ManaColor::Red => crate::ManaKind::Red,
            crate::ManaColor::Green => crate::ManaKind::Green,
            crate::ManaColor::Colorless => return Err(invalid()),
        };
        output.text("Counter target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(" unless that spell's controller pays ");
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
        output.text(" or ");
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
            u32::try_from(generic).map_err(|_| invalid())?,
        )));
        output.text(".");
        return Ok(output.finish());
    }
    let (amount, tap, empty) = decoder.counter_payment()?;
    let unpaid_mana_policy = mechanic == "stack.counter_unless_payment_and_mana.empty";
    let CounterPaymentAmount::Mana(amount) = amount else {
        return Err(invalid());
    };
    if (tap, empty) != (unpaid_mana_policy, unpaid_mana_policy)
        || (unpaid_mana_policy
            && amount != crate::NumberExpr::Variable(crate::NumberVariable::ChosenX))
    {
        return Err(invalid());
    }
    output.text("Counter target spell unless its controller pays {");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Digits,
    }));
    output.text("}.");
    if unpaid_mana_policy {
        output.text(" If that player doesn't, they tap all lands with mana abilities they control and lose all unspent mana.");
    }
    Ok(output.finish())
}

fn render_activated_counter_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("activated counter-payment ability");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.activation.is_none()
        || target.predicate != TargetPredicate::Spell
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
    {
        return Err(invalid());
    }
    let (amount, tap, empty) = decoder.counter_payment()?;
    let CounterPaymentAmount::Mana(amount) = amount else {
        return Err(invalid());
    };
    if tap || empty {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    append_activation(&mut output, catalog, face, ability)?;
    output.text("Counter target spell unless its controller pays {");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Digits,
    }));
    output.text("}.");
    append_activation_timing(&mut output, catalog, face, ability);
    Ok(output.finish())
}

pub(super) fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered action resolution program",
        ))
}
