CREATE TABLE projection_event(
  idempotency_key TEXT PRIMARY KEY,
  coordinator_id TEXT NOT NULL,
  source_event_id INTEGER NOT NULL,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  event_type TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  snapshot_json TEXT,
  source_created_at TEXT NOT NULL,
  received_at TEXT NOT NULL,
  UNIQUE(coordinator_id, source_event_id)
);

CREATE TABLE projection_entity(
  coordinator_id TEXT NOT NULL,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  source_event_id INTEGER NOT NULL,
  status TEXT,
  summary_json TEXT NOT NULL,
  source_updated_at TEXT NOT NULL,
  projected_at TEXT NOT NULL,
  PRIMARY KEY(coordinator_id, entity_type, entity_id)
);

CREATE TABLE projection_cursor(
  coordinator_id TEXT PRIMARY KEY,
  source_head_event_id INTEGER NOT NULL,
  last_applied_event_id INTEGER NOT NULL,
  source_observed_at TEXT NOT NULL,
  projected_at TEXT NOT NULL
);

CREATE TABLE operator_request(
  id TEXT PRIMARY KEY,
  idempotency_key TEXT NOT NULL UNIQUE,
  action TEXT NOT NULL,
  target_type TEXT NOT NULL,
  target_id TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  actor TEXT NOT NULL,
  status TEXT NOT NULL,
  result_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  imported_at TEXT
);

CREATE INDEX projection_event_received
  ON projection_event(coordinator_id, source_event_id);
CREATE INDEX projection_entity_view
  ON projection_entity(coordinator_id, entity_type, status, source_updated_at);
CREATE INDEX operator_request_pending
  ON operator_request(status, created_at, id);
