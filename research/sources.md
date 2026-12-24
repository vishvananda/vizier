# Sources, authority, and freshness

Research checked on **2026-08-22** in America/Los_Angeles. The exact downloaded
artifacts are described by `snapshot-manifest.json`; `catalog-summary.json`
describes the parsed corpus.

## Authority order

1. The current [Magic Comprehensive Rules](https://magic.wizards.com/en/rules)
   govern game mechanics. Its introduction calls it the ultimate authority for
   competitive gameplay. Rule 101 contains the golden rules, including that
   card text overrides only the rule it contradicts and that “can't” beats
   “can.”
2. Current Oracle wording is authoritative for a card. CR 108.1 points to the
   [Gatherer card database](https://gatherer.wizards.com/) for that wording.
3. Card-specific rulings explain applications of the rules. The local bulk
   ruling snapshot labels each row `wotc` or `scryfall`; those labels must be
   retained. A ruling is evidence for a conformance test, not a replacement
   for a numbered rule.
4. The [Magic Tournament Rules](https://wpn.wizards.com/en/rules-documents)
   govern sanctioned match structure, communication, shortcuts, loops, and
   format policy. They should be a policy module outside the game-state
   transition kernel unless the Comprehensive Rules explicitly defer to them.
5. Banned lists and format definitions are live policy. The official
   [Banned and Restricted page](https://magic.wizards.com/en/banned-restricted-list)
   is therefore versioned separately from mechanics and card definitions.

When sources appear to conflict, record the CR effective date, Oracle snapshot
timestamp, and the exact disputed texts. Do not “resolve” a contradiction by
silently encoding a forum answer or old printed wording.

## Pinned primary material

| Material | Version used | Local handling |
|---|---:|---|
| [Comprehensive Rules TXT](https://media.wizards.com/2026/downloads/MagicCompRules%2020260819.txt) | Effective 2026-08-07 | Full ignored snapshot; SHA-256 in manifest |
| [Comprehensive Rules PDF](https://media.wizards.com/2026/downloads/MagicCompRules%2020260807.pdf) | Effective 2026-08-07 | Link only; TXT is machine-readable input |
| [Tournament Rules PDF](https://media.wizards.com/ContentResources/WPN/MTG_MTR_2026_Feb27_EN.pdf) | Published 2026-02-27 | Full ignored snapshot; SHA-256 in manifest |
| [Wizards rules landing page](https://magic.wizards.com/en/rules) | Checked 2026-08-22 | Canonical current-release discovery page |
| [WPN documents page](https://wpn.wizards.com/en/rules-documents) | Checked 2026-08-22 | Canonical current-policy discovery page |
| [Scryfall bulk manifest](https://api.scryfall.com/bulk-data) | Snapshot timestamps in manifest | Discovers the `default_cards`, `oracle_cards` and `rulings` JSONL gzip files |

The August rules include newer object layouts and mechanics such as Omen,
Station, Preparation, Warp, Infinity, Paradigm, and Power-up. An implementation
based on an older remembered keyword list is not current enough.

## Card corpus

Gatherer is the authority named by CR 108.1, but it does not offer a supported
bulk interface suitable for build tooling. Vizier uses Scryfall's bulk export as
a reproducible Oracle mirror. The API's own description says `oracle_cards`
contains one representative object per Oracle ID. The current endpoint exposes
`jsonl_download_uri` gzip files; consumers must not assume the historical
single-JSON-array shape.

The pinned card source contains 39,415 unique Oracle IDs, and the rulings
snapshot of 2026-12-24 contains 80,941 rows. All rows were parsed, Oracle IDs
were unique, and every ruling foreign key resolved. See `card-data.md` for the
exact scope of “every card.”

Scryfall asks bulk consumers not to crawl individual card endpoints, to send a
descriptive `User-Agent` and `Accept` header, and to stay below 10 requests per
second for ordinary API use. The sync script makes one manifest request and one
download for each bulk file that it refreshes.

## Networking and security sources

- [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html) defines WebSocket
  handshakes, subprotocol negotiation, Origin, framing, Ping/Pong, and Close.
- [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446.html) defines TLS 1.3.
- [RFC 8949](https://www.rfc-editor.org/rfc/rfc8949.html) defines CBOR and its
  deterministic encoding rules.
- The [OWASP WebSocket Security Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html)
  covers Origin allowlists, message validation and limits, rate limiting,
  heartbeats, backpressure, session expiry, and sensitive-data-safe logging.

These sources support transport choices only. They do not define application
ordering, idempotency, secret-state projection, or match recovery; Vizier must
specify those explicitly.

## Redistribution and attribution

Wizards' [Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy)
says Wizards IP remains Wizards property and warns that verbatim reposting is
not itself fan content. For that reason the complete Wizards documents and bulk
card data are downloaded locally but ignored by Git. Before any public release,
review the then-current Wizards policy and Scryfall API terms, include required
unofficial-content and attribution notices, and obtain legal advice for any
commercial use. Card images are not part of this corpus.

## Refresh procedure

1. Check both Wizards landing pages for a newer effective document and update
   `STATIC_SOURCES` if needed.
2. Run `python3 scripts/sync_research.py refresh` to fetch atomically and
   regenerate provenance and coverage.
3. Run `python3 scripts/sync_research.py verify` from a clean process.
4. Diff CR numbered rules, Oracle characteristics, and rulings independently.
5. Reject a cardpack release until removed/changed rules are triaged, curated
   hard cases still resolve, and every supported script recompiles.
6. Give new matches the new tuple `(rules release, cardpack hash, format-policy
   hash)`; never change that tuple under a running or replayed match.
