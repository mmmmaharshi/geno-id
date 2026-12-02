const BYTE = 256
const WORD = 65_536

const toUint32 = (x: number): number => {
  const remainder = Math.trunc(x) % 4_294_967_296
  if (remainder < 0) {
    return remainder + 4_294_967_296
  }
  return remainder
}

const toInt32 = (x: number): number => {
  const unsigned = toUint32(x)
  if (unsigned >= 2_147_483_648) {
    return unsigned - 4_294_967_296
  }
  return unsigned
}

const byteAnd = (a: number, b: number): number => {
  let r = 0
  let p = 1
  let x = a
  let y = b
  for (let i = 0; i < 8; i += 1) {
    if (x % 2 === 1 && y % 2 === 1) {
      r += p
    }
    x = Math.trunc(x / 2)
    y = Math.trunc(y / 2)
    p *= 2
  }
  return r
}

const byteXor = (a: number, b: number): number => {
  let r = 0
  let p = 1
  let x = a
  let y = b
  for (let i = 0; i < 8; i += 1) {
    if (x % 2 !== y % 2) {
      r += p
    }
    x = Math.trunc(x / 2)
    y = Math.trunc(y / 2)
    p *= 2
  }
  return r
}

const AND_TABLE = new Uint8Array(WORD)
const XOR_TABLE = new Uint8Array(WORD)
for (let i = 0; i < WORD; i += 1) {
  const a = Math.trunc(i / BYTE)
  const b = i % BYTE
  AND_TABLE[i] = byteAnd(a, b)
  XOR_TABLE[i] = byteXor(a, b)
}

const tableByteAt = (u: number, k: number): number =>
  Math.trunc(u / BYTE ** k) % BYTE

const andNumber = (a: number, b: number): number => {
  const ua = toUint32(a)
  const ub = toUint32(b)
  return toInt32(
    AND_TABLE[(ua % BYTE) * BYTE + (ub % BYTE)] +
      AND_TABLE[tableByteAt(ua, 1) * BYTE + tableByteAt(ub, 1)] * BYTE +
      AND_TABLE[tableByteAt(ua, 2) * BYTE + tableByteAt(ub, 2)] *
        (BYTE * BYTE) +
      AND_TABLE[tableByteAt(ua, 3) * BYTE + tableByteAt(ub, 3)] *
        (BYTE * BYTE * BYTE)
  )
}

const xorNumber = (a: number, b: number): number => {
  const ua = toUint32(a)
  const ub = toUint32(b)
  return toInt32(
    XOR_TABLE[(ua % BYTE) * BYTE + (ub % BYTE)] +
      XOR_TABLE[tableByteAt(ua, 1) * BYTE + tableByteAt(ub, 1)] * BYTE +
      XOR_TABLE[tableByteAt(ua, 2) * BYTE + tableByteAt(ub, 2)] *
        (BYTE * BYTE) +
      XOR_TABLE[tableByteAt(ua, 3) * BYTE + tableByteAt(ub, 3)] *
        (BYTE * BYTE * BYTE)
  )
}

const orNumber = (a: number, b: number): number =>
  toInt32(toUint32(xorNumber(a, b)) + toUint32(andNumber(a, b)))
const notNumber = (a: number): number => toInt32(-toUint32(a) - 1)

const shiftLeftNumber = (a: number, b: number): number => {
  const k = ((Math.trunc(b) % 32) + 32) % 32
  if (k === 0) {
    return toInt32(a)
  }
  const ua = toUint32(a)
  return toInt32((ua % 2 ** (32 - k)) * 2 ** k)
}

const shiftRightUnsignedNumber = (a: number, b: number): number => {
  const k = ((Math.trunc(b) % 32) + 32) % 32
  return Math.trunc(toUint32(a) / 2 ** k)
}

const shiftRightSignedNumber = (a: number, b: number): number => {
  const k = ((Math.trunc(b) % 32) + 32) % 32
  return Math.floor(toInt32(a) / 2 ** k)
}

const bitLength = (x: bigint): number => {
  if (x === BigInt(0)) {
    return 0
  }
  if (x < BigInt(0)) {
    return (-x).toString(2).length
  }
  return x.toString(2).length
}

const andBigInt = (a: bigint, b: bigint): bigint => {
  const width = Math.max(bitLength(a), bitLength(b), 1) + 1
  const mod = BigInt(2) ** BigInt(width)
  const ua = ((a % mod) + mod) % mod
  const ub = ((b % mod) + mod) % mod
  let r = BigInt(0)
  for (let i = 0; i < width; i += 1) {
    const pa = (ua / BigInt(2) ** BigInt(i)) % BigInt(2)
    const pb = (ub / BigInt(2) ** BigInt(i)) % BigInt(2)
    if (pa === BigInt(1) && pb === BigInt(1)) {
      r += BigInt(2) ** BigInt(i)
    }
  }
  if (r >= BigInt(2) ** BigInt(width - 1)) {
    r -= mod
  }
  return r
}

const orBigInt = (a: bigint, b: bigint): bigint => {
  const width = Math.max(bitLength(a), bitLength(b), 1) + 1
  const mod = BigInt(2) ** BigInt(width)
  const ua = ((a % mod) + mod) % mod
  const ub = ((b % mod) + mod) % mod
  let r = BigInt(0)
  for (let i = 0; i < width; i += 1) {
    const pa = (ua / BigInt(2) ** BigInt(i)) % BigInt(2)
    const pb = (ub / BigInt(2) ** BigInt(i)) % BigInt(2)
    if (pa === BigInt(1) || pb === BigInt(1)) {
      r += BigInt(2) ** BigInt(i)
    }
  }
  if (r >= BigInt(2) ** BigInt(width - 1)) {
    r -= mod
  }
  return r
}

const xorBigInt = (a: bigint, b: bigint): bigint => {
  const width = Math.max(bitLength(a), bitLength(b), 1) + 1
  const mod = BigInt(2) ** BigInt(width)
  const ua = ((a % mod) + mod) % mod
  const ub = ((b % mod) + mod) % mod
  let r = BigInt(0)
  for (let i = 0; i < width; i += 1) {
    const pa = (ua / BigInt(2) ** BigInt(i)) % BigInt(2)
    const pb = (ub / BigInt(2) ** BigInt(i)) % BigInt(2)
    if (pa !== pb) {
      r += BigInt(2) ** BigInt(i)
    }
  }
  if (r >= BigInt(2) ** BigInt(width - 1)) {
    r -= mod
  }
  return r
}

const notBigInt = (a: bigint): bigint => -a - BigInt(1)

const shiftLeftBigInt = (a: bigint, b: bigint): bigint => {
  if (b < BigInt(0)) {
    throw new RangeError("negative shift count")
  }
  return a * BigInt(2) ** b
}

const shiftRightBigInt = (a: bigint, b: bigint): bigint => {
  if (b < BigInt(0)) {
    throw new RangeError("negative shift count")
  }
  const p = BigInt(2) ** b
  if (a >= BigInt(0)) {
    return a / p
  }
  return -((-a + p - BigInt(1)) / p)
}

const shiftRightUnsignedBigInt = (a: bigint, b: bigint): bigint => {
  if (b < BigInt(0)) {
    throw new RangeError("negative shift count")
  }
  const mod = BigInt(2) ** BigInt(64)
  const u = ((a % mod) + mod) % mod
  return u / BigInt(2) ** b
}

interface AndBits {
  (a: number, b: number): number
  (a: number | bigint, b: number | bigint): bigint
}
interface NotBits {
  (a: number): number
  (a: number | bigint): bigint
}
interface ShiftLeft {
  (a: number, b: number): number
  (a: number | bigint, b: number | bigint): bigint
}

export const andBits: AndBits = function andBits(
  a: number | bigint,
  b: number | bigint
): number | bigint {
  if (typeof a === "bigint" || typeof b === "bigint") {
    return andBigInt(BigInt(a), BigInt(b))
  }
  return andNumber(a, b)
} as AndBits

export const orBits: AndBits = function orBits(
  a: number | bigint,
  b: number | bigint
): number | bigint {
  if (typeof a === "bigint" || typeof b === "bigint") {
    return orBigInt(BigInt(a), BigInt(b))
  }
  return orNumber(a, b)
} as AndBits

export const xorBits: AndBits = function xorBits(
  a: number | bigint,
  b: number | bigint
): number | bigint {
  if (typeof a === "bigint" || typeof b === "bigint") {
    return xorBigInt(BigInt(a), BigInt(b))
  }
  return xorNumber(a, b)
} as AndBits

export const notBits: NotBits = function notBits(
  a: number | bigint
): number | bigint {
  if (typeof a === "bigint") {
    return notBigInt(a)
  }
  return notNumber(a)
} as NotBits

export const shiftLeftBits: ShiftLeft = function shiftLeftBits(
  a: number | bigint,
  b: number | bigint
): number | bigint {
  if (typeof a === "bigint" || typeof b === "bigint") {
    return shiftLeftBigInt(BigInt(a), BigInt(b))
  }
  return shiftLeftNumber(a, b)
} as ShiftLeft

export const shiftRightBits: ShiftLeft = function shiftRightBits(
  a: number | bigint,
  b: number | bigint
): number | bigint {
  if (typeof a === "bigint" || typeof b === "bigint") {
    return shiftRightBigInt(BigInt(a), BigInt(b))
  }
  return shiftRightSignedNumber(a, b)
} as ShiftLeft

export const shiftRightUnsignedBits: ShiftLeft =
  function shiftRightUnsignedBits(
    a: number | bigint,
    b: number | bigint
  ): number | bigint {
    if (typeof a === "bigint" || typeof b === "bigint") {
      return shiftRightUnsignedBigInt(BigInt(a), BigInt(b))
    }
    return shiftRightUnsignedNumber(a, b)
  } as ShiftLeft

export const and32 = andNumber
export const xor32 = xorNumber
export const or32 = orNumber
export const xorByte = (a: number, b: number): number => XOR_TABLE[a * BYTE + b]
