//! Permissions to play cards and keyword costs: each test states an accepted
//! reading and near readings that must still refuse.
use super::context::NodeCapability;
use super::tests::audit;

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_player_who_saw_a_face_down_card_is_permitted_to_play_it() {
    lowers(
        "Sorcery",
        "Search target opponent's library for a card and exile it face down. Then that player shuffles. You may play that card for as long as it remains exiled.",
    );
    lowers(
        "Creature \u{2014} Human",
        "At the beginning of your upkeep, exile the top card of your library face down. You may look at and play that card this turn.",
    );
    // No instruction lets the player look (rule 406.3b).
    refuses(
        "Creature \u{2014} Human",
        "At the beginning of your upkeep, exile the top card of your library face down. You may play that card this turn.",
        NodeCapability::Engine("permission for a face down card that its player may not see"),
    );
}
