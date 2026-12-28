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

type Json = null | boolean | number | string | Json[] | { [k: string]: Json };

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

function checkModel(m: any, i: number) {
  const p = `models[${i}]`;
  if (!isObject(m)) return fail(p, "must be object");
  if (typeof m.id !== "string" || !/^[a-z0-9][a-z0-9._/-]*$/.test(m.id))
    fail(`${p}.id`, "invalid id");
  if (typeof m.displayName !== "string" || !m.displayName) fail(`${p}.displayName`, "required");
  checkDate(`${p}.lastVerified`, m.lastVerified);
  if (!Array.isArray(m.deployments) || m.deployments.length < 1)
    fail(`${p}.deployments`, "need ≥1 deployment");
  for (const [j, d] of (m.deployments as any[]).entries()) {
    const dp = `${p}.deployments[${j}]`;
    if (!platforms.has(d.platform)) fail(`${dp}.platform`, `unknown platform ${d.platform}`);
    if (typeof d.modelId !== "string" || !d.modelId) fail(`${dp}.modelId`, "required");
    if (typeof d.freeTier !== "boolean") fail(`${dp}.freeTier`, "boolean required");
    if (!isObject(d.capabilities) || typeof d.capabilities.chat !== "boolean")
      fail(`${dp}.capabilities.chat`, "required boolean");
  }
  if (m.sources) {
    for (const [j, s] of (m.sources as any[]).entries()) {
      checkDate(`${p}.sources[${j}].retrievedAt`, s.retrievedAt);
      if (typeof s.url !== "string" || !/^https?:\/\//.test(s.url))
        fail(`${p}.sources[${j}].url`, "http(s) url required");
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

// Deployment uniqueness (platform, modelId)
const depKeys = new Set<string>();
for (const m of data.models as any[]) {
  for (const d of m.deployments) {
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

// Normalize: sort models by id, deployments by platform+modelId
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
