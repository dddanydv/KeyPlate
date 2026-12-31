import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parse as parseYaml } from "yaml";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PRINTERS_DIR = path.resolve(__dirname, "../../../profiles/printers");
const OID_RE = /^[0-9]+(\.[0-9]+)+$/;
const ID_RE = /^[a-z0-9-]+\/[a-z0-9-]+$/;
const VALID_STATUS = new Set(["verified", "community", "generic"]);

function walkYaml(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkYaml(full, out);
    else if (entry.name.endsWith(".yaml") || entry.name.endsWith(".yml")) out.push(full);
  }
  return out;
}

const files = walkYaml(PRINTERS_DIR).sort();
if (files.length === 0) { console.error("Nessun YAML trovato"); process.exit(1); }

const seenIds = new Set();
let hasError = false;
for (const file of files) {
  const rel = path.relative(PRINTERS_DIR, file);
  try {
    const doc = parseYaml(fs.readFileSync(file, "utf8"), { strict: true, uniqueKeys: true });
    if (!doc || typeof doc !== "object") throw new Error("YAML vuoto");
    if (doc.schema_version !== 1) throw new Error("schema_version deve essere 1");
    if (!ID_RE.test(String(doc.id ?? ""))) throw new Error(`id non valido "${doc.id}"`);
    if (seenIds.has(doc.id)) throw new Error(`id duplicato "${doc.id}"`);
    seenIds.add(doc.id);
    if (!doc.vendor || !doc.family) throw new Error("vendor e family obbligatori");
    if (!Array.isArray(doc.models) || doc.models.length === 0) throw new Error("models vuoto");
    if (!VALID_STATUS.has(doc.status)) throw new Error(`status non valido "${doc.status}"`);
    if (!Array.isArray(doc.protocols?.languages) || doc.protocols.languages.length === 0) throw new Error("protocols.languages vuoto");
    if (doc.snmp?.enterprise_oid && !OID_RE.test(String(doc.snmp.enterprise_oid))) throw new Error("enterprise_oid non valido");
    for (const [k, v] of Object.entries(doc.snmp?.counters ?? {})) {
      if (v && !OID_RE.test(String(v))) throw new Error(`OID non valido per counters.${k}`);
    }
  } catch (err) {
    console.error(`[ERRORE] ${rel}: ${err.message}`);
    hasError = true;
  }
}
if (hasError) process.exit(1);
console.log(`OK: ${files.length} profili stampante verificati (${[...seenIds].join(", ")}).`);