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
export function genStructuredGenoID(layout: V8Layout | { layout: V8Layout } | string): string;
export function genStructuredMany(layout: V8Layout | { layout: V8Layout } | string, n: number): string[];
export function readStructured(id: string, layout: V8Layout | { layout: V8Layout } | string): Record<string, number>;
export function completeLayout(name: string, fields: V8Field[] | string): V8Layout;
export function validateLayout(layout: V8Layout | { layout: V8Layout } | string): boolean;
export function validate(uuid: unknown): boolean;
export function version(uuid: string): number;
export const NIL: string;
export const MAX: string;
export function readStructuredBigInt(id: string, layout: V8Layout | { layout: V8Layout } | string): Record<string, bigint>;
export function validateLayout(layout: unknown): boolean;
export function init(): Promise<true>;
export interface LayoutBuilder {
  readonly fields: V8Field[];
  timestamp(name: string, start: number, length?: number): LayoutBuilder;
  shard(name: string, start: number, length: number, allowed?: number[]): LayoutBuilder;
  counter(name: string, start: number, length: number): LayoutBuilder;
  fixed(name: string, start: number, length: number, value: number): LayoutBuilder;
  random(name: string, start: number, length: number): LayoutBuilder;
  node(name: string, start: number, length: number): LayoutBuilder;
  build(): V8Layout;
}
export function layout(name: string): LayoutBuilder;
export function getStructuredGenerationMode(): string;
export const DBKEY_LAYOUT: V8Layout;
export const MULTITENANT_LAYOUT: V8Layout;
export const EVENTSOURCING_LAYOUT: V8Layout;
export const CONFORMANCE_LAYOUT: V8Layout;
