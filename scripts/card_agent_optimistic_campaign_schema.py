"""Legacy-coordinator structures that keep a campaign tick independent of history.

migrate() adds empty, idempotent structures with plain statements, so it
neither commits nor ends a caller's transaction. create_schema runs it, and so
does every campaign write transaction, because the optimistic pipeline never
runs create_schema on a live coordinator.
"""

# Literal, not imported: a partial index serves only a query that repeats its
# WHERE term exactly, and the owning modules are too heavy for card_agent_store
# to import. Tests pin these to the campaign, intake and transfer constants.
INTENTS = ('campaign-cohort-intended', 'optimistic-intake-intended', 'optimistic-transfer-intended')
CLOSINGS = ('campaign-cohort-completed', 'optimistic-intake-completed',
            'optimistic-transfer-completed', 'campaign-cohort-withdrawn')
LEDGER = 'optimistic_campaign_ledger'


def _kinds(kinds):
    return '(' + ','.join(f"'{kind}'" for kind in kinds) + ')'


def _database(table=''):
    return (f"coalesce(json_extract({table}payload_json,'$.manifest.database'),"
            f"json_extract({table}payload_json,'$.database'))")


def _digest(table=''):
    return f"json_extract({table}payload_json,'$.manifest_digest')"


def migrate(db):
    # One row per campaign: the state its validated events fold to. Every
    # number up to `cohorts` is completed or withdrawn except `open_number`,
    # which is the latest intent while it has neither.
    db.execute(f"""CREATE TABLE IF NOT EXISTS {LEDGER}(
          prefix TEXT PRIMARY KEY,
          approval_event INTEGER NOT NULL REFERENCES events(id),
          approval_digest TEXT NOT NULL,
          cards_charged INTEGER NOT NULL CHECK(cards_charged >= 0),
          cohorts INTEGER NOT NULL CHECK(cohorts >= 0),
          latest_intent INTEGER REFERENCES events(id),
          open_number INTEGER CHECK(open_number IS NULL OR open_number = cohorts),
          last_event INTEGER NOT NULL REFERENCES events(id),
          updated_at TEXT NOT NULL,
          CHECK((cohorts = 0) = (latest_intent IS NULL)))""")
    # Intake intents and their closings, keyed by what the recovery hold
    # compares. Without these the hold parsed every retained manifest.
    db.execute(f"CREATE INDEX IF NOT EXISTS events_intake_intent ON events({_database()},"
               f"entity_type,entity_id,{_digest()}) WHERE event_type IN {_kinds(INTENTS)}")
    db.execute(f"CREATE INDEX IF NOT EXISTS events_intake_closing ON events(entity_type,entity_id,"
               f"{_digest()}) WHERE event_type IN {_kinds(CLOSINGS)}")


def ready(db):
    return db.execute("SELECT COUNT(*) FROM sqlite_master WHERE name IN (?,?,?)",
                      (LEDGER, 'events_intake_intent', 'events_intake_closing')).fetchone()[0] == 3


def pending_intent(db, database):
    """The owner of any intake intent for this staging database that nothing closed, or None.

    Campaign, intake and transfer intents all count, whoever wrote them: an
    interrupted one must be recovered before a campaign admits another cohort.

    An intent carries its whole manifest. On 2026-10-25 that was about 10 MB
    each, and comparing 1,834 intents' digests in SQL read 17 GB, 38 seconds of
    every driver tick, although the index holds the digest: SQLite still reads
    the row. The intent index does cover an intent's id and owner, and events
    never change, so each intent's digest is read once per file and kept.
    """
    file = db.execute('PRAGMA database_list').fetchone()[2]
    # Plain tuples: a caller's row factory (sqlite3.Row) would never equal the closing keys below.
    intents = [tuple(row) for row in db.execute(INTENTS_FOR, (str(database),))]
    # An in-memory database has no name to key a kept digest by.
    known = _DIGESTS.setdefault(file, {}) if file else {}
    unread = [event for event, _, _ in intents if event not in known]
    for start in range(0, len(unread), 500):
        chunk = unread[start:start+500]
        known.update(tuple(row) for row in db.execute(DIGESTS_OF.format(','.join('?'*len(chunk))), chunk))
    closed = {tuple(row) for row in db.execute(CLOSED)}
    for event, entity_type, entity_id in intents:
        # A missing digest matches no closing, as SQL's NULL comparison did.
        if known[event] is None or (entity_type, entity_id, known[event]) not in closed:
            return entity_id
    return None


_DIGESTS = {}
INTENTS_FOR = (f"SELECT id, entity_type, entity_id FROM events WHERE event_type IN {_kinds(INTENTS)} "
               f"AND {_database()}=? ORDER BY id")
DIGESTS_OF = f"SELECT id, {_digest()} FROM events WHERE id IN ({{}})"
CLOSED = f"SELECT entity_type, entity_id, {_digest()} FROM events WHERE event_type IN {_kinds(CLOSINGS)}"
