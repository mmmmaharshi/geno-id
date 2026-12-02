export const makeBoundedInt = (

  nextUint32: () => number

): ((bound: number) => number) => {

  const draw = (bound: number): number => {

    if (!Number.isInteger(bound) || bound < 1) {

      throw new RangeError("boundedInt bad bound")

    }

    if (bound === 1) {

      return 0

    }

    const limit = Math.floor(4_294_967_296 / bound) * bound

    for (;;) {

      const v = nextUint32()

      if (v < limit) {

        return v % bound

      }

    }

  }

  return draw

}
