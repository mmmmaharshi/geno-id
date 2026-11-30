export const PINNED_VERSIONS = {
  dieharder: "3.31.1",
  practrand: "0.96",
  testu01: "1.2.3",
} as const

export const parseDieharderVersion = (output: string): string | null => {
  const hit = /\d+\.\d+\.\d+/u.exec(output)

  if (hit) {
    return hit[0]
  }

  return null
}

export interface ToolInvocation {
  args: string[]
  cmd: string
  stdin?: "pipe"
}

export const dieharderInvocation = (native: boolean): ToolInvocation => {
  if (native) {
    return { args: ["-V"], cmd: "dieharder" }
  }

  return { args: ["dieharder", "-V"], cmd: "wsl" }
}

export const practrandInvocation = (
  native: boolean,
  tool: string,
  toolArgs: readonly string[]
): ToolInvocation => {
  if (native) {
    return { args: [...toolArgs], cmd: tool, stdin: "pipe" }
  }

  return { args: [tool, ...toolArgs], cmd: "wsl", stdin: "pipe" }
}
