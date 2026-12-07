#!/usr/bin/env node
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const options = parse(process.argv.slice(2));

class AppServerClient {
  constructor(cwd) {
    this.cwd = cwd;
    this.child = null;
    this.reader = null;
    this.nextId = 1;
    this.pending = new Map();
    this.stderr = '';
    this.closing = false;
  }

  async initialize() {
    this.child = spawn('codex', ['app-server', '--listen', 'stdio://'], {
      cwd: this.cwd,
      env: process.env,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    this.child.stderr.on('data', (chunk) => {
      this.stderr = `${this.stderr}${chunk.toString('utf8')}`.slice(-4096);
    });
    this.child.on('error', (error) => this.rejectAll(error));
    this.child.on('exit', (code, signal) => {
      if (!this.closing) {
        this.rejectAll(new Error(`codex app-server exited with ${signal ?? code}: ${this.stderr}`));
      }
    });
    this.reader = createInterface({ input: this.child.stdout, crlfDelay: Infinity });
    void this.readLoop();
    await this.request('initialize', {
      clientInfo: { name: 'vizier-frontend-editor', title: 'Vizier Frontend Editor', version: '1' },
      capabilities: { experimentalApi: true },
    });
    this.notify('initialized', {});
  }

  async readLoop() {
    try {
      for await (const line of this.reader) {
        if (line.trim().length === 0) continue;
        const message = JSON.parse(line);
        if (message?.id === undefined) continue;
        const pending = this.pending.get(String(message.id));
        if (!pending) continue;
        this.pending.delete(String(message.id));
        clearTimeout(pending.timeout);
        if (message.error) {
          pending.reject(new Error(`${pending.method} failed: ${JSON.stringify(message.error)}`));
        } else {
          pending.resolve(message.result ?? {});
        }
      }
    } catch (error) {
      this.rejectAll(error);
    }
  }

  request(method, params) {
    const id = this.nextId++;
    const promise = new Promise((resolvePromise, rejectPromise) => {
      const timeout = setTimeout(() => {
        this.pending.delete(String(id));
        rejectPromise(new Error(`${method} timed out`));
      }, 60_000);
      this.pending.set(String(id), {
        method,
        timeout,
        resolve: resolvePromise,
        reject: rejectPromise,
      });
    });
    this.write({ id, method, params });
    return promise;
  }

  notify(method, params) {
    this.write({ method, params });
  }

  write(message) {
    if (!this.child?.stdin?.writable) throw new Error('codex app-server stdin is unavailable');
    this.child.stdin.write(`${JSON.stringify(message)}\n`);
  }

  rejectAll(error) {
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timeout);
      pending.reject(error);
    }
    this.pending.clear();
  }

  async close() {
    if (!this.child) return;
    this.closing = true;
    this.reader?.close();
    if (this.child.stdin.writable) this.child.stdin.end();
    const child = this.child;
    this.child = null;
    if (child.exitCode === null) child.kill('SIGTERM');
    await new Promise((resolvePromise) => {
      if (child.exitCode !== null) return resolvePromise();
      const timeout = setTimeout(resolvePromise, 1_000);
      child.once('exit', () => {
        clearTimeout(timeout);
        resolvePromise();
      });
    });
  }
}

async function main() {
  const command = options.command;
  if (!["create", "fork", "get"].includes(command)) {
    fail("usage: frontend-edit-codex-goal.mjs create|fork|get [options]");
  }

  const cwd = resolve(required("cwd"));
  const outputPath = resolve(required("output"));
  const client = await initializeAppServer(cwd);
  try {
    if (command === "create" || command === "fork") {
      const objective = readFileSync(resolve(required("goal-file")), "utf8").trim();
      if (objective.length === 0 || objective.length > 16_384) {
        throw new Error("goal objective must contain between 1 and 16384 characters");
      }
      const model = required("model");
      const reasoningEffort = required("reasoning-effort");
      const settings = {
        model,
        cwd,
        approvalPolicy: "never",
        sandbox: "workspace-write",
        config: {
          features: { goals: true },
          model_reasoning_effort: reasoningEffort,
          sandbox_workspace_write: { network_access: true },
          web_search: "live",
          shell_environment_policy: {
            inherit: "none",
            ...(options["tool-path"] ? { set: { PATH: options["tool-path"] } } : {}),
          },
        },
        threadSource: "user",
      };
      // A fork keeps the parent attempt's conversation but runs in this
      // attempt's worktree under this attempt's settings.
      const forkedFrom = command === "fork" ? required("from-thread") : null;
      const started = forkedFrom
        ? await client.request("thread/fork", { ...settings, threadId: forkedFrom, excludeTurns: true })
        : await client.request("thread/start", { ...settings, serviceName: "vizier-frontend-editor" });
      const threadId = started?.thread?.id;
      if (typeof threadId !== "string" || threadId.length === 0 || threadId === forkedFrom) {
        throw new Error(`thread/${forkedFrom ? "fork" : "start"} did not return a new thread id`);
      }
      await client.request("thread/goal/clear", { threadId });
      const response = await client.request("thread/goal/set", {
        threadId,
        objective,
        status: "active",
      });
      if (!response?.goal) throw new Error("thread/goal/set did not return a goal");
      write(outputPath, { thread_id: threadId, goal: response.goal,
                          ...(forkedFrom ? { forked_from: forkedFrom } : {}) });
    } else {
      const threadId = required("thread");
      const response = await client.request("thread/goal/get", { threadId });
      write(outputPath, { thread_id: threadId, goal: response?.goal ?? null });
    }
  } finally {
    await client.close();
  }
}

async function initializeAppServer(cwd) {
  // Codex can reject SQLite state startup before any thread exists.
  // Retrying only that initialize failure cannot duplicate thread/start or fork.
  for (let attempt = 1; attempt <= 3; attempt++) {
    const client = new AppServerClient(cwd);
    try {
      await client.initialize();
      return client;
    } catch (error) {
      await client.close();
      if (!String(error).includes('failed to initialize sqlite state runtime') || attempt === 3) {
        throw error;
      }
      await new Promise((resolvePromise) => setTimeout(resolvePromise, attempt * 1_000));
    }
  }
}

function write(path, value) {
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
  process.stdout.write(`${JSON.stringify(value)}\n`);
}

function parse(args) {
  const parsed = { command: args.shift() };
  while (args.length > 0) {
    const flag = args.shift();
    if (!flag?.startsWith('--')) fail(`unexpected argument: ${String(flag)}`);
    const value = args.shift();
    if (!value || value.startsWith('--')) fail(`missing value for ${flag}`);
    parsed[flag.slice(2)] = value;
  }
  return parsed;
}

function required(name) {
  if (!options[name]) fail(`missing --${name}`);
  return options[name];
}

function fail(message) {
  process.stderr.write(`${message}\n`);
  process.exit(1);
}

await main();
