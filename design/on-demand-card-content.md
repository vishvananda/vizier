# On-Demand Card Content

Status: active

Updated: 2027-01-02

## Implementation progress, October 22

The first native prerequisite for stage 2 is implemented:

- `CatalogTable` can own compact, noncontiguous rows without allocating holes
  or renumbering release-wide IDs. Resident length and index extent are
  separate. Indexed iteration preserves the real IDs; ordinary iteration
  visits only loaded rows. Selection copies only requested rows and does not
  retain the full source table. Appends, copy-on-write edits and program-plan
  caches preserve that namespace.
- `DefinitionCatalog::definition_closure` derives a deterministic typed row
  inventory from a set of declared physical card definitions. It follows
  faces, abilities (including hidden linked follow-ups), alternate/modal/payment
  costs, programs, components, printings, transforming tokens and complete meld
  relations. Shared release tokens and dungeon choices are included. Missing definitions fail closed.
  Deck quantities do not duplicate definitions; the caller forms a set from
  main deck, sideboard and declared outside-game cards.
- Sparse catalog hashes commit to every table's original indices, including
  costs and programs whose rows have no embedded ID. Dense catalogs retain
  their existing hash profile and exact artifact bytes.
- The whole-pack loader and encoder continue to require dense catalogs.
  Both typed `CardPack` constructors also refuse sparse rows before building
  their existing dense execution caches, including prefix-extension admission.
  Sparse storage alone does not authorize a runtime catalog, change the
  whole-pack format, or make a match load less content yet.

`cargo run -p vizier-content-magic --example catalog_closure -- PACK DEFINITION_ID...`
reports full and selected definition counts. This is a cold producer diagnostic,
not a match loader or a measurement of WASM heap capacity.

The supported pack is a release directory now:
`fixtures/cardpacks/supported-playtest/`. The measurements below come from the
earlier single file. In that release Beta White Weenie including its
sideboard has 20 distinct physical card definitions. Its planned closure is:

| Rows | Whole release | Selected closure |
| --- | ---: | ---: |
| Cards | 7,457 | 24 |
| Faces | 7,585 | 24 |
| Abilities | 9,452 | 67 |
| Programs | 11,339 | 68 |
| Costs | 10,884 | 187 |
| Tokens | 157 | 157 |

The four extra card definitions are shared dungeon choices. These counts
demonstrate reachability selection, not a measured reduction of a running
engine's heap. The current consumer still loads the whole release.

The native content portion of stage 2 now also has a dual-output producer and
loader in `vizier_content_magic::content_parts`:

- One admitted link result produces an unchanged whole artifact, a versioned
  core, per-card definition fragments, 256 Oracle-prefix index shards, and a
  cold coverage archive. A small release descriptor commits every part with
  domain-separated hashes. Registries/ruleset/names appear only in the core.
- The match decoder checks the expected release root before decoding rows,
  requires exactly the declared root fragments and necessary shard proofs,
  merges only resident rows, rejects conflicting or unrelated rows, rebuilds
  sparse lookup indexes, and runs ordinary reference, ability, program and
  text validation. Original release IDs remain unchanged.
- The core retains all shared tokens/dungeons, conservative release-wide flags
  and unreferenced cost/program rows needed for exact legacy reconstruction.
  The latter accounts for one additional program in the measured starter
  load (69 resident versus 68 directly reachable).
- Reassembling all 7,457 fragments restores coverage and reproduces the
  original single pack file byte for byte. Sparse loads preserve
  special-layout and dungeon text. The dungeon renderer now appends temporary
  programs at index extent rather than resident count.
- The legacy whole-pack and compiler assembly/admission paths keep their
  dense-only contract. `LoadedMatchContent` is native content admission
  evidence, not a published `CardPack`, game-create identity, or public bot
  hypothesis pool.

`cargo run -p vizier-content-magic --example content_parts -- produce PACK DIRECTORY`
writes an isolated experiment and requires exact whole-artifact parity first.
`full PACK` loads the old artifact. `match DIRECTORY ORACLE_ID...` reads only
its descriptor, core, needed index shards and named fragments; pass the exact
setup definition IDs in comma-separated `VIZIER_EXPERIMENT_ROOTS`. Match mode
does not read the whole artifact, the producer's diagnostic index, or coverage.
This directory layout is an offline experiment, not the final CDN contract.

Native memory experiment, October 22, macOS x86_64, debug example executable,
three separate process runs per mode, `/usr/bin/time -l` maximum RSS:

| Loader | Peak RSS, three runs | Resident cards/programs | Encoded inputs |
| --- | --- | --- | --- |
| Whole artifact | 83.38 / 81.56 / 80.12 MiB | 7,457 / 11,339 | full artifact |
| Starter closure | 16.23 / 16.11 / 16.18 MiB | 24 / 69 | 913,076 bytes |

The core is 847,613 bytes; the root descriptor is 8,304 bytes. Peak native
process RSS falls about 80% for this fixture ([raw measurements](on-demand-native-memory-20261022.json)). This is not retained Rust heap
accounting, a full simulated match measurement, or a WASM linear-memory result.
The current game consumer still loads the whole release.

Remaining stage 2: integrate an admitted closure with keyed runtime caches and
`CardPack::from_parts`, derive exact roots from main/sideboard/outside-game
setup, bind release/closure identities, and prove full action/event/state parity
(header aside). Private bot hypotheses must load from the public release pool;
they must not infer an opponent's actual deck from a private match closure.
Profile one supports official Oracle identities; authored local identities
remain on the legacy loader until their release-index profile is specified.
The core preserves the existing release name registry. The publish-time link
must include **all** Oracle names before a consumer switch, as decided below.

### The supported pack on disk

The supported pack is the release directory
`fixtures/cardpacks/supported-playtest/`. No limit of the whole artifact
applies to it, and one new card changes few rows. It holds:

- `release.bin`, `core.bin`, `evidence.bin` and `shards/00.bin` to
  `shards/ff.bin`: the release;
- `ledger.txt`: the ID of each published row and name. A removed row leaves its
  ID reserved, so the tables of a release may have gaps;
- `cards.evidence`: the card evidence that the build reads.

`scripts/update-supported-playtest.sh` writes it, and `--check` rebuilds and
compares it. A directory without its ledger is refused.

There is one loader in each language. In Rust, `CardPack::load(path, cards)`
takes an artifact or a release directory; with Oracle IDs it loads only their
closure. `content_parts::load_pack` and `load_pack_cards` do the same below the
engine. `cardpack` commands and `vizier-compliance-adapter --oracle-pack` accept
a directory wherever they accept a pack. In Python,
`scripts/supported_pack.py` gives the path and the card list. The set packs and
the small packs stay single artifacts. `PreparedMtgCompiler` takes one whole
artifact, so it cannot take a release above the artifact limits.

### The content of one match in one file

A host without a file system cannot read the release directory. It gives the
engine one byte string, the match content file, and `CardPack::from_content`
takes that file or a whole artifact. `content_parts::match_file(release, cards)`
writes it from Oracle IDs in any order.

The file starts with the magic `VZMATCH1`. Every number in it is a
little-endian `u32`, and a section is a length and its bytes:

1. the descriptor section and the core section. These bytes are the same for
   every match of a release, so a host keeps them once;
2. a count of index shards, and for each its prefix byte and its section;
3. a count of fragments, and for each its Oracle ID and its section.

A host can therefore assemble the file without an engine. It writes the shared
head, the needed shards in prefix order, and the fragments in Oracle ID order.
The loader makes the same checks as for the directory, and refuses another
order, a repeated card and trailing bytes.

### The public and the private identity of a match

- `CardPack::canonical_hash` is the release root. It is the same for every
  match of the release. Players, bots, decks and create requests use it.
- `CardPack::pinned_hash` is the hash of the closure. Only the state header
  holds it, and no player view may show it: a player who knows it can test a
  guess at the other deck.

Definition, face, ability, name and token IDs are release-wide. They are equal
in every match, so an ID that a player sees means the same card to them.

### The cards that a view names

A client that evaluates its own view must not load the content of the match,
because that content is the other player's deck. It loads the head and the
cards that its view names:

- `vizier_protocol::view_cards(bytes)` lists the card, face and ability IDs in
  an encoded player view or history. The build generates its field table from
  the schema, so a new field cannot be missed.
- A copied or granted ability names a face or an ability whose card the view
  does not name. `content_parts::row_owners(catalog)` gives the card of each
  face and ability of the release. A host publishes that table with the
  release, and it holds no information about a match.

A view may not name a card to a player who cannot know it. That rule is older
than this one, and this loader depends on it.

The stage-1 JSON delivery work remains separate, and a host owns its switch to
match content.
No deployment or stored-game migration is part of these native changes. Do not
relink IDs per match or decode the whole pack and prune it: pruning cannot
recover the WASM linear-memory peak. Existing saved-game runtime tuples remain
pinned until the deliberate stage-3 identity/codec publication.

## Goal

The card corpus is growing from about 1,150 verified cards towards every
paper card, roughly 30,000. The client and engine must load only what a page
or match uses, not the whole corpus at start. This document records how
content loads today, the ceiling the current format hits, and the staged plan
the owner accepted on September 22.

## How content loads today

Measured at `e56145074` with the 1,147-card supported pack.

- **Every page load** fetches `card-manifest.json`, `deck/support.json`,
  `deck/play.json` and `deck/play-presentation.json` (0.59 MB raw, 0.16 MB
  gzip), the thin client wasm (1.4 MB) and the frontend bundle.
- **Service worker install** downloads `local/game-core.wasm` (16.9 MB raw,
  4.2 MB gzip) and `local/cardpack.vzc` (0.94 MB) for every first-time visitor,
  whether or not they play (`web/public/art-cache-sw.js`). The wasm carries a
  3.47 MB name section.
- **Local game start** fetches the whole wasm and pack, SHA-256s the pack and
  instantiates the engine with all of it
  (`web/src/workers/browser-local-game.ts`). A bot or payment search worker
  decodes the pack again. Resuming a saved game re-fetches and re-hashes both
  files on the main thread only to compare hashes.
- **The deckbuilder** loads `catalog.json`, `search.json` and
  `presentation.json` (16.6 MB raw, 5.7 MB gzip). These already cover all
  38,626 Oracle cards; details, printings and legality are lazy 256-way
  shards.
- **Adventure and Puzzles** hash every file in their bundles before the first
  match: about 87 MB and 78 MB, of which about 48 MB is deckbuilder catalogs a
  match never reads.
- **Hosted games:** the thin client receives projections and never loads
  definitions. The game cohort worker bundles the whole pack into its script.
- **Art** is already on demand through the hosted service's art delivery.

## Why the whole pack cannot keep growing

The engine accepts one whole pack (`CardPack::from_artifact`), and the pack is
part of game identity:

- `cardpack_hash` covers the whole artifact and is pinned in the match header
  beside `ruleset_hash`.
- Definition IDs are dense per pack. `build_catalog` numbers cards in oracle-ID
  order, so every added card shifts later IDs. Decks, puzzles, Adventure pools
  and saves store these IDs.
- `ruleset_for_cards` folds every card name and keyword into the ruleset, so a
  subset pack also changes `ruleset_hash`.
- "Name a card" offers every name in the pack, so a smaller pack changes rules
  behaviour.

Linear extrapolation from today's 816 bytes per card:

| Limit | Reached at |
|---|---|
| Capacity budget, 8 MB pack | about 10,000 cards |
| Catalog section, 8 MB (`artifact/codec.rs`) | about 15,400 cards |
| Whole artifact, 16 MB | about 20,500 cards |

A 30,000-card pack (24.5 MB) cannot be encoded. The eager page-load JSON
would grow to 5.1 MB at 10,000 cards and 15.3 MB at 30,000.

Per-set packs are no escape: each is linked separately with its own IDs and
hashes, so a match that mixes sets cannot combine them. Relinking a pack per
deck changes IDs and the ruleset for every match, needs the linker at request
time and shares no cache between matches.

## Owner decisions (September 22)

1. **"Name a card" offers every Oracle name**, as the rules allow. The name
   registry belongs to the release core, not to a match's cards.
2. **Match identity becomes the release root plus the match's card closure.**
   Matches no longer carry a self-contained pack.
3. **Definition IDs become append-only**, as a later stage, so adding cards
   stops breaking puzzles and saves.
4. **A brand-new deck need not be playable offline** at first. A bounded
   "download my decks' cards" mode, like the one art delivery describes, can
   come later.
5. **Strip the wasm name section** from shipped game-core builds (−0.41 MB
   gzip). Symbolized traces come from the unstripped build kept as build
   evidence.
6. **Drop the deckbuilder catalogs from the Adventure and Puzzles runtime
   bundles.**

## Design

Each release is published as a small core plus immutable per-card fragments.
A match loads the core and exactly its own cards.

1. **Release core**, loaded for every match: ruleset capabilities, registries,
   tokens, release-wide flags, the full Oracle name registry and the root of
   the release index. It gets a new format and loader in
   `vizier-content-magic/src/artifact*`, and should stay within 2–3 MB raw at 30,000
   names.
2. **Card fragment**, about 0.8 KB, served immutably from
   `/content/fragments/<hash>`:
   - the card's slice of the linked catalog (card, faces, costs, abilities,
     programs, components, printing) using release-wide IDs, encoded with the
     existing catalog codec;
   - its presentation row, which replaces today's card-manifest entry.

   Coverage stays in build evidence. Unchanged cards stay cached across
   releases; today every publish invalidates the whole pack.
3. **Release index:** 256 oracle-prefix shards mapping oracle ID to definition
   ID and fragment hash. They replace the eager `support.json`, `play.json` and
   card-manifest. The release root is a Merkle root over the core and the
   shards. Definition IDs stay dense within a release until stage 4.
4. **Engine:**
   - `CardPack::from_parts(core, fragments)` builds a sparse catalog and checks
     each fragment's proof against the root.
   - The engine derives the closure from the create request: main deck,
     sideboard, outside-game cards, and tokens from the core. The host must
     supply exactly those fragments.
   - The closure hash is recorded in the header, and `validate_pinned_content`
     rejects any card outside it.
   - Program bands (`catalog_builder.rs` continuous and condition ranges) must
     work over sparse storage.
   - Pack-wide flags are computed release-wide, which is conservative and the
     same for every host.
5. **Game-core ABI** (in the hosted service): load content once and key the resident
   cache by hashes, instead of copying and re-hashing the pack on every miss.
6. **Delivery:**
   - A deterministic "match bundle" endpoint on the frontend worker,
     cacheable at the CDN, with per-fragment fetch as the fallback.
   - `browser-local-db.ts` stores fragments as artifacts.
   - The game cohort fetches fragments from R2 and stores them with the match
     (`cardpack_object_key` already exists) instead of bundling the pack.
7. **Client presentation:** `Content.card()` fills lazily. The hosted client
   fetches presentation only for revealed definitions, never the opponent's
   closure.
8. **Replays, exports and bug reports** embed the core plus the closure's
   fragments instead of the whole pack.

The client wasm, frontend bundle and service worker stay eager. Game-core
moves from service worker install to first local play.

## Staged rollout

- **Stage 0, no identity change.** Owned by the production deploy, after the
  September 22 deploy lands, because it touches the files that deploy ships.
  - The service worker stops downloading game-core and the pack on install.
  - Resume stops re-fetching and re-hashing on the main thread.
  - Runtime asset URLs carry content hashes.
  - Shipped game-core has its name section stripped.
  - Adventure and Puzzles verify only the files a match needs and drop the
    deckbuilder catalogs and shards from their runtime bundles.
- **Stage 1, no engine change.** Shard the page-load JSON (support, play,
  manifest) by oracle prefix and definition ID, and fetch rows on demand.
  This must land before the verified corpus nears 10,000 cards.
- **Stage 2, dual output.** The producer writes the whole `.vzc` and the core
  plus fragments from the same link step. Parity gate: assembling every
  fragment reproduces the whole pack, and closure-loaded matches produce the
  same state hashes, header aside. This must land before the corpus nears
  15,000 cards, where the whole pack stops encoding.
- **Stage 3, switch consumers.** Browser-local play first, then the Puzzles and
  Adventure pins (release root plus closure), then the hosted cohort. Keep
  `from_artifact` for old replays. The header's content identity changes, so
  this carries a state-hash and codec version bump; old games need not keep
  working.
- **Stage 4, append-only IDs.** Definition IDs and registries only grow, so
  adding cards no longer invalidates saved games or puzzles.

An interim for Puzzles and Adventure that needs no engine change: link subset
packs at publish time. Adventure's 406-card pool is about 330 KB against 936
KB. Their IDs and pins change, which Adventure's between-encounter content
update already handles.

## Risks

- **Two hash meanings already exist.** The header's `cardpack_hash` is a
  content hash of the artifact; browser-local records and replay files use the
  SHA-256 of the file. Name the new release root and closure hashes
  distinctly.
- **Cards entering mid-match** that were never declared (wishes from a
  collection, conjure) are unsupported and must be rejected until designed.
- **Hidden information:** every host must derive the same closure, and the
  client must never fetch the opponent's cards.
- **Many small fetches;** the match bundle endpoint absorbs them.
