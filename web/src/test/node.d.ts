// The contract tests read the Rust sources and WASM from disk under Vitest (Node).
// These two declarations are all they need; @types/node would leak Node globals into the app.
declare module 'node:fs' {
  export function readFileSync(path: string): Uint8Array;
  export function readFileSync(path: string, encoding: 'utf8'): string;
}
declare module 'node:url' {
  export function fileURLToPath(url: URL): string;
}
