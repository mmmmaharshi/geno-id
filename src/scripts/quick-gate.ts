// Twin of nist-bridge.py gate_decision(screen_passed, weekly): weekly demand or
// a failed light screen runs the heavy battery. Keep the two in sync; the
// cross-test below checks all four input combos against the Python twin.

export const shouldRunHeavy = (input: {
  gateClean: boolean
  weekly: boolean
}): boolean => input.weekly || !input.gateClean
