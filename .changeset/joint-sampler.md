---
"@manohar_maharshi/genoid": minor
---

Add the entropy-optimal joint sampler to the Rust library and the Wasm/npm bridge. `JointGenerator` draws one exact mixed-radix index over the constrained fields and one filler draw: 16-24 bytes per identifier against 40-72 for the two-parent path, at 2.1-2.7x native throughput. `genJointGenoID` and `genJointMany` expose it through the same portable wasm binary; the joint arm is recorded in every browser-matrix cell and the general k-field mixed-radix decode is machine-checked in Lean.
