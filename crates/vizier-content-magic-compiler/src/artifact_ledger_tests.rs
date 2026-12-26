//! The ID ledger keeps a release's rows where an earlier release put them.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::content_parts::{
    FragmentInput, MatchParts, PartsError, ProducedRelease, ShardInput, check_release,
    load_match_content, produce_release, reassemble_release, release_files,
};

const SLICE: &str = include_str!("../../../fixtures/cards/vertical-slice.jsonl");
const TOKEN_MAKER: &str = r#"{"oracle_id":"5b2364d7-a811-4595-a1b4-224c70555ffa","name":"Raise the Alarm","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Create two 1/1 white Soldier creature tokens.","keywords":[],"produced_mana":null}"#;
/// Sorts before every other card, so a positional link moves all of them. It
/// shares its Oracle prefix with one card of the slice.
const ADDED: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Second Alarm","layout":"normal","mana_cost":"{2}{G}","type_line":"Instant","oracle_text":"Create a 2/2 green Bear creature token.","keywords":[],"produced_mana":null}"#;
const OTHER: &str = r#"{"oracle_id":"ffffffff-0000-4000-8000-000000000002","name":"Third Alarm","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"Create a 1/1 green Elf Warrior creature token.","keywords":[],"produced_mana":null}"#;

const TWO_COLORS: &str = r#"{"oracle_id":"ffffffff-0000-4000-8000-000000000003","name":"Fourth Alarm","layout":"normal","mana_cost":"{G}{W}","type_line":"Sorcery","oracle_text":"Create a 1/1 green and white Elf Warrior creature token.","keywords":[],"produced_mana":null}"#;
/// Its Prowl cost is new to a ledger that reserves the costs of other cards.
const PROWL: &str = r#"{"oracle_id":"ffffffff-0000-4000-8000-000000000004","name":"Late Rogue","layout":"normal","mana_cost":"{6}{U}","type_line":"Creature — Faerie Rogue","oracle_text":"Prowl {4}{U}","power":"3","toughness":"2","keywords":["Prowl"],"produced_mana":null}"#;

fn corpus(added: &[&str]) -> String {
    let mut corpus = format!("{}\n{TOKEN_MAKER}\n", SLICE.trim_end());
    for card in added {
        corpus.push_str(card);
        corpus.push('\n');
    }
    corpus
}

fn link(source: &str, ledger: Option<&mut IdLedger>) -> LoadedCardPack {
    let rules = default_ruleset().unwrap();
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| crate::compile_oracle_fixture(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = crate::draft_evidence(&cards).unwrap();
    link_cardpack_with_rulesets(
        source,
        &evidence,
        &rules,
        &crate::compiler_ruleset::stable_base_ruleset().unwrap(),
        oracle_fixture_fingerprint(),
        crate::compile_oracle_fixture,
        ledger,
    )
    .unwrap()
}

fn keeps<T: PartialEq + std::fmt::Debug + Clone>(
    old: &vizier_content_magic::CatalogTable<T>,
    new: &vizier_content_magic::CatalogTable<T>,
) {
    for (index, row) in old.indexed() {
        assert_eq!(new.get(index), Some(row), "row {index}");
    }
}

fn assert_keeps_every_row(old: &LoadedCardPack, new: &LoadedCardPack) {
    let (old, new) = (&old.catalog, &new.catalog);
    keeps(&old.cards, &new.cards);
    keeps(&old.faces, &new.faces);
    keeps(&old.abilities, &new.abilities);
    keeps(&old.tokens, &new.tokens);
    keeps(&old.costs, &new.costs);
    keeps(&old.programs, &new.programs);
    keeps(&old.components, &new.components);
    keeps(&old.printings, &new.printings);
}

fn lines(ledger: &IdLedger) -> BTreeSet<String> {
    ledger.to_text().lines().map(str::to_owned).collect()
}

/// The parts of one card load with the ID that the whole release gives it.
fn assert_loads_for_a_match(pack: &LoadedCardPack, release: &ProducedRelease, name: &str) {
    let card = pack.catalog.id_for_name(name).unwrap();
    let oracle_id = &pack.catalog.card(card).unwrap().oracle_id;
    let prefix = u8::from_str_radix(&oracle_id[..2], 16).unwrap();
    let loaded = load_match_content(MatchParts {
        release: release.root,
        descriptor: &release.descriptor,
        core: &release.core,
        roots: &BTreeSet::from([card]),
        shards: &[ShardInput {
            prefix,
            bytes: &release.shards[usize::from(prefix)],
        }],
        fragments: &[FragmentInput {
            oracle_id,
            bytes: &release.fragments[&card],
        }],
    })
    .unwrap();
    assert_eq!(loaded.catalog().card(card), pack.catalog.card(card));
}

#[test]
fn a_new_ledger_holds_the_ids_of_a_link_without_one() {
    let source = corpus(&[]);
    let plain = link(&source, None);
    let mut ledger = IdLedger::default();
    let first = link(&source, Some(&mut ledger));
    assert_eq!(first.catalog, plain.catalog);
    assert!(!ledger.is_empty());
    assert_eq!(IdLedger::parse(&ledger.to_text()).unwrap(), ledger);
    let kept = ledger.clone();
    assert_eq!(link(&source, Some(&mut ledger)).catalog, plain.catalog);
    assert_eq!(ledger, kept);
}

#[test]
fn an_added_card_keeps_every_old_row_and_changes_one_shard() {
    let mut ledger = IdLedger::default();
    let old = link(&corpus(&[]), Some(&mut ledger));
    let old_ledger = ledger.clone();
    let new = link(&corpus(&[ADDED]), Some(&mut ledger));
    assert_eq!(new.catalog.cards.len(), old.catalog.cards.len() + 1);
    assert_keeps_every_row(&old, &new);
    assert!(lines(&old_ledger).is_subset(&lines(&ledger)));
    let positional = link(&corpus(&[ADDED]), None);
    assert_ne!(positional.catalog.cards.get(0), old.catalog.cards.get(0));

    let old = produce_release(&old).unwrap();
    let new = produce_release(&new).unwrap();
    for (card, fragment) in &old.fragments {
        assert_eq!(new.fragments.get(card), Some(fragment), "card {card:?}");
    }
    let old_files = release_files(&old).unwrap();
    let changed = release_files(&new)
        .unwrap()
        .into_iter()
        .filter(|(name, bytes)| old_files.get(name) != Some(bytes))
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    assert_eq!(
        changed,
        ["core.bin", "evidence.bin", "release.bin", "shards/00.bin"]
    );
    check_release(&new).unwrap();
}

/// The whole artifact stores the color order of a one-color token only beside a
/// token of two colors. A fragment must not change with that.
#[test]
fn a_token_of_two_colors_changes_no_old_fragment() {
    let mut ledger = IdLedger::default();
    let old = produce_release(&link(&corpus(&[]), Some(&mut ledger))).unwrap();
    let new = produce_release(&link(&corpus(&[TWO_COLORS]), Some(&mut ledger))).unwrap();
    for (card, fragment) in &old.fragments {
        assert_eq!(new.fragments.get(card), Some(fragment), "card {card:?}");
    }
}

#[test]
fn a_card_whose_program_changes_keeps_its_ids() {
    let mut ledger = IdLedger::default();
    let old = link(&corpus(&[]), Some(&mut ledger));
    let old_ledger = ledger.clone();
    let source = corpus(&[]).replace("deals 3 damage", "deals 4 damage");
    let new = link(&source, Some(&mut ledger));
    assert_eq!(ledger, old_ledger);
    assert_eq!(new.catalog.cards, old.catalog.cards);
    assert_eq!(new.catalog.costs, old.catalog.costs);
    assert_eq!(new.catalog.tokens, old.catalog.tokens);
    let old_programs = old.catalog.programs.indexed().collect::<BTreeMap<_, _>>();
    let new_programs = new.catalog.programs.indexed().collect::<BTreeMap<_, _>>();
    assert!(old_programs.keys().eq(new_programs.keys()));
    let changed = old_programs
        .iter()
        .filter(|(index, program)| new_programs.get(index) != Some(program))
        .count();
    assert_eq!(changed, 1);
}

#[test]
fn a_removed_card_keeps_its_ids_reserved() {
    let mut ledger = IdLedger::default();
    let whole = link(&corpus(&[ADDED]), Some(&mut ledger));
    let whole_ledger = ledger.clone();
    let smaller = link(&corpus(&[]), Some(&mut ledger));
    assert_eq!(ledger, whole_ledger);
    assert!(!smaller.catalog.has_dense_tables());
    assert_keeps_every_row(&smaller, &whole);
    // A release with reserved IDs is admitted and has no whole artifact.
    let release = produce_release(&smaller).unwrap();
    check_release(&release).unwrap();
    assert_loads_for_a_match(&smaller, &release, "Lightning Bolt");
    assert_eq!(reassemble_release(&release), Err(PartsError::LimitExceeded));
    let restored = link(&corpus(&[ADDED]), Some(&mut ledger));
    assert_eq!(restored.catalog, whole.catalog);

    // The costs of a later card come after the reserved ones.
    link(&corpus(&[ADDED, OTHER, TWO_COLORS]), Some(&mut ledger));
    let later = link(&corpus(&[PROWL]), Some(&mut ledger));
    let catalog = &later.catalog;
    let rogue = catalog.id_for_name("Late Rogue").unwrap();
    let face = catalog.card(rogue).unwrap().default_face;
    let cost = catalog.face(face).unwrap().prowl_cost.unwrap();
    assert!(usize::try_from(cost.index()).unwrap() >= catalog.costs.len());
    check_release(&produce_release(&later).unwrap()).unwrap();
}

#[test]
fn two_branches_join_by_one_ledger_and_a_relink() {
    let mut base = IdLedger::default();
    link(&corpus(&[]), Some(&mut base));
    let (mut ours, mut theirs) = (base.clone(), base);
    link(&corpus(&[ADDED]), Some(&mut ours));
    let incoming = link(&corpus(&[OTHER]), Some(&mut theirs));
    assert_eq!(
        incoming.catalog.cards.len(),
        link(&corpus(&[]), None).catalog.cards.len() + 1
    );

    // A textual merge of both ledgers holds one card ID twice.
    let mut merged = ours.to_text();
    for line in theirs.to_text().lines() {
        if !lines(&ours).contains(line) {
            merged.push_str(line);
            merged.push('\n');
        }
    }
    let error = IdLedger::parse(&merged).unwrap_err().to_string();
    assert!(error.contains("card ID"), "{error}");
    assert!(error.contains("card:00000000-0000-4000-8000-000000000001"));
    assert!(error.contains("card:ffffffff-0000-4000-8000-000000000002"));

    // Keep one ledger and link the merged corpus with it.
    let mut joined = ours.clone();
    link(&corpus(&[ADDED, OTHER]), Some(&mut joined));
    assert!(lines(&ours).is_subset(&lines(&joined)));
}
