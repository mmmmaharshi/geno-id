import Lake
open Lake DSL

package genoidWidth where
  version := v!"1.31.1"

require mathlib from git "https://github.com/leanprover-community/mathlib4" @ "v4.33.0"

@[default_target]
lean_lib GenoidWidth where
  roots := #[`GenoidWidth]
