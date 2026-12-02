/* tslint:disable */
/* eslint-disable */

/**
 * Fill gaps with `random` filler so the layout covers all 128 UUID bits.
 */
export function completeLayout(name: string, fields: any): any;

/**
 * Standard v8 UUID, 122 pooled-CSPRNG bits.
 */
export function genGenoID(): string;

/**
 * SHA-256 hash-derived UUID (v5-style nibble).
 */
export function genHashUUID(): string;

/**
 * Insecure v4-shaped baseline.
 */
export function genMathRandom(): string;

/**
 * One structured UUID from a layout object (or `{ layout }`, or JSON).
 */
export function genStructuredGenoID(layout: any): string;

/**
 * Generate `n` structured UUIDs in one call; monotonic counters advance across the batch.
 */
export function genStructuredMany(layout: any, n: number): any;

/**
 * Random v4 UUID from the host CSPRNG.
 */
export function genV4Native(): string;

/**
 * Time-ordered v7 UUID; timestamp comes from `Date.now()`.
 */
export function genV7(): string;

/**
 * Generation-plan label; always structured-direct-v8 on Rust.
 */
export function getStructuredGenerationMode(): string;

/**
 * Declared field values of a UUID as a plain object of numbers (TS parity; all fields fit in 53 bits).
 */
export function readStructured(uuid: string, layout: any): any;

/**
 * Declared field values as decimal strings (exact for any width); JS converts to BigInt.
 */
export function readStructuredBigInt(uuid: string, layout: any): string;

/**
 * Format 16 bytes as hyphenated lowercase UUID text.
 */
export function toUuidString(bytes: Uint8Array): string;

/**
 * Parse hyphenated or plain UUID text into 16 bytes.
 */
export function uuidToBytes(uuid: string): Uint8Array;

/**
 * Validate a layout object (or `{ layout }`, or JSON): true when generation would accept it.
 */
export function validateLayout(layout: any): boolean;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly completeLayout: (a: number, b: number, c: any) => [number, number, number];
    readonly genGenoID: () => [number, number];
    readonly genHashUUID: () => [number, number];
    readonly genMathRandom: () => [number, number];
    readonly genStructuredGenoID: (a: any) => [number, number, number, number];
    readonly genStructuredMany: (a: any, b: number) => [number, number, number];
    readonly genV4Native: () => [number, number];
    readonly genV7: () => [number, number];
    readonly getStructuredGenerationMode: () => [number, number];
    readonly readStructured: (a: number, b: number, c: any) => [number, number, number];
    readonly readStructuredBigInt: (a: number, b: number, c: any) => [number, number, number, number];
    readonly toUuidString: (a: any) => [number, number, number, number];
    readonly uuidToBytes: (a: number, b: number) => [number, number, number];
    readonly validateLayout: (a: any) => number;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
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
