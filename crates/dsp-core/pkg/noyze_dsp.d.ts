/* tslint:disable */
/* eslint-disable */

/**
 * Measures tempo, beat grid, downbeat and loudness of a source.
 * `right` may be empty for mono. `bpm_hint` > 0 forces the tempo (user correction).
 */
export function analyze(left: Float32Array, right: Float32Array, sample_rate: number, bpm_hint: number): string;

/**
 * JSON measurements (loudness, true peak, gain reduction, output beat grid) of the last render.
 */
export function last_report(): string;

/**
 * Renders the chain. Returns interleaved stereo `[L, R, L, R, ...]`.
 * `progress` is called as `progress(stageName, fraction)`; the render's
 * measurements are available from `last_report()` afterwards.
 * `inputs_id` names the source/reference pair: renders with the same id reuse
 * cached upstream segments whose settings did not change ("" disables caching).
 */
export function process(left: Float32Array, right: Float32Array, ref_left: Float32Array, ref_right: Float32Array, sample_rate: number, config_json: string, analysis_json: string, inputs_id: string, progress: Function): Float32Array;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly analyze: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly process: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: any) => [number, number, number, number];
    readonly last_report: () => [number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
