# Card coordinator Worker

This Worker is the remote observation and operator boundary for card
implementation work. Its D1 database is a projection, not a scheduler. A local
coordinator sends idempotent SQLite outbox events and imports append-only
operator requests; model leases, candidates, claims, and epoch transitions
remain authoritative in the local SQLite database. The status page exposes
sets, capabilities, epochs, jobs, and failures behind an operator token.

Validate the Worker, its local D1 migration, duplicate delivery, projection
lag, authenticated page, and request inbox with:

```sh
scripts/check-card-coordinator-worker.sh
```

Before the first hosted deployment, create `vizier-card-coordinator`, replace
the placeholder database ID in `workers/card-coordinator/wrangler.jsonc`, and
set independent random secrets:

```sh
wrangler d1 create vizier-card-coordinator
wrangler secret put CARD_QUEUE_SYNC_TOKEN \
  --config workers/card-coordinator/wrangler.jsonc
wrangler secret put CARD_QUEUE_OPERATOR_TOKEN \
  --config workers/card-coordinator/wrangler.jsonc
wrangler d1 migrations apply QUEUE_DB --remote \
  --config workers/card-coordinator/wrangler.jsonc
scripts/deploy-card-coordinator-worker.sh
```

On the coordinator host, run one bounded synchronization pass with:

```sh
VIZIER_CARD_QUEUE_SYNC_TOKEN=... \
  python3 scripts/card-agent-remote.py sync state/queue.sqlite \
    --url https://vizier.fyi/card-queue
```
