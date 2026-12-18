export interface V8FieldConstraint { allowed?: number[]; min?: number; max?: number; monotonic?: boolean }
export interface V8Field { name: string; start: number; length: number; type: string; constraint?: V8FieldConstraint; value?: number }
export interface V8Layout { name: string; fields: V8Field[] }
export interface V8Relation { name: string; fields: string[]; allowed: number[][] }
export interface V8RelationalLayout extends V8Layout { relations: V8Relation[] }

export type Layout = V8Layout;
export type Field = V8Field;
export type Constraint = V8FieldConstraint;
export type Relation = V8Relation;
export type RelationalLayout = V8RelationalLayout;

export function init(): Promise<true>;
export function generateUuid(): string;
export function generateUuidV4(): string;
export function generateUuidV7(): string;
export function toUuidString(bytes: Uint8Array): string;
export function uuidToBytes(uuid: string): Uint8Array;
export function generateStructuredId(layout: Layout | { layout: Layout } | string): string;
export function generateStructuredIds(layout: Layout | { layout: Layout } | string, n: number): string[];
export function readStructuredFields(id: string, layout: Layout | { layout: Layout } | string): Record<string, number>;
export function readStructuredFieldsBigInt(id: string, layout: Layout | { layout: Layout } | string): Record<string, bigint>;
export function completeLayout(name: string, fields: Field[] | string): Layout;
export function validateLayout(layout: Layout | { layout: Layout } | string): boolean;
export function sampleLayout(): Layout;
export function sampleRelationalLayout(): RelationalLayout;

export class StructuredIdGenerator {
  constructor(layout: Layout | { layout: Layout } | string);
  nextId(): string;
  nextIdAt(nowMs?: number): string;
  nextIds(count: number): string[];
  nextIdsAt(count: number, nowMs?: number): string[];
}

export class RelationalIdGenerator {
  constructor(layout: RelationalLayout | { layout: RelationalLayout } | string);
  nextId(): string;
  nextIdAt(nowMs?: number): string;
  nextIds(count: number): string[];
  nextIdsAt(count: number, nowMs?: number): string[];
}

export function genRelationalSealed(layout: RelationalLayout | { layout: RelationalLayout } | string, key: Uint8Array | number[]): string;
export function verifyRelationalId(id: string, layout: RelationalLayout | { layout: RelationalLayout } | string): boolean;
export function verifyRelationalIdSealed(id: string, layout: RelationalLayout | { layout: RelationalLayout } | string, key: Uint8Array | number[]): boolean;
export function validateRelationalLayout(layout: unknown): boolean;

export function seal(id: string, layout: Layout | { layout: Layout } | string, key: Uint8Array | number[]): string;
export function verify(id: string, layout: Layout | { layout: Layout } | string, key: Uint8Array | number[]): boolean;
export function mask(id: string, layout: Layout | { layout: Layout } | string, key: Uint8Array | number[]): string;
export function unmask(id: string, layout: Layout | { layout: Layout } | string, key: Uint8Array | number[]): string;
export function maskFresh(id: string, layout: Layout | { layout: Layout } | string, key: Uint8Array | number[]): { id: string; nonce: Uint8Array };
export function unmaskWithNonce(id: string, layout: Layout | { layout: Layout } | string, key: Uint8Array | number[], nonce: Uint8Array | number[]): string;
export function hmacSha256(data: Uint8Array | string, key: Uint8Array | number[]): Uint8Array;

export interface LeaseLike {
  epoch: number;
  dimension: string;
  node_id: string;
  tick: number;
  start: number;
  end_exclusive: number;
  expires_at_ms: number;
}
export interface LeaseAllocator {
  acquire(dimension: string, node_id: string, tick: number, now_ms: number, block_size: number, ttl_ms: number): LeaseLike;
  renew(lease: LeaseLike, now_ms: number, ttl_ms: number): LeaseLike;
  validate(lease: LeaseLike, now_ms: number): boolean;
  release(lease: LeaseLike): boolean | void;
}
export interface HybridTimestamp { physical_ms: number; logical: number; node_id: number }

export class LocalCounterAllocator implements LeaseAllocator {
  constructor(layout: Layout | { layout: Layout } | string);
  acquire(dimension: string, node_id: string, tick: number, now_ms: number, block_size: number, ttl_ms: number): LeaseLike;
  renew(lease: LeaseLike, now_ms: number, ttl_ms: number): LeaseLike;
  validate(lease: LeaseLike, now_ms: number): boolean;
  release(lease: LeaseLike): void;
}

export class DistributedGenerator {
  constructor(layout: Layout | { layout: Layout } | string, nodeId: string, allocator: LeaseAllocator, blockSize?: number, leaseTtlMs?: number);
  nextIdAt(now?: number): string;
  nextId(): string;
  hybridNow(): HybridTimestamp;
  observe(remote: HybridTimestamp, now?: number): HybridTimestamp;
  leases(): (LeaseLike | null)[];
}

export interface LayoutBuilder {
  readonly fields: Field[];
  timestamp(name: string, start: number, length?: number): LayoutBuilder;
  shard(name: string, start: number, length: number, allowed?: number[]): LayoutBuilder;
  counter(name: string, start: number, length: number): LayoutBuilder;
  fixed(name: string, start: number, length: number, value: number): LayoutBuilder;
  random(name: string, start: number, length: number): LayoutBuilder;
  node(name: string, start: number, length: number): LayoutBuilder;
  mac(name: string, start: number, length: number): LayoutBuilder;
  encrypted(name: string, start: number, length: number): LayoutBuilder;
  build(): Layout;
}
export function layout(name: string): LayoutBuilder;

export function validate(uuid: unknown): boolean;
export function version(uuid: string): number;
export const NIL: string;
export const MAX: string;