/* tslint:disable */
/* eslint-disable */
export const memory: WebAssembly.Memory;
export const completeLayout: (a: number, b: number, c: any) => [number, number, number];
export const genGenoID: () => [number, number];
export const genHashUUID: () => [number, number];
export const genMathRandom: () => [number, number];
export const genStructuredGenoID: (a: any) => [number, number, number, number];
export const genStructuredMany: (a: any, b: number) => [number, number, number];
export const genV4Native: () => [number, number];
export const genV7: () => [number, number];
export const getStructuredGenerationMode: () => [number, number];
export const readStructured: (a: number, b: number, c: any) => [number, number, number];
export const readStructuredBigInt: (a: number, b: number, c: any) => [number, number, number, number];
export const toUuidString: (a: any) => [number, number, number, number];
export const uuidToBytes: (a: number, b: number) => [number, number, number];
export const validateLayout: (a: any) => number;
export const __wbindgen_malloc: (a: number, b: number) => number;
export const __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
export const __wbindgen_free: (a: number, b: number, c: number) => void;
export const __wbindgen_exn_store: (a: number) => void;
export const __externref_table_alloc: () => number;
export const __wbindgen_externrefs: WebAssembly.Table;
export const __externref_table_dealloc: (a: number) => void;
export const __wbindgen_start: () => void;
