import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { parse as parseYaml } from "yaml";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LOCALES_DIR = path.resolve(__dirname, "../../locales");
const VIRTUAL_ID = "virtual:keyplate-locales";
const RESOLVED_VIRTUAL_ID = "\0" + VIRTUAL_ID;

function keyplateLocalesPlugin(): Plugin {
  return {
    name: "keyplate-locales-yaml",
    resolveId(id) {
      if (id === VIRTUAL_ID) return RESOLVED_VIRTUAL_ID;
    },
    load(id) {
      if (id !== RESOLVED_VIRTUAL_ID) return;
      const bundles: Record<string, unknown> = {};
      if (fs.existsSync(LOCALES_DIR)) {
        const files = fs
          .readdirSync(LOCALES_DIR)
          .filter((f) => f.endsWith(".yaml") || f.endsWith(".yml"))
          .sort();
        for (const file of files) {
          const full = path.join(LOCALES_DIR, file);
          this.addWatchFile(full);
          const raw = fs.readFileSync(full, "utf8");
          const parsed = parseYaml(raw, { strict: true, uniqueKeys: true });
          const code =
            parsed && typeof parsed === "object" && (parsed as { _meta?: { code?: string } })._meta?.code
              ? String((parsed as { _meta: { code: string } })._meta.code)
              : path.basename(file, path.extname(file));
          bundles[code] = parsed;
        }
      }
      return `export const LOCALES = ${JSON.stringify(bundles)};\n`;
    },
    configureServer(server) {
      if (!fs.existsSync(LOCALES_DIR)) return;
      server.watcher.add(LOCALES_DIR);
      server.watcher.on("change", (file) => {
        if (file.startsWith(LOCALES_DIR)) {
          const mod = server.moduleGraph.getModuleById(RESOLVED_VIRTUAL_ID);
          if (mod) {
            server.moduleGraph.invalidateModule(mod);
            server.ws.send({ type: "full-reload" });
          }
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [keyplateLocalesPlugin(), svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
});