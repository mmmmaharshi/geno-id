import { or32, shiftRightUnsignedBits, xor32 } from "../../shared/bitwise.ts"

export const mulberry32 = (seed: number): (() => number) => {
  let state = shiftRightUnsignedBits(seed, 0)

  return () => {
    state = or32(state + 0x6d_2b_79_f5, 0)

    let t = Math.imul(
      xor32(state, shiftRightUnsignedBits(state, 15)),
      or32(1, state)
    )

    t = xor32(
      t + Math.imul(xor32(t, shiftRightUnsignedBits(t, 7)), or32(61, t)),
      t
    )

    return (
      shiftRightUnsignedBits(xor32(t, shiftRightUnsignedBits(t, 14)), 0) /
      4_294_967_296
    )
  }
}

export const fillSeededBytes = (seed: number, n: number): Uint8Array => {
  const rand = mulberry32(seed)

  const out = new Uint8Array(n)

  for (let i = 0; i < n; i += 1) {
    out[i] = Math.floor(rand() * 256)
  }

  return out
}
