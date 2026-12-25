//! Lowering tests for set, history, and replacement forms.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn face_down_look_and_play_permissions_lower_and_unseen_still_refuses() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Exile the top two cards of target opponent's library face down. You may look at and \
             play those cards for as long as they remain exiled.",
        ),
        (
            "Creature — Nightmare",
            "Whenever this creature mutates, exile the top card of each opponent's library face \
             down. You may look at and play those cards for as long as they remain exiled.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }

    // Without permission to look at the face-down cards, the controller may
    // not play them (rule 406.3b).
    let unseen = refusals(
        "Sorcery",
        "Exile the top two cards of target opponent's library face down. You may play those \
         cards for as long as they remain exiled.",
    );
    assert!(
        unseen
            .iter()
            .any(|row| row.contains("permission for a face down card that its player may not see")),
        "{unseen:?}"
    );
}
