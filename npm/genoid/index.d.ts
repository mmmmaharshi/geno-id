export function genGenoID(): string;
export function genV4Native(): string;
export function genV7(): string;
export function genHashUUID(): string;
export function genMathRandom(): string;
export function toUuidString(bytes: Uint8Array): string;
export function uuidToBytes(uuid: string): Uint8Array;
export interface V8FieldConstraint { allowed?: number[]; min?: number; max?: number; monotonic?: boolean }
export interface V8Field { name: string; start: number; length: number; type: string; constraint?: V8FieldConstraint; value?: number }
export interface V8Layout { name: string; fields: V8Field[] }
export interface V8Relation { name: string; fields: string[]; allowed: number[][] }
export interface V8RelationalLayout extends V8Layout { relations: V8Relation[] }
export function genStructuredGenoID(layout: V8Layout | { layout: V8Layout } | string): string;
export function genStructuredMany(layout: V8Layout | { layout: V8Layout } | string, n: number): string[];
export function genJointGenoID(layout: V8Layout | { layout: V8Layout } | string): string;
export function genJointMany(layout: V8Layout | { layout: V8Layout } | string, n: number): string[];
export function readStructured(id: string, layout: V8Layout | { layout: V8Layout } | string): Record<string, number>;
export function completeLayout(name: string, fields: V8Field[] | string): V8Layout;
export function genRelationalGenoID(layout: V8RelationalLayout | { layout: V8RelationalLayout } | string): string;
export function genRelationalSealed(layout: V8RelationalLayout | { layout: V8RelationalLayout } | string, key: Uint8Array | number[]): string;
export function verifyRelationalGenoID(id: string, layout: V8RelationalLayout | { layout: V8RelationalLayout } | string): boolean;
export function verifyRelationalSealed(id: string, layout: V8RelationalLayout | { layout: V8RelationalLayout } | string, key: Uint8Array | number[]): boolean;
export function validateRelationalLayout(layout: unknown): boolean;
export function validate(uuid: unknown): boolean;
export function version(uuid: string): number;
export const NIL: string;
export const MAX: string;
export function readStructuredBigInt(id: string, layout: V8Layout | { layout: V8Layout } | string): Record<string, bigint>;
export function validateLayout(layout: V8Layout | { layout: V8Layout } | string): boolean;
export function init(): Promise<true>;
export interface LayoutBuilder {
  readonly fields: V8Field[];
  timestamp(name: string, start: number, length?: number): LayoutBuilder;
  shard(name: string, start: number, length: number, allowed?: number[]): LayoutBuilder;
  counter(name: string, start: number, length: number): LayoutBuilder;
  fixed(name: string, start: number, length: number, value: number): LayoutBuilder;
  random(name: string, start: number, length: number): LayoutBuilder;
  node(name: string, start: number, length: number): LayoutBuilder;
  mac(name: string, start: number, length: number): LayoutBuilder;
  encrypted(name: string, start: number, length: number): LayoutBuilder;
  build(): V8Layout;
}
export function layout(name: string): LayoutBuilder;
export function getStructuredGenerationMode(): string;
export function seal(id: string, layout: V8Layout | { layout: V8Layout } | string, key: Uint8Array | number[]): string;
export function verify(id: string, layout: V8Layout | { layout: V8Layout } | string, key: Uint8Array | number[]): boolean;
export function mask(id: string, layout: V8Layout | { layout: V8Layout } | string, key: Uint8Array | number[]): string;
export function unmask(id: string, layout: V8Layout | { layout: V8Layout } | string, key: Uint8Array | number[]): string;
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
export class DistributedGenerator {
  constructor(layout: V8Layout | { layout: V8Layout } | string, nodeId: string, allocator: LeaseAllocator, blockSize?: number, leaseTtlMs?: number);
  nextIdAt(now?: number): string;
  nextId(): string;
  hybridNow(): HybridTimestamp;
  observe(remote: HybridTimestamp, now?: number): HybridTimestamp;
  leases(): (LeaseLike | null)[];
}
export const DBKEY_LAYOUT: V8Layout;
export const MULTITENANT_LAYOUT: V8Layout;
export const EVENTSOURCING_LAYOUT: V8Layout;
export const CONFORMANCE_LAYOUT: V8Layout;
export const RELATIONAL_LAYOUT: V8RelationalLayout;
