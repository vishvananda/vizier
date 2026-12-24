pub(crate) fn hash_effect_condition(
    hash: &mut CanonicalHasher,
    condition: &crate::EffectCondition,
) {
    match condition {
        crate::EffectCondition::SpellCastDuringOwnMainPhase => {
            hash.tag(255);
            hash.u32(0xadd0);
        }
        crate::EffectCondition::Program(program) => {
            hash.tag(255);
            hash.u32(0x6113_0001);
            super::hash_programs(hash, std::slice::from_ref(program.as_ref()));
        }
        crate::EffectCondition::SourceControllerControlsOwnCommander => hash.tag(46),
        crate::EffectCondition::SourceControllerCelebration => hash.tag(49),
        crate::EffectCondition::SourceControllerHandEmpty => hash.tag(41),
        crate::EffectCondition::SourceEquipped => {
            hash.tag(255);
            hash.u32(0x7f45_5151);
        }
        crate::EffectCondition::SourceControllerHandSizeAtLeast(minimum) => {
            hash.tag(255);
            hash.u32(702_196);
            hash.u32(*minimum);
        }
        crate::EffectCondition::SourcePowerAtLeast(minimum) => {
            hash.tag(255);
            hash.u32(702_197);
            hash.i64(*minimum);
        }
        crate::EffectCondition::SourceControllerLifeAtMost(threshold) => {
            hash.tag(255);
            hash.u32(0xfa70);
            hash.i64(*threshold);
        }
        crate::EffectCondition::SourceControllerGainedLifeThisTurn => hash.tag(47),
        crate::EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(qualifier, minimum) => {
            hash.tag(62);
            hash.tag(qualifier.map_or(0, vizier_content_magic::SpellCastQualifier::tag));
            hash.u32(*minimum);
        }
        crate::EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(minimum) => {
            hash.tag(61);
            hash.u32(*minimum);
        }
        crate::EffectCondition::SourceControllerHasCitysBlessing => hash.tag(27),
        crate::EffectCondition::SourceControllerHasEnduringStory => {
            hash.tag(255);
            hash.u32(702_195);
        }
        crate::EffectCondition::OpponentCountersAtLeast(condition) => {
            hash.tag(30);
            hash.i64(condition.counter.runtime_tag());
            hash.u32(condition.count);
        }
        crate::EffectCondition::SourceCountAtLeast { count, minimum } => {
            hash.tag(45);
            super::hash_characteristic_count(hash, *count);
            hash.u32(*minimum);
        }
        crate::EffectCondition::GiftWasPromised => {
            hash.tag(255);
            hash.u32(0x6749);
        }
        crate::EffectCondition::SpellManaSpentAtLeast { color, minimum } => {
            hash.tag(255);
            hash.u32(0xad01);
            hash.tag(color.map_or(0, crate::ManaColor::runtime_bit));
            hash.u32(*minimum);
        }
        crate::EffectCondition::TriggeringSpellManaSpentAtLeast(minimum) => {
            hash.tag(255);
            hash.u32(0x6f70);
            hash.u32(*minimum);
        }
        crate::EffectCondition::SpellWasKicked => hash.tag(24),
        crate::EffectCondition::SpellProwlPaid => {
            hash.tag(255);
            hash.u32(702_076);
        }
        crate::EffectCondition::SpellUsedTeamwork => {
            hash.tag(255);
            hash.u32(70194);
        }
        crate::EffectCondition::Not(condition) => {
            hash.tag(7);
            hash_effect_condition(hash, condition);
        }
        crate::EffectCondition::AbilityActivationsThisTurnAtLeast(minimum) => {
            hash.tag(1);
            hash.u32(*minimum);
        }
        crate::EffectCondition::ObjectAttackedThisTurn => hash.tag(2),
        crate::EffectCondition::ObjectCouldAttackThisTurn => hash.tag(59),
        crate::EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep => hash.tag(13),
        crate::EffectCondition::ControllerControlsCreaturePowerAtLeast(threshold) => {
            hash.tag(40);
            hash.i64(*threshold);
        }
        crate::EffectCondition::ControllerDistinctCreaturePowersAtLeast(count) => {
            hash.tag(42);
            hash.i64(*count);
        }
        crate::EffectCondition::CreaturesDiedThisTurn => hash.tag(17),
        crate::EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn => hash.tag(44),
        crate::EffectCondition::VoidCondition => {
            hash.tag(255);
            hash.u32(0x7601);
        }
        crate::EffectCondition::ObjectDidNotAttackThisTurn => hash.tag(3),
        crate::EffectCondition::ObjectDealtDamageToOpponentThisTurn => hash.tag(19),
        crate::EffectCondition::TargetHasKeyword(keyword) => {
            hash.tag(20);
            hash.u32(
                u32::try_from(keyword.runtime_tag()).expect("granted keyword runtime tag fits u32"),
            );
        }
        crate::EffectCondition::ObjectContinuouslyControlledBySinceTurnStart { player } => {
            hash.tag(4);
            super::hash_effect_recipient(hash, *player);
        }
        crate::EffectCondition::ObjectInRegion { object, region } => {
            hash.tag(5);
            super::hash_effect_recipient(hash, *object);
            super::hash_region_kind(hash, *region);
        }
        crate::EffectCondition::ObjectSetNonEmpty(selector) => {
            hash.tag(6);
            hash_object_set_selector(hash, selector);
        }
        crate::EffectCondition::ObjectSetCountAtLeast { selector, count } => {
            hash.tag(26);
            hash_object_set_selector(hash, selector);
            hash.u32(*count);
        }
        crate::EffectCondition::AttachedObjectIsBasicLand(land_type) => {
            hash.tag(14);
            super::types::hash_basic_land_type(hash, *land_type);
        }
        crate::EffectCondition::AttachedObjectHasColor(color) => {
            hash.tag(56);
            super::hash_mana_color(hash, *color);
        }
        crate::EffectCondition::AttachedObjectControllerControlsAnother(kind) => {
            hash.tag(57);
            super::hash_permanent_type(hash, *kind);
        }
        crate::EffectCondition::AttachedObjectHasPermanentType(permanent_type) => {
            hash.tag(55);
            super::hash_permanent_type(hash, *permanent_type);
        }
        crate::EffectCondition::AttachedObjectHasOtherAura => hash.tag(56),
        crate::EffectCondition::ResolutionObjectMatches(selector) => {
            hash.tag(50);
            hash_object_set_selector(hash, selector);
        }
        crate::EffectCondition::ResolutionObjectHasSubtype(subtype) => {
            hash.tag(8);
            hash.bytes(subtype.as_bytes());
        }
        crate::EffectCondition::AdditionalCostObjectHasPermanentType(permanent_type) => {
            hash.tag(9);
            super::hash_permanent_type(hash, *permanent_type);
        }
        crate::EffectCondition::AdditionalCostObjectHasPermanentSubtype(subtype) => {
            hash.tag(16);
            hash.bytes(subtype.as_bytes());
        }
        crate::EffectCondition::TargetIsGreenCreature => hash.tag(10),
        crate::EffectCondition::TargetHasColor(color) => {
            hash.tag(23);
            super::hash_mana_color(hash, *color);
        }
        crate::EffectCondition::SourceControllerIsActivePlayer => hash.tag(11),
        crate::EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor => hash.tag(12),
        crate::EffectCondition::OpponentControlsPermanent { color } => {
            hash.tag(13);
            super::hash_mana_color(hash, *color);
        }
        crate::EffectCondition::ObjectIsTapped => hash.tag(14),
        crate::EffectCondition::ObjectIsSuspected => hash.tag(43),
        crate::EffectCondition::SourceCounterCountAfterChangeAtLeast { .. }
        | crate::EffectCondition::AttachedObjectCounterCountAtLeast { .. }
        | crate::EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast { .. }
        | crate::EffectCondition::SourceCounterCountExact { .. }
        | crate::EffectCondition::SourceCounterCountAtLeast { .. } => {
            hash_counter_condition(hash, condition);
        }
        crate::EffectCondition::SourceControllerControlsSnowLand => hash.tag(21),
        crate::EffectCondition::SourceControllerGraveyardFilteredCountAtLeast {
            minimum,
            filter,
        } => {
            hash.tag(60);
            hash.u32(*minimum);
            match filter {
                crate::GraveyardCardFilter::Types(types) => {
                    hash.tag(0);
                    hash.tag(types.iter().fold(0, |bits, ty| bits | ty.runtime_bit()));
                }
                crate::GraveyardCardFilter::Subtype(name) => {
                    hash.tag(1);
                    hash.bytes(name.as_bytes());
                }
            }
        }
        crate::EffectCondition::SourceControllerGraveyardCardCountAtLeast(count) => {
            hash.tag(24);
            hash.u32(*count);
        }
        crate::EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(count) => {
            hash.tag(42);
            hash.u32(*count);
        }
        crate::EffectCondition::SourceControllerGraveyardCardTypesAtLeast(count) => {
            hash.tag(25);
            hash.u32(*count);
        }
        crate::EffectCondition::SourceControllerControlsSnowSwamp => hash.tag(18),
        crate::EffectCondition::SourceControllerMaxSpeed => hash.tag(26),
        crate::EffectCondition::TargetIsSnow => hash.tag(22),
    }
}

/// Counter-count thresholds on the source or its attached object.
fn hash_counter_condition(hash: &mut CanonicalHasher, condition: &crate::EffectCondition) {
    match condition {
        crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
            counter,
            change,
            threshold,
        } => {
            hash.tag(15);
            hash.i64(counter.runtime_tag());
            hash.i64(*change);
            hash.u32(*threshold);
        }
        crate::EffectCondition::AttachedObjectCounterCountAtLeast { counter, threshold } => {
            hash.tag(255);
            hash.u32(0x6c8d);
            hash.i64(counter.runtime_tag());
            hash.u32(*threshold);
        }
        crate::EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast {
            counter,
            change,
            threshold,
        } => {
            hash.tag(58);
            hash.i64(counter.runtime_tag());
            hash.i64(*change);
            hash.u32(*threshold);
        }
        crate::EffectCondition::SourceCounterCountExact { counter, count } => {
            hash.tag(16);
            hash.i64(counter.runtime_tag());
            hash.u32(*count);
        }
        crate::EffectCondition::SourceCounterCountAtLeast { counter, count } => {
            hash.tag(17);
            hash.i64(counter.runtime_tag());
            hash.u32(*count);
        }
        _ => {}
    }
}
