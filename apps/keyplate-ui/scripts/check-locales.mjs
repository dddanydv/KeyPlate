import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parse as parseYaml } from "yaml";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LOCALES_DIR = path.resolve(__dirname, "../../../locales");
const REFERENCE_LOCALE = "en";
const PLACEHOLDER_RE = /\{([a-zA-Z0-9_]+)\}/g;

function flatten(obj, prefix = "", out = new Map()) {
  for (const [k, v] of Object.entries(obj)) {
    if (!prefix && k === "_meta") continue;
    const key = prefix ? `${prefix}.${k}` : k;
    if (v !== null && typeof v === "object" && !Array.isArray(v)) {
      flatten(v, key, out);
    } else if (typeof v === "string") {
      if (!v.trim()) {
        throw new Error(`Valore stringa vuoto per la chiave "${key}"`);
      }
      out.set(key, v);
    } else {
      throw new Error(`Tipo non valido per la chiave "${key}": atteso stringa o oggetto`);
    }
  }
  return out;
}

function extractPlaceholders(str) {
  const found = new Set();
  for (const match of str.matchAll(PLACEHOLDER_RE)) {
    found.add(match[1]);
  }
  return [...found].sort();
}

if (!fs.existsSync(LOCALES_DIR)) {
  console.error(`Cartella locales non trovata: ${LOCALES_DIR}`);
  process.exit(1);
}

const files = fs
  .readdirSync(LOCALES_DIR)
  .filter((f) => f.endsWith(".yaml") || f.endsWith(".yml"))
  .sort();

if (files.length === 0) {
  console.error("Nessun file .yaml trovato in locales/");
  process.exit(1);
}

const parsed = new Map();
let hasError = false;

for (const file of files) {
  const full = path.join(LOCALES_DIR, file);
  try {
    const raw = fs.readFileSync(full, "utf8");
    const doc = parseYaml(raw, { strict: true, uniqueKeys: true });
    if (!doc || typeof doc !== "object") {
      throw new Error("Documento YAML vuoto o non valido");
    }
    const meta = doc._meta;
    if (!meta?.code || !meta?.name || !meta?.native_name) {
      throw new Error("Blocco _meta incompleto (richiesti: code, name, native_name)");
    }
    const flat = flatten(doc);
    parsed.set(String(meta.code), { file, flat });
  } catch (err) {
    console.error(`[ERRORE] ${file}: ${err.message}`);
    hasError = true;
  }
}

const ref = parsed.get(REFERENCE_LOCALE);
if (!ref) {
  console.error(`[ERRORE] Lingua di riferimento "${REFERENCE_LOCALE}.yaml" mancante.`);
  process.exit(1);
}

for (const [code, { file, flat }] of parsed.entries()) {
  if (code === REFERENCE_LOCALE) continue;

  for (const [key, refVal] of ref.flat.entries()) {
    if (!flat.has(key)) {
      console.error(`[ERRORE] ${file}: chiave mancante "${key}"`);
      hasError = true;
      continue;
    }
    const refPh = extractPlaceholders(refVal);
    const curPh = extractPlaceholders(flat.get(key));
    if (refPh.join(",") !== curPh.join(",")) {
      console.error(
        `[ERRORE] ${file}: placeholder errati per "${key}" (attesi: {${refPh.join(", ")}}, trovati: {${curPh.join(", ")}})`
      );
      hasError = true;
    }
  }

  for (const key of flat.keys()) {
    if (!ref.flat.has(key)) {
      console.error(`[ERRORE] ${file}: chiave sconosciuta "${key}" non presente in ${ref.file}`);
      hasError = true;
    }
  }
}

if (hasError) {
  process.exit(1);
}

console.log(
  `OK: ${parsed.size} lingue verificate (${[...parsed.keys()].join(", ")}) — ${ref.flat.size} chiavi ciascuna.`
);