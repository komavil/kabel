// Générateur d'oracle (TypeScript de référence → fixtures JSON pour les tests Rust).
// Lancer depuis kabel/ : npx vitest run --config core/tests/oracle/vitest.config.mjs
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

export default defineConfig({
  root: fileURLToPath(new URL("../../..", import.meta.url)),
  test: { environment: "node", include: ["core/tests/oracle/*.gen.ts"], testTimeout: 120_000 },
});
