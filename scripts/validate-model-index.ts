#!/usr/bin/env bun
/**
 * Validates and normalizes public-index/data/model-index.json against the
 * JSON Schema. Exit 0 on success; nonzero on failure.
 *
 * Usage: bun run scripts/validate-model-index.ts [--write]
 *   --write  rewrite the JSON sorted/normalized in place after validation
 */
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const root = resolve(import.meta.dir, "..");
const dataPath = resolve(root, "public-index/data/model-index.json");
const schemaPath = resolve(root, "public-index/schema/model-index.schema.json");
const write = process.argv.includes("--write");

const schema = JSON.parse(readFileSync(schemaPath, "utf8"));
const raw = readFileSync(dataPath, "utf8");
let data: any;
try {
  data = JSON.parse(raw);
} catch (e) {
  console.error(`Invalid JSON in ${dataPath}:`, e);
  process.exit(1);
}

const errors: string[] = [];

function fail(path: string, msg: string) {
  errors.push(`${path}: ${msg}`);
}

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function checkDate(path: string, v: unknown) {
  if (typeof v !== "string" || Number.isNaN(Date.parse(v))) fail(path, "expected ISO date-time");
}

function isNonNegativeNumberOrNull(v: unknown): boolean {
  return v === null || (typeof v === "number" && Number.isFinite(v) && v >= 0);
}

function isPositiveIntOrNull(v: unknown): boolean {
  return v === null || (typeof v === "number" && Number.isInteger(v) && v >= 1);
}

function isPlaceholderUrl(url: string): boolean {
  try {
    const u = new URL(url);
    const host = u.hostname.toLowerCase();
    return (
      host === "example.com" ||
      host.endsWith(".example.com") ||
      host === "example.org" ||
      host === "localhost" ||
      host === "127.0.0.1"
    );
  } catch {
    return true;
  }
}

function checkSchemaBasics() {
  if (!isObject(data)) return fail("$", "root must be object");
  if (typeof data.version !== "string" || !/^\d+\.\d+\.\d+$/.test(data.version))
    fail("version", "expected semver string");
  checkDate("generatedAt", data.generatedAt);
  if (!["agent", "human", "mixed"].includes(data.generator))
    fail("generator", "must be agent|human|mixed");
  if (!Array.isArray(data.models) || data.models.length < 1)
    fail("models", "must be non-empty array");
  const allowedExtra = new Set(["version", "generatedAt", "generator", "models"]);
  for (const k of Object.keys(data)) {
    if (!allowedExtra.has(k)) fail(k, "additional property not allowed");
  }
}

const platforms = new Set(
  (schema.$defs?.deployment?.properties?.platform?.enum as string[]) ?? [],
);

function checkQuality(path: string, q: unknown) {
  if (q === undefined) return;
  if (!isObject(q)) return fail(path, "must be object");
  const allowed = new Set(["intelligenceScore", "codingScore", "agenticScore"]);
  for (const k of Object.keys(q)) {
    if (!allowed.has(k)) fail(`${path}.${k}`, "additional property not allowed");
  }
  for (const k of allowed) {
    if (k in q && !isNonNegativeNumberOrNull(q[k])) {
      fail(`${path}.${k}`, "expected non-negative number or null");
    }
  }
}

function checkPerformance(path: string, p: unknown) {
  if (p === undefined) return;
  if (!isObject(p)) return fail(path, "must be object");
  const allowed = new Set(["outputTokensPerSec", "ttftMs"]);
  for (const k of Object.keys(p)) {
    if (!allowed.has(k)) fail(`${path}.${k}`, "additional property not allowed");
  }
  for (const k of allowed) {
    if (k in p && !isNonNegativeNumberOrNull(p[k])) {
      fail(`${path}.${k}`, "expected non-negative number or null");
    }
  }
}

function checkLimits(path: string, limits: unknown) {
  if (limits === undefined) return;
  if (!isObject(limits)) return fail(path, "must be object");
  for (const k of ["rpm", "rpd", "tpm", "tpd"] as const) {
    if (k in limits && !isPositiveIntOrNull(limits[k])) {
      fail(`${path}.${k}`, "expected positive integer or null");
    }
  }
  if (
    "monthlyTokenBudget" in limits &&
    limits.monthlyTokenBudget !== null &&
    typeof limits.monthlyTokenBudget !== "string"
  ) {
    fail(`${path}.monthlyTokenBudget`, "expected string or null");
  }
}

function checkCapabilities(path: string, caps: unknown) {
  if (!isObject(caps)) return fail(path, "must be object");
  if (typeof caps.chat !== "boolean") fail(`${path}.chat`, "required boolean");
  for (const k of Object.keys(caps)) {
    if (typeof caps[k] !== "boolean") fail(`${path}.${k}`, "expected boolean");
  }
}

function checkPricing(path: string, pricing: unknown) {
  if (pricing === undefined) return;
  if (!isObject(pricing)) return fail(path, "must be object");
  for (const k of ["inputPerMillionUsd", "outputPerMillionUsd", "cacheReadPerMillionUsd"] as const) {
    if (k in pricing && !isNonNegativeNumberOrNull(pricing[k])) {
      fail(`${path}.${k}`, "expected non-negative number or null");
    }
  }
  if ("currency" in pricing && pricing.currency !== "USD") {
    fail(`${path}.currency`, 'must be "USD" when present');
  }
}

function checkModel(m: any, i: number) {
  const p = `models[${i}]`;
  if (!isObject(m)) return fail(p, "must be object");
  const allowed = new Set([
    "id",
    "displayName",
    "family",
    "publisher",
    "deployments",
    "quality",
    "performance",
    "sources",
    "notes",
    "lastVerified",
  ]);
  for (const k of Object.keys(m)) {
    if (!allowed.has(k)) fail(`${p}.${k}`, "additional property not allowed");
  }
  if (typeof m.id !== "string" || !/^[a-z0-9][a-z0-9._/-]*$/.test(m.id))
    fail(`${p}.id`, "invalid id");
  if (typeof m.displayName !== "string" || !m.displayName) fail(`${p}.displayName`, "required");
  checkDate(`${p}.lastVerified`, m.lastVerified);
  if (m.family !== undefined && m.family !== null && typeof m.family !== "string")
    fail(`${p}.family`, "expected string or null");
  if (m.publisher !== undefined && m.publisher !== null && typeof m.publisher !== "string")
    fail(`${p}.publisher`, "expected string or null");
  if (m.notes !== undefined && typeof m.notes !== "string") fail(`${p}.notes`, "expected string");
  checkQuality(`${p}.quality`, m.quality);
  checkPerformance(`${p}.performance`, m.performance);

  if (!Array.isArray(m.deployments) || m.deployments.length < 1)
    fail(`${p}.deployments`, "need ≥1 deployment");
  for (const [j, d] of (m.deployments as any[]).entries()) {
    const dp = `${p}.deployments[${j}]`;
    if (!isObject(d)) {
      fail(dp, "must be object");
      continue;
    }
    if (!platforms.has(d.platform)) fail(`${dp}.platform`, `unknown platform ${d.platform}`);
    if (typeof d.modelId !== "string" || !d.modelId) fail(`${dp}.modelId`, "required");
    if (typeof d.freeTier !== "boolean") fail(`${dp}.freeTier`, "boolean required");
    checkCapabilities(`${dp}.capabilities`, d.capabilities);
    if ("contextWindow" in d && !isPositiveIntOrNull(d.contextWindow))
      fail(`${dp}.contextWindow`, "expected positive integer or null");
    if ("maxOutput" in d && !isPositiveIntOrNull(d.maxOutput))
      fail(`${dp}.maxOutput`, "expected positive integer or null");
    checkLimits(`${dp}.limits`, d.limits);
    checkPricing(`${dp}.pricing`, d.pricing);
  }

  if (m.sources !== undefined) {
    if (!Array.isArray(m.sources)) fail(`${p}.sources`, "must be array");
    else {
      for (const [j, s] of (m.sources as any[]).entries()) {
        const sp = `${p}.sources[${j}]`;
        if (!isObject(s)) {
          fail(sp, "must be object");
          continue;
        }
        if (typeof s.name !== "string" || !s.name) fail(`${sp}.name`, "required");
        checkDate(`${sp}.retrievedAt`, s.retrievedAt);
        if (typeof s.url !== "string" || !/^https?:\/\//.test(s.url))
          fail(`${sp}.url`, "http(s) url required");
        else if (isPlaceholderUrl(s.url))
          fail(`${sp}.url`, "placeholder/example provenance URLs are not allowed");
      }
    }
  }

  // Scores require at least one non-placeholder provenance URL
  const hasScore = ["quality", "performance"].some((section) => {
    const obj = m[section];
    return (
      isObject(obj) && Object.values(obj).some((v) => typeof v === "number" && Number.isFinite(v))
    );
  });
  if (hasScore) {
    const sources = Array.isArray(m.sources) ? m.sources : [];
    if (!sources.length) {
      fail(`${p}.sources`, "quality/performance scores require provenance sources");
    }
  }
}

checkSchemaBasics();
const ids = new Set<string>();
for (const [i, m] of (data.models as any[]).entries()) {
  checkModel(m, i);
  if (ids.has(m.id)) fail(`models[${i}].id`, `duplicate id ${m.id}`);
  ids.add(m.id);
}

const depKeys = new Set<string>();
for (const m of data.models as any[]) {
  for (const d of m.deployments || []) {
    const key = `${d.platform}::${d.modelId}`;
    if (depKeys.has(key)) fail("deployments", `duplicate deployment ${key}`);
    depKeys.add(key);
  }
}

if (errors.length) {
  console.error(`Validation failed with ${errors.length} error(s):`);
  for (const e of errors) console.error(" -", e);
  process.exit(1);
}

data.models.sort((a: any, b: any) => a.id.localeCompare(b.id));
for (const m of data.models) {
  m.deployments.sort((a: any, b: any) =>
    a.platform === b.platform
      ? a.modelId.localeCompare(b.modelId)
      : a.platform.localeCompare(b.platform),
  );
}

const normalized = JSON.stringify(data, null, 2) + "\n";
if (write) {
  writeFileSync(dataPath, normalized);
  console.log(`Validated and wrote ${data.models.length} models → ${dataPath}`);
} else {
  console.log(`OK: ${data.models.length} models, ${depKeys.size} deployments (${dataPath})`);
}
