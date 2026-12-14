# VaughanHeathBrownKitCore attribution

## Nature of the contribution

Independent original formalization of the Dirichlet-convolution Vaughan identity and its finite weighted-sum expansion for `ArithmeticFunction ℝ`, built directly on the pinned Mathlib 4.36.0 definitions and identities. It is not adapted from an external source file. The mathematical identity is the classical Vaughan decomposition with truncation levels `U` and `V`, and the proof only composes Mathlib's `ArithmeticFunction` identities with commutative-ring algebra and finite-sum bookkeeping.

## Key declarations

| Declaration | Content |
| --- | --- |
| `trunc` | truncation operator `trunc X f n = if n ≤ X then f n else 0` |
| `trunc_apply_of_le`, `trunc_apply_of_gt` | support lemmas for the truncation operator |
| `vaughan_identity` | `Λ = Λ_{≤ V} + μ_{≤ U} * log - (μ_{≤ U} * Λ_{≤ V}) * ζ + (μ - μ_{≤ U}) * (Λ - Λ_{≤ V}) * ζ` |
| `vaughanShortTerm` | weighted short sum with the support cut `n ≤ V` |
| `vaughanTypeISum` | Type I sum with divisor range `d ≤ U` |
| `vaughanTypeI2Sum` | second Type I sum with `d ≤ U` and `m ≤ V` |
| `vaughanTypeIISum` | bilinear Type II sum with `d > U` and `m > V` |
| `vaughan_finite_sum` | weighted finite-sum expansion for arbitrary `F : ℕ → ℝ` and `N U V : ℕ` |

## Dependencies and axioms

The module imports only Mathlib and uses Mathlib's `ArithmeticFunction.moebius`, `ArithmeticFunction.vonMangoldt`, `ArithmeticFunction.log`, `ArithmeticFunction.zeta`, `coe_moebius_mul_coe_zeta`, `vonMangoldt_mul_zeta`, and `moebius_mul_log_eq_vonMangoldt`. It introduces no custom axioms, no GRH hypothesis, and no kernel-trust escape. Axiom audit output is recorded in `docs/research/VaughanHeathBrownKitCore_REUSE_VERIFIED.md`; the expected closure is `[propext, Classical.choice, Quot.sound]`.

## Model and tooling statement

Prepared by the DeepSeek Harness agent during the #725 parity-lab engineering run. The proof was checked in the local goldbach-w2 Lean 4.36.0 + Mathlib project pinned to commit `fc4f59e577feb1a4956671bc04ac18aaaf8cd842`, and the downstream consumer was compiled against the built module path and signature.

## Licensing

The new module and consumer demo are offered under the same license as the surrounding repository. Mathlib is used under its own Apache-2.0 license and copyright notices.
