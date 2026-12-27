use vizier_rules::{
    GrantMana, PlayActions, PlayFrequency, PlayPermission, PlayPermissionCards, PlayTerms,
    PlayWindow, PlayZone, RecordOwner,
};

/// Rules 108.3 and 607.2a: the tags keep the owner beside the record, and a
/// tag that names no permission is refused.
#[test]
fn a_record_permission_keeps_the_owner_of_the_cards_in_its_tags() {
    let permission = |owner, mana| PlayPermission {
        zone: PlayZone::Exile,
        cards: PlayPermissionCards::ExiledWith(owner),
        actions: PlayActions::LandsAndSpells,
        frequency: PlayFrequency::Unlimited,
        window: PlayWindow::AnyTurn,
        terms: PlayTerms {
            mana,
            ..PlayTerms::NORMAL
        },
    };
    for mana in [GrantMana::Normal, GrantMana::AnyColor, GrantMana::AnyType] {
        let owned = permission(RecordOwner::Permitted, mana);
        assert!(owned.is_supported());
        assert_eq!(PlayPermission::from_tags(owned.tags()), Some(owned));
        assert_ne!(owned.tags(), permission(RecordOwner::Any, mana).tags());
    }
    let mut unknown = permission(RecordOwner::Permitted, GrantMana::Normal).tags();
    unknown[1] = 254;
    assert_eq!(PlayPermission::from_tags(unknown), None);
}
