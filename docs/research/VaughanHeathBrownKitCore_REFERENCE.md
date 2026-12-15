# VaughanHeathBrownKitCore — pinned reference record (NOT REUSE_VERIFIED)

- Status: **NOT_REUSE_VERIFIED** — research reference only; not an importable theorem archive in this repository.
- Intended module: `GoldbachCircleToolkit.VaughanHeathBrownKitCore`
- Intended destination: the dedicated Lean toolkit repository (`goldbach-grh-circle-toolkit`); this ProofMesh PR intentionally carries **no** `lean/`, `docs/catalog.d/`, or `docs/attribution.d/` deliverables.
- Pinned toolchain: `leanprover/lean4:v4.36.0` (commit `611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9`)
- Pinned Mathlib revision: `fc4f59e577feb1a4956671bc04ac18aaaf8cd842`
- Proof source SHA-256 (LF-normalised, archived outside this PR): `269dae53e3c672b2196ebbeefacb2a338ac22ec6be477aa0df6adf0344bb9e27`
- Consumer demo SHA-256 (LF-normalised, archived outside this PR): `da163f754efb3ea3542bb192f821771760d35bdc68171db5f00c010b9b55b12f`

## Why REUSE_VERIFIED is withdrawn

`ProofMesh-org/ProofMesh` has no Lean/Lake project, no Mathlib manifest, no `docs/catalog.d/`, no `docs/attribution.d/`, and no Lean CI job. The toolkit module was therefore never compiled, indexed, or imported by this repository's CI. The former PR-local `lean/` and catalog/attribution shards were removed in this round; they belong in the dedicated toolkit repository, not in ProofMesh.

A reproducible search of the local official toolkit catalog checkout (`<toolkit-repo>/docs/catalog.d`, 342 JSON files) found **no** entry with `VaughanHeathBrownKitCore`. Three other catalog entries mention Vaughan:

| catalog ID | module / import | full theorem or declaration names |
| --- | --- | --- |
| `VaughanSumRegroupKit` | `GoldbachCircleToolkit.VaughanSumRegroupKit` | `GoldbachCircleToolkit.VaughanSumRegroupKit.SumFactor.sum4_factor`; `GoldbachCircleToolkit.VaughanSumRegroupKit.MobiusTruncation.sum_moebius_truncated_complement` |
| `MontgomeryTheorem1973Kit` | `GoldbachCircleToolkit.MontgomeryTheorem1973Kit` | `ZetaZeroDensityFoundation.dirichlet_gaussian_montgomery_vaughan_dyadic`; `ZetaZeroDensityFoundation.gaussian_l2_pole_one_bound`; `ZetaZeroDensityFoundation.gaussian_l2_pole_neg_half_bound`; `ZetaZeroDensityFoundation.gaussian_l2_left_integral_bound`; `ZetaZeroDensityFoundation.montgomery_tail_dyadic_block_gaussian_l2`; `ZetaZeroDensityFoundation.montgomery_1973_rh_analytic_package` |
| `Red2SwitchingAndAnalyticToolsKit` | `GoldbachCircleToolkit.Red2SwitchingAndAnalyticToolsKit` | `GoldbachCircleToolkit.Red2Tools.local_spacing_right_inv_sq_sum_le`; `GoldbachCircleToolkit.Red2Tools.local_spacing_left_inv_sq_sum_le`; `GoldbachCircleToolkit.Red2Tools.local_spacing_weighted_diagonal_inv_sq_le_four`; `GoldbachCircleToolkit.Red2Tools.local_spacing_weighted_diagonal_quadratic_bound4` (among the catalog-listed symbols) |

Search for the intended module name and its theorems in that catalog returns zero rows. Consequently the catalog placement, catalog-generated index, and consumer import through the toolkit snapshot remain **unverified**.

## Proof methodology (research report)

The archived Lean source formalises the Dirichlet-convolution Vaughan identity and expands its finite weighted sums:

- `trunc` and `trunc_apply_of_le` / `trunc_apply_of_gt`: finite truncation of an `ArithmeticFunction ℝ`.
- `vaughan_identity (U V : Nat)`: `Λ = Λ_{≤V} + μ_{≤U} * log - (μ_{≤U} * Λ_{≤V}) * ζ + (μ - μ_{≤U}) * (Λ - Λ_{≤V}) * ζ`, using Mathlib's `coe_moebius_mul_coe_zeta`, `vonMangoldt_mul_zeta`, and `moebius_mul_log_eq_vonMangoldt`.
- Finite weighted sums: `vaughanShortTerm`, `vaughanTypeISum`, `vaughanTypeI2Sum`, `vaughanTypeIISum` and their lemmas `vaughanShortTerm_eq`, `vaughanTypeI_eq`, `vaughanTypeI2_eq`, `vaughanTypeII_eq`.
- `vaughan_finite_sum (F : Nat → Real) (N U V : Nat)`: packs the decomposition into the short term plus the two Type I sums and the Type II bilinear sum.

Full declaration names in the intended module:

```text
GoldbachCircleToolkit.VaughanHeathBrownKitCore.trunc
GoldbachCircleToolkit.VaughanHeathBrownKitCore.trunc_apply_of_le
GoldbachCircleToolkit.VaughanHeathBrownKitCore.trunc_apply_of_gt
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughan_identity
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanShortTerm
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanTypeISum
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanTypeI2Sum
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanTypeIISum
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanShortTerm_eq
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanTypeI_eq
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanTypeI2_eq
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughanTypeII_eq
GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughan_finite_sum
```

## Local evidence on record (not clean-env CI)

The following stages were exercised in an external local Lean workspace (`<lean-workspace>`) before the source was removed from this PR:

1. Module compiled from source with the pinned Lean/Mathlib revisions; exit code 0.
2. Independent consumer demo imported `GoldbachCircleToolkit.VaughanHeathBrownKitCore`, instantiated `vaughan_finite_sum` for two concrete decompositions, and re-checked `vaughan_identity`; exit code 0.
3. `#print axioms` output for the core theorems and the consumer contained only the standard three axioms:

```text
propext, Classical.choice, Quot.sound
```

4. Static guard scan found no `sorry`, `admit`, custom `axiom`, `native_decide`, `unsafe`, `implemented_by`, `extern`, `set_option`, GRH hypothesis, or `%` operator in the archived Lean files.

Reproduction commands use workspace placeholders (the source archive is outside this repository):

```text
cd <lean-workspace>
lake env lean -o <fresh-olean-dir>/GoldbachCircleToolkit/VaughanHeathBrownKitCore.olean GoldbachCircleToolkit/VaughanHeathBrownKitCore.lean
lake env lean <consumer-demo.lean>
# separately print axioms with a temporary audit file; do not commit #print axioms to a guarded Lean source
```

## Missing stages and required follow-up in the toolkit repository

- Clean-environment pinned build that excludes cached `.olean` files and private `LEAN_PATH` paths: not run in CI here.
- Official catalog-generated index + name/ID/module/theorem-full-name search for `VaughanHeathBrownKitCore`: target absent from the 342-entry catalog search above.
- Submission of `lean/GoldbachCircleToolkit/VaughanHeathBrownKitCore.lean`, `lean/Examples/VaughanCoreConsumerDemo.lean`, `docs/catalog.d/VaughanHeathBrownKitCore.json`, and `docs/attribution.d/VaughanHeathBrownKitCore.md` to the toolkit repository: **not performed**; no cross-repo publish is claimed or authorized here.
- Missing dependencies in the destination: the toolkit repository's Lake project, Lean `v4.36.0` + Mathlib revision pin, catalog/attribution shard CI, and its `main_guard.py`/catalog validation. The toolkit's `main_guard.py` forbids the token `axiom` in committed Lean sources, so axiom printing must remain a separate audit command.
- Non-blocking review follow-ups for the toolkit submission: avoid global `@[simp]` on `trunc_apply_of_le`/`trunc_apply_of_gt` (scope or drop it to limit simp-set pollution), and add a re-indexing lemma turning `vaughanTypeIISum` into the standard bilinear `∑_{m > U} ∑_{k > V}` form.

Because the clean-environment, catalog-index, and toolkit-CI stages are missing, the previous `REUSE_VERIFIED` claim is withdrawn; this file is a research methodology/reference record only.
