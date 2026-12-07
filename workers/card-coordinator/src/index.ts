interface Env {
  QUEUE_DB: D1Database;
  CARD_QUEUE_OPERATOR_TOKEN?: string;
  CARD_QUEUE_SYNC_TOKEN?: string;
}

interface ProjectionEvent {
  idempotency_key: string;
  coordinator_id: string;
  source_event_id: number;
  entity_type: string;
  entity_id: string;
  event_type: string;
  payload: unknown;
  snapshot: Record<string, unknown> | null;
  source_created_at: string;
}

const ACTIONS = new Set([
  "approve",
  "pause",
  "prioritize",
  "release-owner",
  "reserve-owner",
  "resume",
  "retry",
]);
const TOKEN = /^[A-Za-z0-9._~-]{24,256}$/;
const ID = /^[A-Za-z0-9][A-Za-z0-9._:/~-]{0,255}$/;
const SESSION_COOKIE = "__Host-vizier_card_queue";

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const path = stripPrefix(url.pathname);
    if (request.method === "GET" && path === "/health") {
      return authorized(request, env.CARD_QUEUE_SYNC_TOKEN, "")
        ? json({ ok: true, service: "card-coordinator" })
        : new Response(null, { status: 404 });
    }
    if (path.startsWith("/v1/sync/")) {
      if (!authorized(request, env.CARD_QUEUE_SYNC_TOKEN, "")) {
        return new Response(null, { status: 404 });
      }
      if (request.method === "POST" && path === "/v1/sync/events") {
        return ingestEvents(request, env.QUEUE_DB);
      }
      if (request.method === "GET" && path === "/v1/sync/requests") {
        return pendingRequests(url, env.QUEUE_DB);
      }
      const imported = path.match(/^\/v1\/sync\/requests\/([^/]+)\/imported$/);
      if (request.method === "POST" && imported !== null) {
        return markImported(request, env.QUEUE_DB, decodeURIComponent(imported[1]));
      }
      return new Response(null, { status: 404 });
    }
    if (request.method === "POST" && path === "/session") {
      return createSession(request, env);
    }
    if (!authorized(request, env.CARD_QUEUE_OPERATOR_TOKEN, SESSION_COOKIE)) {
      return request.method === "GET" && path === "/"
        ? loginPage()
        : new Response(null, { status: 404 });
    }
    if (request.method === "GET" && path === "/") {
      return operatorPage(env.QUEUE_DB);
    }
    if (request.method === "GET" && path === "/v1/status") {
      return statusResponse(env.QUEUE_DB);
    }
    if (request.method === "POST" && path === "/v1/requests") {
      if (!sameOrigin(request)) return json({ error: "invalid origin" }, 403);
      return createRequest(request, env.QUEUE_DB);
    }
    return new Response(null, { status: 404 });
  },
};

async function ingestEvents(request: Request, database: D1Database): Promise<Response> {
  const input = await body(request, 512 * 1024);
  if (!record(input) || input.schema_version !== 1 || !validId(input.coordinator_id) ||
      !Number.isSafeInteger(input.source_head_event_id) ||
      typeof input.source_observed_at !== "string" || !Array.isArray(input.events) ||
      input.events.length > 200) {
    return json({ error: "invalid event batch" }, 400);
  }
  const events = input.events.map(parseEvent);
  if (events.some((event) => event === undefined)) {
    return json({ error: "invalid event" }, 400);
  }
  const receivedAt = new Date().toISOString();
  const statements: D1PreparedStatement[] = [];
  let lastApplied = 0;
  for (const value of events as ProjectionEvent[]) {
    if (value.coordinator_id !== input.coordinator_id) {
      return json({ error: "mixed coordinator batch" }, 400);
    }
    lastApplied = Math.max(lastApplied, value.source_event_id);
    statements.push(database.prepare(
      `INSERT OR IGNORE INTO projection_event(
        idempotency_key, coordinator_id, source_event_id, entity_type, entity_id,
        event_type, payload_json, snapshot_json, source_created_at, received_at
      ) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    ).bind(
      value.idempotency_key, value.coordinator_id, value.source_event_id,
      value.entity_type, value.entity_id, value.event_type,
      JSON.stringify(value.payload), value.snapshot === null ? null : JSON.stringify(value.snapshot),
      value.source_created_at, receivedAt,
    ));
    if (value.snapshot !== null) {
      statements.push(database.prepare(
        `INSERT INTO projection_entity(
          coordinator_id, entity_type, entity_id, source_event_id, status,
          summary_json, source_updated_at, projected_at
        ) VALUES(?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(coordinator_id, entity_type, entity_id) DO UPDATE SET
          source_event_id=excluded.source_event_id,
          status=excluded.status,
          summary_json=excluded.summary_json,
          source_updated_at=excluded.source_updated_at,
          projected_at=excluded.projected_at
        WHERE excluded.source_event_id > projection_entity.source_event_id`,
      ).bind(
        value.coordinator_id, value.entity_type, value.entity_id,
        value.source_event_id, stringValue(value.snapshot.status),
        JSON.stringify(value.snapshot),
        stringValue(value.snapshot.updated_at) ?? value.source_created_at, receivedAt,
      ));
    }
  }
  statements.push(database.prepare(
    `INSERT INTO projection_cursor(
      coordinator_id, source_head_event_id, last_applied_event_id,
      source_observed_at, projected_at
    ) VALUES(?, ?, ?, ?, ?)
    ON CONFLICT(coordinator_id) DO UPDATE SET
      source_head_event_id=MAX(source_head_event_id, excluded.source_head_event_id),
      last_applied_event_id=MAX(last_applied_event_id, excluded.last_applied_event_id),
      source_observed_at=excluded.source_observed_at,
      projected_at=excluded.projected_at`,
  ).bind(
    input.coordinator_id, input.source_head_event_id, lastApplied,
    input.source_observed_at, receivedAt,
  ));
  await database.batch(statements);
  return json({ accepted: events.length, last_applied_event_id: lastApplied });
}

async function pendingRequests(url: URL, database: D1Database): Promise<Response> {
  const limit = boundedInteger(url.searchParams.get("limit"), 1, 100, 50);
  const rows = await database.prepare(
    `SELECT id, idempotency_key, action, target_type, target_id, payload_json,
      actor, created_at FROM operator_request
    WHERE status='pending' ORDER BY created_at, id LIMIT ?`,
  ).bind(limit).all<Record<string, unknown>>();
  return json({ schema_version: 1, requests: (rows.results ?? []).map((row) => ({
    ...row,
    payload: JSON.parse(String(row.payload_json)),
    payload_json: undefined,
  })) });
}

async function markImported(
  request: Request,
  database: D1Database,
  requestId: string,
): Promise<Response> {
  if (!validId(requestId)) return json({ error: "invalid request ID" }, 400);
  const input = await body(request, 16 * 1024);
  if (!record(input) || !["applied", "rejected"].includes(String(input.status)) ||
      (input.result !== undefined && !record(input.result))) {
    return json({ error: "invalid import result" }, 400);
  }
  const result = await database.prepare(
    `UPDATE operator_request SET status=?, result_json=?, imported_at=?, updated_at=?
     WHERE id=? AND status='pending' RETURNING id`,
  ).bind(
    input.status, JSON.stringify(input.result ?? {}), new Date().toISOString(),
    new Date().toISOString(), requestId,
  ).first<{ id: string }>();
  if (result === null) {
    const existing = await database.prepare(
      "SELECT status FROM operator_request WHERE id=?",
    ).bind(requestId).first<{ status: string }>();
    return existing === null
      ? json({ error: "unknown request" }, 404)
      : json({ id: requestId, status: existing.status });
  }
  return json({ id: requestId, status: input.status });
}

async function createRequest(request: Request, database: D1Database): Promise<Response> {
  const input = await body(request, 32 * 1024);
  if (!record(input) || !ACTIONS.has(String(input.action)) ||
      !validId(input.idempotency_key) || !validId(input.target_type) ||
      !validId(input.target_id) || !validId(input.actor) ||
      (input.payload !== undefined && !record(input.payload))) {
    return json({ error: "invalid operator request" }, 400);
  }
  const id = crypto.randomUUID();
  const stamp = new Date().toISOString();
  await database.prepare(
    `INSERT OR IGNORE INTO operator_request(
      id, idempotency_key, action, target_type, target_id, payload_json,
      actor, status, created_at, updated_at
    ) VALUES(?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)`,
  ).bind(
    id, input.idempotency_key, input.action, input.target_type, input.target_id,
    JSON.stringify(input.payload ?? {}), input.actor, stamp, stamp,
  ).run();
  const stored = await database.prepare(
    "SELECT id, status FROM operator_request WHERE idempotency_key=?",
  ).bind(input.idempotency_key).first<{ id: string; status: string }>();
  return json(stored, 202);
}

async function statusResponse(database: D1Database): Promise<Response> {
  const [cursors, entities, failures] = await Promise.all([
    database.prepare("SELECT * FROM projection_cursor ORDER BY coordinator_id").all(),
    database.prepare(
      `SELECT coordinator_id, entity_type, entity_id, source_event_id, status,
        summary_json, source_updated_at, projected_at
       FROM projection_entity ORDER BY entity_type, entity_id`,
    ).all<Record<string, unknown>>(),
    database.prepare(
      `SELECT coordinator_id, entity_type, entity_id, status, summary_json,
        source_updated_at FROM projection_entity
       WHERE status LIKE '%fail%' OR status IN (
         'refused', 'needs-review', 'needs_review', 'semantic-conflict'
       ) ORDER BY source_updated_at DESC LIMIT 100`,
    ).all<Record<string, unknown>>(),
  ]);
  return json({
    schema_version: 1,
    cursors: cursors.results ?? [],
    entities: decodeRows(entities.results ?? []),
    failures: decodeRows(failures.results ?? []),
  });
}

async function operatorPage(database: D1Database): Promise<Response> {
  const response = await statusResponse(database);
  const state = await response.json<Record<string, unknown>>();
  const entities = Array.isArray(state.entities) ? state.entities as Array<Record<string, unknown>> : [];
  const rows = entities.map((entity) => {
    const summary = record(entity.summary) ? entity.summary : {};
    return `<tr><td>${escapeHtml(String(entity.entity_type))}</td><td>${escapeHtml(String(entity.entity_id))}</td><td>${escapeHtml(String(entity.status ?? ""))}</td><td><code>${escapeHtml(JSON.stringify(summary))}</code></td></tr>`;
  }).join("");
  const cursors = Array.isArray(state.cursors) ? state.cursors : [];
  const lag = cursors.map((value) => record(value)
    ? `${escapeHtml(String(value.coordinator_id))}: ${Number(value.source_head_event_id) - Number(value.last_applied_event_id)} pending`
    : "").join(" · ");
  return html(`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Card queue</title><style>${STYLE}</style><main><header><div><h1>Card queue</h1><p>${lag || "No coordinator projection yet"}</p></div><button id="refresh">Refresh</button></header><section><h2>Steer</h2><form id="request"><label>Action<select name="action">${[...ACTIONS].map((action) => `<option>${action}</option>`).join("")}</select></label><label>Target type<input name="target_type" value="queue"></label><label>Target ID<input name="target_id" value="global"></label><label>Payload JSON<input name="payload" value="{}"></label><label>Actor<input name="actor" value="operator"></label><button>Queue request</button><output></output></form></section><section><h2>Status</h2><nav><button data-filter="">All</button><button data-filter="set">Sets</button><button data-filter="capability">Capabilities</button><button data-filter="epoch">Epochs</button><button data-filter="epoch-build">Builds</button><button data-filter="job">Jobs</button><button data-filter="workflow-review">Reviews</button><button data-filter="canary">Canaries</button></nav><div class="table"><table><thead><tr><th>Kind</th><th>ID</th><th>Status</th><th>Summary</th></tr></thead><tbody>${rows}</tbody></table></div></section></main><script>${PAGE_SCRIPT}</script>`);
}

async function createSession(request: Request, env: Env): Promise<Response> {
  const form = await request.formData();
  const value = form.get("token");
  if (typeof value !== "string" || !secureEqual(value, env.CARD_QUEUE_OPERATOR_TOKEN)) {
    return new Response(null, { status: 404 });
  }
  const response = new Response(null, { status: 303, headers: { location: "./" } });
  response.headers.append("set-cookie", `${SESSION_COOKIE}=${value}; Path=/; Max-Age=28800; Secure; HttpOnly; SameSite=Strict`);
  return response;
}

function loginPage(): Response {
  return html(`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Card queue</title><style>${STYLE}</style><main class="login"><h1>Card queue</h1><form method="post" action="session"><label>Operator token<input name="token" type="password" required></label><button>Open</button></form></main>`, 401);
}

function parseEvent(value: unknown): ProjectionEvent | undefined {
  if (!record(value) || !validId(value.idempotency_key) ||
      !validId(value.coordinator_id) || !Number.isSafeInteger(value.source_event_id) ||
      Number(value.source_event_id) < 1 || !validId(value.entity_type) ||
      !validId(value.entity_id) || !validId(value.event_type) ||
      typeof value.source_created_at !== "string" ||
      (value.snapshot !== null && !record(value.snapshot))) return undefined;
  return value as unknown as ProjectionEvent;
}

function decodeRows(rows: Array<Record<string, unknown>>): Array<Record<string, unknown>> {
  return rows.map((row) => ({ ...row, summary: JSON.parse(String(row.summary_json)), summary_json: undefined }));
}

async function body(request: Request, maximum: number): Promise<unknown> {
  const bytes = await request.arrayBuffer();
  if (bytes.byteLength === 0 || bytes.byteLength > maximum) return undefined;
  try { return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)); }
  catch { return undefined; }
}

function stripPrefix(path: string): string {
  const prefix = "/card-queue";
  return path === prefix ? "/" : path.startsWith(`${prefix}/`) ? path.slice(prefix.length) : path;
}

function sameOrigin(request: Request): boolean {
  const origin = request.headers.get("origin");
  return origin !== null && origin === new URL(request.url).origin;
}

function authorized(request: Request, expected: string | undefined, cookieName: string): boolean {
  if (!TOKEN.test(expected ?? "")) return false;
  const bearer = request.headers.get("authorization");
  if (bearer?.startsWith("Bearer ") && secureEqual(bearer.slice(7), expected)) return true;
  if (cookieName === "") return false;
  const cookie = (request.headers.get("cookie") ?? "").split(";").map((part) => part.trim()).find((part) => part.startsWith(`${cookieName}=`));
  return cookie !== undefined && secureEqual(cookie.slice(cookieName.length + 1), expected);
}

function secureEqual(left: string | undefined, right: string | undefined): boolean {
  if (left === undefined || right === undefined || left.length !== right.length) return false;
  let difference = 0;
  for (let index = 0; index < left.length; index += 1) difference |= left.charCodeAt(index) ^ right.charCodeAt(index);
  return difference === 0;
}

function validId(value: unknown): value is string {
  return typeof value === "string" && ID.test(value);
}

function stringValue(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function boundedInteger(value: string | null, minimum: number, maximum: number, fallback: number): number {
  const parsed = Number(value);
  return Number.isInteger(parsed) && parsed >= minimum && parsed <= maximum ? parsed : fallback;
}

function json(value: unknown, status = 200): Response {
  return Response.json(value, { status, headers: { "cache-control": "no-store" } });
}

function html(value: string, status = 200): Response {
  return new Response(value, { status, headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-store", "content-security-policy": "default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'", "x-content-type-options": "nosniff" } });
}

function escapeHtml(value: string): string {
  return value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

const STYLE = `:root{color-scheme:dark;background:#111;color:#eee;font:14px system-ui}body{margin:0}main{max-width:1200px;margin:auto;padding:24px}header{display:flex;justify-content:space-between;align-items:center}h1,h2{margin:.2em 0}p{color:#aaa}section{background:#1b1b1b;border:1px solid #333;border-radius:10px;padding:16px;margin:16px 0}form{display:flex;gap:10px;align-items:end;flex-wrap:wrap}label{display:grid;gap:4px;color:#bbb}input,select,button{font:inherit;color:inherit;background:#252525;border:1px solid #555;border-radius:6px;padding:8px}button{cursor:pointer}.table{overflow:auto;max-height:65vh}table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:7px;border-bottom:1px solid #333;vertical-align:top}code{white-space:pre-wrap;font-size:11px}.login{max-width:360px;margin-top:12vh}.login form{display:grid}nav{display:flex;gap:6px;margin:10px 0}`;
const PAGE_SCRIPT = `const form=document.querySelector('#request');form.addEventListener('submit',async(event)=>{event.preventDefault();const data=new FormData(form);const output=form.querySelector('output');try{const response=await fetch('v1/requests',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({idempotency_key:crypto.randomUUID(),action:data.get('action'),target_type:data.get('target_type'),target_id:data.get('target_id'),payload:JSON.parse(data.get('payload')),actor:data.get('actor')})});output.textContent=response.ok?'Queued':await response.text()}catch(error){output.textContent=String(error)}});document.querySelector('#refresh').onclick=()=>location.reload();for(const button of document.querySelectorAll('[data-filter]'))button.onclick=()=>{const filter=button.dataset.filter;for(const row of document.querySelectorAll('tbody tr'))row.hidden=filter&&row.firstElementChild.textContent!==filter};`;
