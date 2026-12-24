//! Entry copies: the pool is an ordinary object set and the exceptions are
//! the changes of a token copy.

use crate::gather::Gather as _;
use vizier_content_magic::token_copy_program::CopyChange;
use vizier_content_magic::{EntryCopyZone, EntryInput, StaticOperation, decode_static_operation};
use vizier_rules::ObjectPredicate;

use super::tests::audit;
use super::{NodeAbility, NodeCapability};
use crate::{PermanentType, TokenSpec};

/// The one entry copy of a creature card with this text.
fn copy(text: &str) -> (vizier_content_magic::EntryCopyPool, Vec<TokenSpec>) {
    let audits = audit("Creature — Shapeshifter", text);
    let [ability] = audits.as_slice() else {
        panic!("{text}: one ability: {audits:?}");
    };
    let Some(NodeAbility::Replacement(node)) = &ability.lowered else {
        panic!("{text}: {audits:?}");
    };
    let Ok(StaticOperation::EntersAsCopy {
        pool,
        copy_colors: true,
        retain_companion_ability: false,
        changes: _,
    }) = decode_static_operation(&node.program)
    else {
        panic!("{text}: not a canonical entry copy");
    };
    (pool, node.tokens.clone())
}

fn creatures() -> ObjectPredicate {
    ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit())
}

#[test]
fn pools_are_ordinary_object_sets() {
    let (pool, tokens) =
        copy("You may have this creature enter as a copy of any creature card in a graveyard.");
    assert_eq!(pool.zone, EntryCopyZone::Graveyards);
    assert_eq!(pool.predicate, Some(creatures()));
    assert!(tokens.is_empty());

    let (pool, _) = copy("You may have this creature enter as a copy of a creature you control.");
    assert_eq!(pool.zone, EntryCopyZone::Battlefield);
    assert!(pool.inputs.contains(&EntryInput::Controller), "{pool:?}");

    let (pool, _) =
        copy("You may have this creature enter as a copy of any Ally creature on the battlefield.");
    assert_eq!(pool.subtype_names(), ["Ally"]);
}

#[test]
fn exceptions_are_token_copy_changes() {
    let (_, tokens) = copy(
        "You may have this creature enter as a copy of any creature on the battlefield, except it's 7/7.",
    );
    let [token] = tokens.as_slice() else {
        panic!("one definition: {tokens:?}");
    };
    assert_eq!(token.copy_changes, [CopyChange::SetPowerToughness]);
    assert_eq!((token.power, token.toughness), (7, 7));

    let (_, tokens) = copy(
        "You may have this creature enter as a copy of any creature on the battlefield, except it's a Spirit in addition to its other types.",
    );
    let [token] = tokens.as_slice() else {
        panic!("one definition: {tokens:?}");
    };
    assert_eq!(token.copy_changes, [CopyChange::AddCreatureTypes]);
    assert_eq!(token.subtypes, ["Spirit"]);

    let (pool, tokens) = copy(
        "You may have this creature enter as a copy of any creature card in a graveyard, except it's a 4/4 black Zombie in addition to its other colors and types.",
    );
    assert_eq!(pool.zone, EntryCopyZone::Graveyards);
    let [token] = tokens.as_slice() else {
        panic!("one definition: {tokens:?}");
    };
    assert_eq!(
        token.copy_changes,
        [
            CopyChange::AddCreatureTypes,
            CopyChange::AddColors,
            CopyChange::SetPowerToughness,
        ]
    );
}

fn refused(type_line: &str, text: &str) -> Vec<NodeCapability> {
    let audits = audit(type_line, text);
    let capabilities = audits
        .iter()
        .flat_map(|ability| ability.refusals.iter())
        .map(|refusal| refusal.capability)
        .gather::<Vec<_>>();
    assert!(!capabilities.is_empty(), "{text}: {audits:?}");
    capabilities
}

#[test]
fn operands_without_an_exact_reading_refuse() {
    // A copy that can be an Aura needs a host (303.4f).
    let capabilities = refused(
        "Creature — Shapeshifter",
        "You may have this creature enter as a copy of any nonland permanent on the battlefield.",
    );
    assert!(capabilities.contains(&NodeCapability::Engine("copy host")));
    refused(
        "Enchantment",
        "You may have this enchantment enter as a copy of any artifact or enchantment on the battlefield.",
    );
}

/// Rules 305.1 and 614.12a: a land that is played is offered its copy, and an
/// X of the spell counts the counters of the entry.
#[test]
fn a_played_land_and_an_x_entry_take_their_copy() {
    for (type_line, text) in [
        (
            "Land",
            "You may have this land enter tapped as a copy of any land on the battlefield.",
        ),
        (
            "Creature — Shapeshifter",
            "You may have this creature enter as a copy of any creature on the battlefield, except it enters with X additional +1/+1 counters on it.",
        ),
    ] {
        let audits = audit(type_line, text);
        assert!(
            audits.iter().all(super::AbilityAudit::admitted),
            "{text}: {audits:?}"
        );
    }
}
