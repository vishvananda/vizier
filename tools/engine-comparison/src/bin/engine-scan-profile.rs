//! Count rules work and caller-attributed traversal over raw-game transcripts.
//! Instrumented execution is diagnostic; its elapsed time is not speed evidence.
#[expect(
    dead_code,
    reason = "This diagnostic does not generate Cantrip scripts."
)]
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

use std::collections::BTreeMap;
use std::hint::black_box;

use serde_json::{Value, json};
use vizier_magic::state::profile::bench;
use vizier_magic::state::scan_profile::{self, Counts, Record, Site};
use vizier_magic::{ExecutionMode, MagicOutcome};

fn add_counts(totals: &mut BTreeMap<String, u64>, counts: Value) {
    for (name, value) in counts.as_object().expect("counter record") {
        *totals.entry(name.clone()).or_default() += value.as_u64().expect("integer counter");
    }
}

fn add_scan_counts(total: &mut Counts, value: Counts) {
    total.invocations += value.invocations;
    total.rows_visited += value.rows_visited;
    total.end_observed += value.end_observed;
}

fn add_scans(
    records: Vec<Record>,
    ids: &mut BTreeMap<Site, usize>,
    totals: &mut Vec<Record>,
    group: &mut BTreeMap<usize, Counts>,
    command: &mut BTreeMap<usize, Counts>,
) {
    for record in records {
        let id = *ids.entry(record.site).or_insert_with(|| {
            let id = totals.len();
            totals.push(Record {
                site: record.site,
                counts: Counts::default(),
            });
            id
        });
        add_scan_counts(&mut totals[id].counts, record.counts);
        add_scan_counts(group.entry(id).or_default(), record.counts);
        add_scan_counts(command.entry(id).or_default(), record.counts);
    }
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let mut scenario = scenario::Scenario::load();
    scenario.deck_size = args.get(1).map_or(60, |value| value.parse().unwrap());
    let games: u64 = args.get(2).map_or(1, |value| value.parse().unwrap());
    assert!(games > 0);
    let transcript = vizier_driver::prepare(&scenario, ExecutionMode::Search);
    let mut totals = BTreeMap::<String, u64>::new();
    let mut span_counts = BTreeMap::<String, (u64, u64)>::new();
    let mut groups = BTreeMap::<String, BTreeMap<String, u64>>::new();
    let mut commands = vec![BTreeMap::<String, u64>::new(); transcript.commands.len()];
    let mut scan_ids = BTreeMap::new();
    let mut scan_totals = Vec::new();
    let mut scan_groups = BTreeMap::<String, BTreeMap<usize, Counts>>::new();
    let mut scan_commands = vec![BTreeMap::new(); transcript.commands.len()];
    for game in 0..=games {
        let mut engine = transcript.initial.clone();
        for (index, (meta, command)) in transcript.commands.clone().into_iter().enumerate() {
            let description = format!("{command:?}");
            let kind = description.split([' ', '{', '(']).next().unwrap();
            if game != 0 {
                bench::begin();
                scan_profile::begin();
            }
            let outcome = black_box(engine.submit(meta, command));
            engine.experimental_trim_search_history();
            let counters = (game != 0).then(bench::finish_record);
            if game != 0 {
                for (name, _, entries, lookups, _) in bench::spans() {
                    let counts = span_counts.entry(name.to_owned()).or_default();
                    counts.0 += entries;
                    counts.1 += lookups;
                }
            }
            let scans = (game != 0).then(scan_profile::finish);
            assert!(!matches!(
                outcome,
                MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
            ));
            if let Some(counters) = counters {
                add_counts(&mut totals, counters.clone());
                add_counts(groups.entry(kind.to_owned()).or_default(), counters.clone());
                add_counts(&mut commands[index], counters);
                add_scans(
                    scans.expect("counted command"),
                    &mut scan_ids,
                    &mut scan_totals,
                    scan_groups.entry(kind.to_owned()).or_default(),
                    &mut scan_commands[index],
                );
            }
        }
        assert_eq!(engine.state(), transcript.final_engine.state());
    }
    let commands = commands
        .into_iter()
        .enumerate()
        .map(|(index, counts)| {
            json!({"index": index, "command": format!("{:?}", transcript.commands[index].1),
                "counts_total": counts, "scans_total": scan_commands[index]})
        })
        .collect::<Vec<_>>();
    let sites = scan_totals
        .into_iter()
        .enumerate()
        .map(|(id, record)| json!({"id": id, "site": record.site, "counts_total": record.counts}))
        .collect::<Vec<_>>();
    println!("{}", serde_json::to_string_pretty(&json!({
        "note": "Existing rules-work counters and caller-attributed shared-adapter row visits: not a complete scan inventory or timing benchmark. Directory rows exclude vacant slots; separate slot traversals include them. Rows precede caller predicates, and record/instance rows precede live filtering. An end is observed only when the iterator returns None. One warmup game is excluded. Preparation, initial clones, output aggregation and final-state assertions are outside counting. Counts cover submission and normal search-history trimming.",
        "scenario": scenario.name, "deck_size": scenario.deck_size, "games": games,
        "submissions_per_game": transcript.commands.len(), "counts_total": totals,
        "span_counts_total": span_counts,
        "span_counts_note": "Each value is [entries, inclusive memo lookups] across measured games. Nested spans overlap; entries are invocation counts, not sampled cycles or timing evidence.",
        "command_groups_total": groups, "commands": commands,
        "scan_sites": sites, "command_groups_scan_total": scan_groups,
    })).unwrap());
}
