//! The new static permission appends a tag without reusing a merged tag.
use crate::{RestrictionKind, ValueType};

pub(super) fn assert_contract() {
    let kind = RestrictionKind::AllowControllerIgnoreAttachedRestrictions;
    assert_eq!(kind.tag(), 119);
    assert_eq!(RestrictionKind::from_tag(119), Some(kind));
    assert_eq!(kind.inputs(), &[ValueType::Int]);
    let party = RestrictionKind::SelfSpellCostReductionPerPartyCreature;
    assert_eq!(party.tag(), 123);
    assert_eq!(RestrictionKind::from_tag(123), Some(party));
    assert_eq!(party.inputs(), &[ValueType::Int]);
    assert_eq!(
        party.required_capability(),
        Some(crate::Capability::CostCalculation)
    );
    let required_block = RestrictionKind::MustBeBlockedIfAble;
    assert_eq!(required_block.tag(), 124);
    assert_eq!(RestrictionKind::from_tag(124), Some(required_block));
    assert!(required_block.inputs().is_empty());
    let tapped = RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature;
    assert_eq!(tapped.tag(), 125);
    assert_eq!(RestrictionKind::from_tag(125), Some(tapped));
    assert_eq!(tapped.inputs(), &[ValueType::Int]);
    let graveyard = RestrictionKind::SelfSpellCostReductionPerGraveyardCreature;
    assert_eq!(graveyard.tag(), 129);
    assert_eq!(RestrictionKind::from_tag(129), Some(graveyard));
    assert_eq!(graveyard.inputs(), &[ValueType::Int]);
    assert_eq!(
        graveyard.required_capability(),
        Some(crate::Capability::CostCalculation)
    );

    let assignment = RestrictionKind::MayAssignCombatDamageAsUnblocked;
    assert_eq!(assignment.tag(), 126);
    assert_eq!(RestrictionKind::from_tag(126), Some(assignment));
    assert_eq!(assignment.inputs(), &[]);
    let gain = RestrictionKind::PlayersCantGainLife;
    assert_eq!(gain.tag(), 132);
    assert_eq!(RestrictionKind::from_tag(132), Some(gain));
    assert!(gain.inputs().is_empty());
    let protection = RestrictionKind::AuraSacrificeForIndestructible;
    assert_eq!(protection.tag(), 133);
    assert_eq!(RestrictionKind::from_tag(133), Some(protection));
    assert!(protection.inputs().is_empty());
    let block_tax = RestrictionKind::CantBlockUnlessControllerPays;
    assert_eq!(block_tax.tag(), 134);
    assert_eq!(RestrictionKind::from_tag(134), Some(block_tax));
    assert_eq!(block_tax.inputs(), &[ValueType::Int]);
    assert_eq!(block_tax.required_capability(), None);

    for (kind, tag) in [
        (RestrictionKind::OpponentsMustChooseFlagbearer, 135),
        (RestrictionKind::CantAttackSourceController, 136),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(RestrictionKind::from_tag(tag), Some(kind));
        assert!(kind.inputs().is_empty());
    }
    let evasion = RestrictionKind::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent;
    assert_eq!(evasion.tag(), 137);
    assert_eq!(RestrictionKind::from_tag(137), Some(evasion));
    assert!(evasion.inputs().is_empty());
    assert_eq!(RestrictionKind::AssignCombatDamageUsingToughness.tag(), 138);
    assert_eq!(
        RestrictionKind::from_tag(138),
        Some(RestrictionKind::AssignCombatDamageUsingToughness)
    );
    let attack = RestrictionKind::AttacksAttachedControllerEachCombatIfAble;
    assert_eq!(attack.tag(), 139);
    assert_eq!(RestrictionKind::from_tag(139), Some(attack));
    assert!(attack.inputs().is_empty());
    assert_eq!(attack.required_capability(), None);
    assert_eq!(
        RestrictionKind::from_tag(140),
        Some(RestrictionKind::EnchantedCreatureWouldDieReturnToHand)
    );
    assert_eq!(
        RestrictionKind::from_tag(141),
        Some(RestrictionKind::ExileInstantOrSorceryCardsInsteadOfGraveyard)
    );
    assert_eq!(
        RestrictionKind::from_tag(144),
        Some(RestrictionKind::ProtectionFromInstants)
    );
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
}
