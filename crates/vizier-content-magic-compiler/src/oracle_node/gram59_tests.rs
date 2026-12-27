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

/// Rule 510.1c: the printed sentence of the rule that moves the damage
/// assignment to the defending player lowers by nodes.
#[test]
fn a_defender_that_assigns_damage_lowers() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(
        "Enchantment",
        "Rather than the attacking player, you assign the combat damage of each creature attacking you. You can divide that creature's combat damage as you choose among any of the creatures blocking it.",
    );
    let (path, card) = grammar.compile_with_path(&input, &rules);
    assert_eq!(path, super::CompilePath::Node);
    assert!(card.is_ok());
}
