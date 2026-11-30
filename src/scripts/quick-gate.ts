export const shouldRunHeavy = (input: {
  gateClean: boolean
  weekly: boolean
}): boolean => input.weekly || !input.gateClean
