import js from "@eslint/js";
import hooks from "eslint-plugin-react-hooks";
import ts from "typescript-eslint";

export default ts.config(
  js.configs.recommended,
  ...ts.configs.strict,
  {
    // noUncheckedIndexedAccess already forces every index to be handled. `!` marks those proven safe.
    rules: {
      "@typescript-eslint/no-non-null-assertion": "off",
      // Copies of plain records lose keys here, never shared objects.
      "@typescript-eslint/no-dynamic-delete": "off",
      "@typescript-eslint/no-unused-vars": ["error", { varsIgnorePattern: "^_", argsIgnorePattern: "^_", ignoreRestSiblings: true }],
    },
  },
  { files: ["src/**/*.{ts,tsx}"], ...hooks.configs.flat.recommended },
  // TanStack Table and Virtual opt out of memoization on purpose. The plugin only points that out.
  { files: ["src/**/*.{ts,tsx}"], rules: { "react-hooks/incompatible-library": "off" } },
  { files: ["e2e/**", "scripts/**"], languageOptions: { globals: { process: "readonly", console: "readonly", setTimeout: "readonly", setInterval: "readonly", SharedArrayBuffer: "readonly", Atomics: "readonly", document: "readonly", DataTransfer: "readonly", ClipboardEvent: "readonly", window: "readonly", fetch: "readonly", URL: "readonly", Buffer: "readonly" } } },
);
