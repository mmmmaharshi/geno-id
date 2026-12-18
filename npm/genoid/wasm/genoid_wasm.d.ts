/* tslint:disable */
/* eslint-disable */

/**
 * Distributed leased generator backed by a JavaScript-hosted allocator.
 */
export class DistributedGenerator {
    free(): void;
    [Symbol.dispose](): void;
    hybridNow(): string;
    leasesJson(): string;
    constructor(layout: any, node_id: string, allocator: any, block_size: number, lease_ttl_ms: number);
    nextIdAt(now_ms: number): string;
    nextId(): string;
    observe(remote: any, now_ms: number): string;
}

/**
 * Built-in counter allocator for the browser bridge (in-memory state).
 */
export class LocalCounterAllocator {
    free(): void;
    [Symbol.dispose](): void;
    acquire(dimension: string, node_id: string, tick: number, now_ms: number, block_size: number, ttl_ms: number): any;
    constructor(layout: any);
    release(lease: any): void;
    renew(lease: any, now_ms: number, ttl_ms: number): any;
    validate(lease: any, now_ms: number): boolean;
}

/**
 * Stateful relational identifier generator.
 */
export class RelationalIdGenerator {
    free(): void;
    [Symbol.dispose](): void;
    constructor(layout: any);
    nextIdAt(now?: number | null): string;
    nextId(): string;
    nextIdsAt(n: number, now?: number | null): any;
    nextIds(n: number): any;
}

/**
 * Stateful structured identifier generator (joint path).
 */
export class StructuredIdGenerator {
    free(): void;
    [Symbol.dispose](): void;
    constructor(layout: any);
    nextIdAt(now?: number | null): string;
    nextId(): string;
    nextIdsAt(n: number, now?: number | null): any;
    nextIds(n: number): any;
}

/**
 * Fill gaps with `random` filler so the layout covers all 128 UUID bits.
 */
export function completeLayout(name: string, fields: any): any;

/**
 * Standard v8 UUID, 122 CSPRNG bits.
 */
export function genGenoID(): string;

/**
 * SHA-256 hash-derived UUID (v5-style nibble).
 */
export function genHashUUID(): string;

/**
 * One structured UUID from the entropy-optimal joint sampler.
 */
export function genJointGenoID(layout: any): string;

/**
 * Generate `n` joint-sampled structured UUIDs in one call.
 */
export function genJointMany(layout: any, n: number): any;

/**
 * Insecure v4-shaped baseline.
 */
export function genMathRandom(): string;

/**
 * One relational v8 UUID: cross-field relations are sampled exactly.
 */
export function genRelationalGenoID(layout: any): string;

/**
 * One relational v8 UUID with its keyed integrity tag sealed.
 */
export function genRelationalSealed(layout: any, key: Uint8Array): string;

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
 * HMAC-SHA256 over raw bytes.
 */
export function hmacSha256(data: Uint8Array, key: Uint8Array): Uint8Array;

/**
 * XOR every encrypted field with a keyed stream.
 */
export function mask(id: string, layout: any, key: Uint8Array): string;

/**
 * Mask with a fresh nonce; returns [maskedId, nonce].
 */
export function maskFresh(id: string, layout: any, key: Uint8Array): any;

/**
 * Declared field values of a UUID as a plain object of numbers.
 */
export function readStructured(uuid: string, layout: any): any;

/**
 * Declared field values as decimal strings (exact for any width); JS converts to BigInt.
 */
export function readStructuredBigInt(uuid: string, layout: any): string;

/**
 * Write a keyed integrity tag into the layout's mac field.
 */
export function seal(id: string, layout: any, key: Uint8Array): string;

/**
 * Format 16 bytes as hyphenated lowercase UUID text.
 */
export function toUuidString(bytes: Uint8Array): string;

/**
 * Undo mask().
 */
export function unmask(id: string, layout: any, key: Uint8Array): string;

/**
 * Undo maskFresh with the returned nonce.
 */
export function unmaskWithNonce(id: string, layout: any, key: Uint8Array, nonce: Uint8Array): string;

/**
 * Parse hyphenated or plain UUID text into 16 bytes.
 */
export function uuidToBytes(uuid: string): Uint8Array;

/**
 * Validate a layout object (or `{ layout }`, or JSON): true when generation would accept it.
 */
export function validateLayout(layout: any): boolean;

/**
 * True when the layout and every relation validate.
 */
export function validateRelationalLayout(layout: any): boolean;

/**
 * Check the keyed integrity tag.
 */
export function verify(id: string, layout: any, key: Uint8Array): boolean;

/**
 * True when every relation and base field constraint holds.
 */
export function verifyRelationalGenoID(id: string, layout: any): boolean;

/**
 * True when every relation holds and the keyed integrity tag verifies.
 */
export function verifyRelationalSealed(id: string, layout: any, key: Uint8Array): boolean;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_distributedgenerator_free: (a: number, b: number) => void;
    readonly __wbg_localcounterallocator_free: (a: number, b: number) => void;
    readonly __wbg_relationalidgenerator_free: (a: number, b: number) => void;
    readonly __wbg_structuredidgenerator_free: (a: number, b: number) => void;
    readonly completeLayout: (a: number, b: number, c: any) => [number, number, number];
    readonly distributedgenerator_hybridNow: (a: number) => [number, number];
    readonly distributedgenerator_leasesJson: (a: number) => [number, number];
    readonly distributedgenerator_new: (a: any, b: number, c: number, d: any, e: number, f: number) => [number, number, number];
    readonly distributedgenerator_nextId: (a: number) => [number, number, number, number];
    readonly distributedgenerator_nextIdAt: (a: number, b: number) => [number, number, number, number];
    readonly distributedgenerator_observe: (a: number, b: any, c: number) => [number, number, number, number];
    readonly genGenoID: () => [number, number];
    readonly genHashUUID: () => [number, number];
    readonly genJointGenoID: (a: any) => [number, number, number, number];
    readonly genJointMany: (a: any, b: number) => [number, number, number];
    readonly genMathRandom: () => [number, number];
    readonly genRelationalGenoID: (a: any) => [number, number, number, number];
    readonly genRelationalSealed: (a: any, b: any) => [number, number, number, number];
    readonly genStructuredGenoID: (a: any) => [number, number, number, number];
    readonly genStructuredMany: (a: any, b: number) => [number, number, number];
    readonly genV4Native: () => [number, number];
    readonly genV7: () => [number, number];
    readonly getStructuredGenerationMode: () => [number, number];
    readonly hmacSha256: (a: any, b: any) => [number, number, number];
    readonly localcounterallocator_acquire: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => [number, number, number];
    readonly localcounterallocator_new: (a: any) => [number, number, number];
    readonly localcounterallocator_release: (a: number, b: any) => [number, number];
    readonly localcounterallocator_renew: (a: number, b: any, c: number, d: number) => [number, number, number];
    readonly localcounterallocator_validate: (a: number, b: any, c: number) => [number, number, number];
    readonly mask: (a: number, b: number, c: any, d: any) => [number, number, number, number];
    readonly maskFresh: (a: number, b: number, c: any, d: any) => [number, number, number];
    readonly readStructured: (a: number, b: number, c: any) => [number, number, number];
    readonly readStructuredBigInt: (a: number, b: number, c: any) => [number, number, number, number];
    readonly relationalidgenerator_new: (a: any) => [number, number, number];
    readonly relationalidgenerator_nextId: (a: number) => [number, number, number, number];
    readonly relationalidgenerator_nextIdAt: (a: number, b: number, c: number) => [number, number, number, number];
    readonly relationalidgenerator_nextIds: (a: number, b: number) => [number, number, number];
    readonly relationalidgenerator_nextIdsAt: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly seal: (a: number, b: number, c: any, d: any) => [number, number, number, number];
    readonly structuredidgenerator_new: (a: any) => [number, number, number];
    readonly structuredidgenerator_nextId: (a: number) => [number, number];
    readonly structuredidgenerator_nextIdAt: (a: number, b: number, c: number) => [number, number, number, number];
    readonly structuredidgenerator_nextIds: (a: number, b: number) => [number, number, number];
    readonly structuredidgenerator_nextIdsAt: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly toUuidString: (a: any) => [number, number, number, number];
    readonly unmask: (a: number, b: number, c: any, d: any) => [number, number, number, number];
    readonly unmaskWithNonce: (a: number, b: number, c: any, d: any, e: any) => [number, number, number, number];
    readonly uuidToBytes: (a: number, b: number) => [number, number, number];
    readonly validateLayout: (a: any) => number;
    readonly validateRelationalLayout: (a: any) => number;
    readonly verify: (a: number, b: number, c: any, d: any) => [number, number, number];
    readonly verifyRelationalGenoID: (a: number, b: number, c: any) => [number, number, number];
    readonly verifyRelationalSealed: (a: number, b: number, c: any, d: any) => [number, number, number];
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
