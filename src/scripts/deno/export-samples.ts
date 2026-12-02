import { writeBitsFile } from "./deno-io.ts"
import { genRawV8, uuidToFreeBits } from "./export-bits.ts"

const algo = (await import("../../../dist/algo.js")) as {
  genV4Native: () => string

  genGenoID: () => string
}

const { genV4Native, genGenoID } = algo

async function generateSamples(
  label: string,

  fn: () => string,

  count: number
): Promise<string> {
  let allBits = ""

  for (let i = 0; i < count; i += 1) {
    allBits += uuidToFreeBits(fn())
  }

  const file = await writeBitsFile(`${label}.bits.txt`, allBits)

  console.log(`Wrote ${(allBits.length / 1000000).toFixed(1)}M bits to ${file}`)

  return file.toString()
}

const N = 10_000

console.log(`Exporting ${N.toLocaleString()} UUIDs per algorithm...`)

await generateSamples("v4", genV4Native, N)

await generateSamples("rawv8", genRawV8, N)

await generateSamples("genoid", genGenoID, N)

console.log("Done.")
