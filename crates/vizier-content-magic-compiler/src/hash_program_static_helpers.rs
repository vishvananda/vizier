#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

pub(super) fn hash_mass_damage_effect(
    hash: &mut CanonicalHasher,
    amount: &crate::NumberExpr,
    permanent_types: &[crate::PermanentType],
    required_subtypes: &[String],
    keyword: Option<crate::KeywordConstraint>,
    attacking: bool,
    players: bool,
) {
    hash.tag(3);
    hash_number(hash, Some(amount));
    hash_permanent_types(hash, permanent_types);
    if !required_subtypes.is_empty() {
        hash.bytes(b"mass-damage-required-subtypes-v1");
        super::hash_len(hash, required_subtypes.len());
        for subtype in required_subtypes {
            hash.bytes(subtype.as_bytes());
        }
    }
    hash_keyword_constraint(hash, keyword);
    hash.bool(attacking);
    hash.bool(players);
}

pub(super) fn hash_card_flow_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    if matches!(effect, crate::EffectSpec::Cascade) {
        hash.bytes(b"cascade-procedure-v1");
        return;
    }
    if matches!(effect, crate::EffectSpec::SubsetPhaseOut) {
        hash.bytes(b"may-phase-out-targets-v1");
        return;
    }
    if let crate::EffectSpec::Connive { recipient, count } = effect {
        hash.bytes(b"connive-effect-v1");
        hash_effect_recipient(hash, *recipient);
        hash_number(hash, Some(count));
        return;
    }
    if let crate::EffectSpec::DrawRevealDiscardUnlessCardTypes {
        allowed_types,
        recipient,
    } = effect
    {
        hash.tag(152);
        hash_permanent_types(hash, allowed_types);
        hash_effect_recipient(hash, *recipient);
        return;
    }
    if let crate::EffectSpec::Primitive(crate::EffectPrimitive::DrawThenDiscardChosen {
        only_if_drawn,
        optional: false,
        draw_count,
        discard_count,
        recipient,
    }) = effect
    {
        hash.tag(131);
        if *only_if_drawn {
            hash.bytes(b"from-this-draw");
        }
        hash.u32(u32::from(*draw_count));
        hash.u32(u32::from(*discard_count));
        hash_effect_recipient(hash, *recipient);
        return;
    }
    if let crate::EffectSpec::LibraryTopChoiceAfterDraw {
        draw_count,
        put_count,
        recipient,
    } = effect
    {
        hash.tag(153);
        hash.u32(u32::from(*draw_count));
        hash.u32(u32::from(*put_count));
        hash_effect_recipient(hash, *recipient);
        return;
    }
    if let crate::EffectSpec::ThisTurnDrawnCardsLifeSettlement {
        draw_count,
        choose_count,
        life_cost,
        recipient,
    } = effect
    {
        hash.tag(161);
        hash.u32(u32::from(*draw_count));
        hash.u32(u32::from(*choose_count));
        hash.u32(*life_cost);
        hash_effect_recipient(hash, *recipient);
        return;
    }
    if let crate::EffectSpec::OptionalDraw { count, recipient } = effect {
        hash.tag(77);
        hash.u32(*count);
        hash_effect_recipient(hash, *recipient);
        return;
    }
    let (tag, count, recipient) = match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw { count, recipient }) => {
            (4, count, *recipient)
        }
        crate::EffectSpec::RandomDiscard { count, recipient } => (48, count, *recipient),
        _ => unreachable!("card-flow effect"),
    };
    hash.tag(tag);
    hash_number(hash, Some(count));
    hash_effect_recipient(hash, recipient);
}

pub(crate) fn hash_activated_cost_modifier(
    hash: &mut CanonicalHasher,
    selector: crate::StaticActivatedAbilitySelector,
    modification: crate::StaticGenericCostModification,
) {
    hash.tag(77);
    match selector.color {
        Some(color) => {
            hash.bool(true);
            hash_mana_color(hash, color);
        }
        None => hash.bool(false),
    }
    hash_permanent_type(hash, selector.permanent_type);
    hash.tag(selector.object_relation.tag());
    if let Some(domain) = selector.object_relation.zone_domain() {
        hash.tag(domain.zones.bits());
        hash.tag(domain.subject.tag());
    }
    if let Some(colors) = selector.object_relation.spell_grant_colors() {
        hash.tag(colors);
    }
    if selector.target_relation == crate::StaticActivatedAbilityTargetRelation::TargetsSource {
        hash.tag(1);
    }
    if selector.ability_filter == crate::StaticActivatedAbilityFilter::Equip {
        hash.tag(2);
    }
    match modification {
        crate::StaticGenericCostModification::Increase(amount) => {
            hash.tag(1);
            hash.u32(amount);
        }
        crate::StaticGenericCostModification::IncreaseColored { .. } => {
            unreachable!("colored spell cost modification is not an activated modifier")
        }
        crate::StaticGenericCostModification::LoyaltyCounters(_) => {
            unreachable!("a loyalty increase has its own marker")
        }
        crate::StaticGenericCostModification::Reduce {
            amount,
            minimum_total_mana,
        } => {
            hash.tag(2);
            hash.u32(amount);
            hash.u32(minimum_total_mana);
        }
    }
}

pub(crate) fn hash_spell_cost_modifier(
    hash: &mut CanonicalHasher,
    spell_color: Option<crate::ManaColor>,
    modification: crate::StaticGenericCostModification,
) {
    match (spell_color, modification) {
        (Some(color), crate::StaticGenericCostModification::Increase(generic)) => {
            hash.tag(76);
            hash_mana_color(hash, color);
            hash.u32(generic);
        }
        (
            Some(spell_color),
            crate::StaticGenericCostModification::IncreaseColored { color, amount },
        ) => {
            hash.tag(160);
            hash_mana_color(hash, spell_color);
            hash_mana_color(hash, color);
            hash.u32(amount);
        }
        (
            None,
            crate::StaticGenericCostModification::Reduce {
                amount,
                minimum_total_mana: 0,
            },
        ) => {
            hash.tag(154);
            hash.u32(amount);
        }
        _ => unreachable!("unsupported static spell cost modification"),
    }
}

pub(crate) fn hash_replacement_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::ReplacementEffectSpec,
) {
    match effect {
        crate::ReplacementEffectSpec::Dredge { count } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::procedures::EFFECT_DREDGE,
            );
            hash.u32(*count);
        }
        crate::ReplacementEffectSpec::Tribute { amount } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::procedures::EFFECT_TRIBUTE,
            );
            hash.u32(*amount);
        }
        crate::ReplacementEffectSpec::Riot => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::procedures::EFFECT_RIOT,
        ),
        crate::ReplacementEffectSpec::Amplify { multiplier } => {
            hash.bytes(b"amplify-entry-v1");
            hash.u32(*multiplier);
        }
        crate::ReplacementEffectSpec::Devour { multiplier } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::procedures::EFFECT_DEVOUR,
            );
            hash.u32(*multiplier);
        }
        crate::ReplacementEffectSpec::ExileCreatureCardsOnEntry => hash.tag(5),
        crate::ReplacementEffectSpec::OutsideGameCardDraw { recipient } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_OUTSIDE_GAME_CARD_DRAW);
            hash_effect_recipient(hash, *recipient);
        }
        crate::ReplacementEffectSpec::LibrarySelectionDraw { count, recipient } => {
            hash.tag(128);
            hash_number(hash, Some(count));
            hash_effect_recipient(hash, *recipient);
        }
        crate::ReplacementEffectSpec::UntapDuringControllersUntapStep { recipient } => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_CREATE_UNTAP_STEP_RESTRICTION);
            hash_effect_recipient(hash, *recipient);
        }
        crate::ReplacementEffectSpec::DestroyRemoveDamage { recipient } => {
            hash.tag(
                crate::semantic_tag::continuous::EFFECT_CREATE_DESTRUCTION_REMOVE_DAMAGE_REPLACEMENT,
            );
            hash_effect_recipient(hash, *recipient);
        }
        crate::ReplacementEffectSpec::CreatureDamageToController => {
            hash.tag(157);
        }
        crate::ReplacementEffectSpec::AuraSacrificeForIndestructible => {
            hash.tag(158);
        }
        crate::ReplacementEffectSpec::EnchantedCreatureWouldDieReturnToHand => hash.tag(159),
    }
}

pub(crate) fn hash_static_untap_restriction(
    hash: &mut CanonicalHasher,
    subject: crate::UntapRestrictionSubject,
) {
    hash.tag(17);
    match subject {
        crate::UntapRestrictionSubject::Source => hash.tag(1),
        crate::UntapRestrictionSubject::AttachedObject => hash.tag(3),
        crate::UntapRestrictionSubject::SourceIfCounter { counter } => {
            hash.tag(5);
            hash.tag(u8::try_from(counter.runtime_tag()).expect("counter tag fits in hash tag"));
        }
        crate::UntapRestrictionSubject::AttachedObjectIfSourceCounter { counter } => {
            hash.tag(11);
            hash.tag(u8::try_from(counter.runtime_tag()).expect("counter tag fits in hash tag"));
        }
        crate::UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power } => {
            hash.tag(2);
            hash.i64(minimum_power);
        }
        crate::UntapRestrictionSubject::PermanentTypeAndColor {
            permanent_type,
            color,
        } => {
            hash.tag(4);
            hash_permanent_type(hash, permanent_type);
            hash_mana_color(hash, color);
        }
        crate::UntapRestrictionSubject::PermanentTypeAndBasicLandType {
            permanent_type,
            land_type,
        } => {
            hash.tag(5);
            hash_permanent_type(hash, permanent_type);
            hash.i64(land_type.runtime_bit().into());
        }
        crate::UntapRestrictionSubject::CreatureWithoutKeyword { keyword } => {
            hash.tag(6);
            hash.i64(keyword.runtime_tag());
        }
        crate::UntapRestrictionSubject::PermanentsWithCounter { counter } => {
            hash.tag(7);
            hash.tag(u8::try_from(counter.runtime_tag()).expect("counter tag fits in hash tag"));
        }
        crate::UntapRestrictionSubject::PermanentTypeAndKeyword {
            permanent_type,
            keyword,
        } => {
            hash.tag(8);
            hash_permanent_type(hash, permanent_type);
            hash.i64(keyword.runtime_tag());
        }
        crate::UntapRestrictionSubject::SourceIfAttackedDuringControllersLastTurn => hash.tag(9),
        crate::UntapRestrictionSubject::AttachedObjectIfAttackedDuringControllersLastTurn => {
            hash.tag(10);
        }
    }
}

pub(crate) fn hash_static_block_capacity(hash: &mut CanonicalHasher, additional: u16) {
    hash.tag(34);
    hash.u32(u32::from(additional));
}

pub(crate) fn hash_attack(hash: &mut CanonicalHasher, selector: &crate::StaticPermanentSelector) {
    hash.tag(38);
    hash_static_selector(hash, selector);
}

pub(crate) fn hash_attached_protection(
    hash: &mut CanonicalHasher,
    color: crate::ManaColor,
    selector: &crate::StaticPermanentSelector,
    source_attachment_exempt: bool,
) {
    hash.tag(36);
    hash_mana_color(hash, color);
    hash_static_selector(hash, selector);
    hash.bool(source_attachment_exempt);
}

pub(crate) fn hash_dynamic_mana(hash: &mut CanonicalHasher, color: crate::ManaColor) {
    hash.tag(40);
    hash_mana_color(hash, color);
}

pub(crate) fn hash_characteristic_definition(
    hash: &mut CanonicalHasher,
    power: Option<&crate::CharacteristicExpression>,
    toughness: Option<&crate::CharacteristicExpression>,
) {
    hash.tag(39);
    hash.bool(power.is_some());
    if let Some(power) = power {
        hash_characteristic_expression(hash, power);
    }
    hash.bool(toughness.is_some());
    if let Some(toughness) = toughness {
        hash_characteristic_expression(hash, toughness);
    }
}

fn hash_characteristic_expression(
    hash: &mut CanonicalHasher,
    expression: &crate::CharacteristicExpression,
) {
    match expression {
        crate::CharacteristicExpression::Constant(value) => {
            hash.tag(1);
            hash.i64(*value);
        }
        crate::CharacteristicExpression::Count(count) => {
            hash.tag(2);
            hash_characteristic_count(hash, *count);
        }
        crate::CharacteristicExpression::Add(left, right) => {
            hash.tag(3);
            hash_characteristic_expression(hash, left);
            hash_characteristic_expression(hash, right);
        }
        crate::CharacteristicExpression::StoredInteger { slot, default } => {
            hash.tag(4);
            hash.u32(u32::from(*slot));
            hash.i64(*default);
        }
        crate::CharacteristicExpression::EntryLifePaid => hash.tag(7),
        crate::CharacteristicExpression::Subtract(left, right) => {
            hash.tag(5);
            hash_characteristic_expression(hash, left);
            hash_characteristic_expression(hash, right);
        }
        crate::CharacteristicExpression::OtherBattlefieldSubtype(subtype) => {
            hash.tag(6);
            hash.bytes(subtype.as_bytes());
        }
    }
}

pub(crate) fn hash_characteristic_count(
    hash: &mut CanonicalHasher,
    count: crate::CharacteristicCount,
) {
    hash.tag(u8::try_from(count.runtime_tag()).expect("stable characteristic count tag"));
}

pub(crate) fn hash_effect_recipient(hash: &mut CanonicalHasher, recipient: crate::EffectRecipient) {
    hash.tag(match recipient {
        crate::EffectRecipient::Target => 1,
        crate::EffectRecipient::AnnouncedTargets => 19,
        crate::EffectRecipient::Source => 2,
        crate::EffectRecipient::OtherCreatures => 16,
        crate::EffectRecipient::GrantingSourceController => 17,
        crate::EffectRecipient::TriggerEventObject => 18,
        crate::EffectRecipient::AttachedObject => 3,
        crate::EffectRecipient::AbilityController => 4,
        crate::EffectRecipient::AllPlayers => 14,
        crate::EffectRecipient::NotAbilityController => 15,
        crate::EffectRecipient::OpponentsOfAbilityController => 13,
        crate::EffectRecipient::SubjectController => 5,
        crate::EffectRecipient::TriggerEventPlayer => 6,
        crate::EffectRecipient::ActivePlayer => 7,
        crate::EffectRecipient::TargetController => 8,
        crate::EffectRecipient::AdditionalCostObject => 9,
        crate::EffectRecipient::ChosenPlayer { .. } => 10,
        crate::EffectRecipient::ResolutionObject { .. } => 11,
        crate::EffectRecipient::TargetCannotBePreventedOrRedirectedIfCreature => 12,
    });
    if let crate::EffectRecipient::ChosenPlayer { slot } = recipient {
        hash.u32(u32::from(slot));
    } else if let crate::EffectRecipient::ResolutionObject { index } = recipient {
        hash.u32(u32::from(index));
    }
}

pub(crate) fn hash_keyword_constraint(
    hash: &mut CanonicalHasher,
    constraint: Option<crate::KeywordConstraint>,
) {
    match constraint {
        None => hash.tag(0),
        Some(crate::KeywordConstraint::Required(keyword)) => {
            hash.tag(1);
            hash.i64(keyword.runtime_tag());
        }
        Some(crate::KeywordConstraint::Excluded(keyword)) => {
            hash.tag(2);
            hash.i64(keyword.runtime_tag());
        }
    }
}

pub(crate) fn hash_permanent_selector(
    hash: &mut CanonicalHasher,
    selector: &crate::PermanentSelector,
) {
    match selector {
        crate::PermanentSelector::CardTypes(types) => {
            hash.tag(1);
            hash_permanent_types(hash, types);
        }
        crate::PermanentSelector::CardTypesAtMostManaValue(types, maximum) => {
            hash.tag(4);
            hash_permanent_types(hash, types);
            hash.u32(*maximum);
        }
        crate::PermanentSelector::CardTypesWithoutColor(types, color) => {
            hash.tag(3);
            hash_permanent_types(hash, types);
            hash_mana_color(hash, *color);
        }
        crate::PermanentSelector::BasicLandTypes(subtypes) => {
            hash.tag(2);
            hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash_basic_land_type(hash, *subtype);
            }
        }
    }
}

pub(crate) fn hash_static_power_toughness(
    hash: &mut CanonicalHasher,
    power: i64,
    toughness: i64,
    selector: &crate::StaticPermanentSelector,
    keyword: Option<crate::GrantedKeyword>,
) {
    hash.i64(power);
    hash.i64(toughness);
    hash_static_selector(hash, selector);
    match keyword {
        Some(keyword) => {
            hash.bool(true);
            hash.i64(keyword.runtime_tag());
        }
        None => hash.bool(false),
    }
}

pub(crate) fn hash_add_mana_outputs(
    hash: &mut CanonicalHasher,
    choices: &[Vec<crate::ManaColor>],
    controller_mana: bool,
) {
    if let Some((colors, amount)) = crate::ability_spec::uniform_mana_outputs(choices) {
        hash_add_mana(hash, &colors, amount, controller_mana);
        return;
    }
    hash.tag(2);
    hash_len(hash, choices.len());
    for choice in choices {
        hash_len(hash, choice.len());
        for color in choice {
            hash_mana_color(hash, *color);
        }
    }
    hash.bool(controller_mana);
}

pub(crate) fn hash_life_gain(
    hash: &mut CanonicalHasher,
    amount: &crate::NumberExpr,
    recipient: crate::EffectRecipient,
) {
    hash.tag(5);
    super::hash_number(hash, Some(amount));
    super::hash_effect_recipient(hash, recipient);
}

pub(crate) fn hash_set_color(hash: &mut CanonicalHasher, color: crate::ManaColor) {
    hash.tag(13);
    super::hash_mana_color(hash, color);
}

pub(super) fn hash_keyword(
    hash: &mut CanonicalHasher,
    tag: u8,
    keyword: crate::GrantedKeyword,
    recipient: Option<crate::EffectRecipient>,
) {
    hash.tag(tag);
    hash.i64(keyword.runtime_tag());
    if let Some(recipient) = recipient {
        hash_effect_recipient(hash, recipient);
    }
}
