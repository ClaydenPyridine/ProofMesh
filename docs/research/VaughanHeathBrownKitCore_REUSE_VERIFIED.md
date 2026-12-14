# VaughanHeathBrownKitCore reuse verification (REUSE_VERIFIED)

- Status: **REUSE_VERIFIED**
- Module path: `GoldbachCircleToolkit.VaughanHeathBrownKitCore`
- Source: `lean/GoldbachCircleToolkit/VaughanHeathBrownKitCore.lean`
- Consumer demo: `lean/Examples/VaughanCoreConsumerDemo.lean`
- Lean toolchain: `leanprover/lean4:v4.36.0` (commit `611c117bfaf7b7ae1cfcf246ce6fba31e8f509e9`)
- Mathlib revision: `fc4f59e577feb1a4956671bc04ac18aaaf8cd842`
- Working project: `D:\哥德巴赫\数学\哥德巴赫猜想\goldbach-w2\lean`

## Module compile

Command:

```text
lake env lean -o .lake/build/lib/lean/GoldbachCircleToolkit/VaughanHeathBrownKitCore.olean \
  GoldbachCircleToolkit/VaughanHeathBrownKitCore.lean
```

Result: exit code 0. The generated `.olean` was used as the only local module dependency of the independent consumer demo.

## Independent consumer compile and axiom audit

The consumer file imports the module through the catalog path `GoldbachCircleToolkit.VaughanHeathBrownKitCore`, instantiates `vaughan_finite_sum` for two concrete weighted-sum decompositions (`N=2, U=1, V=1` and `N=4, U=2, V=2`), and also re-checks the Dirichlet-convolution identity `vaughan_identity`.

Axiom audit output (`#print axioms`):

```text
'GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughan_identity' depends on axioms: [propext,
 Classical.choice,
 Quot.sound]
'GoldbachCircleToolkit.VaughanHeathBrownKitCore.vaughan_finite_sum' depends on axioms: [propext,
 Classical.choice,
 Quot.sound]
```

The consumer compile exited 0 and printed only the standard three axioms.

## Static guard checks

The checked module and demo contain no `sorry`, `admit`, custom `axiom`, `native_decide`, `unsafe`, `implemented_by`, `extern`, `set_option`, GRH hypothesis, English double quotes, single-quote variants, or `%` operator. The token `add_nonneg` appears in neither code nor comments. Both files are UTF-8 without BOM, LF line endings, and import only `Mathlib` plus the module itself.

## Commands for reproduction

```text
cd D:\哥德巴赫\数学\哥德巴赫猜想\goldbach-w2\lean
lake env lean -o .lake/build/lib/lean/GoldbachCircleToolkit/VaughanHeathBrownKitCore.olean GoldbachCircleToolkit/VaughanHeathBrownKitCore.lean
lake env lean VaughanCoreConsumerDemo.lean
```

The proof follows the Dirichlet-convolution Vaughan identity and expands its finite weighted sums into the short term, two Type I sums (d ≤ U and m ≤ V), and the Type II bilinear sum (d > U and m > V).
