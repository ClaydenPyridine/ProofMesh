import Mathlib

open scoped BigOperators
open ArithmeticFunction
open scoped ArithmeticFunction
open scoped zeta
open scoped Moebius

namespace GoldbachCircleToolkit.VaughanHeathBrownKitCore

noncomputable def trunc (X : Nat) (f : ArithmeticFunction Real) : ArithmeticFunction Real :=
  ⟨fun n => if n ≤ X then f n else 0, by simp⟩

@[simp] theorem trunc_apply_of_le {X : Nat} {f : ArithmeticFunction Real} {n : Nat} (h : n ≤ X) :
    trunc X f n = f n := by
  simp [trunc, h]

@[simp] theorem trunc_apply_of_gt {X : Nat} {f : ArithmeticFunction Real} {n : Nat} (h : X < n) :
    trunc X f n = 0 := by
  have hnot : ¬ n ≤ X := Nat.not_le.mpr h
  simp [trunc, hnot]

theorem vaughan_identity (U V : Nat) :
    (Λ : ArithmeticFunction Real) =
      trunc V (Λ : ArithmeticFunction Real)
        + trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log
        - (trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
            * (ζ : ArithmeticFunction Real)
        + (((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
            * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
            * (ζ : ArithmeticFunction Real) := by
  let M : ArithmeticFunction Real := (μ : ArithmeticFunction Real)
  let L : ArithmeticFunction Real := (Λ : ArithmeticFunction Real)
  let Z : ArithmeticFunction Real := (ζ : ArithmeticFunction Real)
  let a : ArithmeticFunction Real := trunc U (μ : ArithmeticFunction Real)
  let b : ArithmeticFunction Real := trunc V (Λ : ArithmeticFunction Real)
  have hμζ : M * Z = 1 := by
    simp [M, Z]
  have hLζ : L * Z = ArithmeticFunction.log := by
    simp [L, Z]
  have hMlog : M * ArithmeticFunction.log = L := by
    simp [M, L]
  have hMLZ : M * L * Z = L := by rw [mul_assoc, hLζ, hMlog]
  have hMbZ : M * b * Z = b := by
    rw [mul_assoc, mul_comm b Z, ← mul_assoc, hμζ, one_mul]
  have haLog : a * ArithmeticFunction.log = a * L * Z := by
    rw [mul_assoc, hLζ]
  have h_expand : (M - a) * (L - b) * Z = M * L * Z - M * b * Z - a * L * Z + a * b * Z := by
    ring
  have hsum : b + a * ArithmeticFunction.log - a * b * Z + (M - a) * (L - b) * Z = L := by
    rw [h_expand, hMLZ, hMbZ, haLog]
    ring
  calc
    L = b + a * ArithmeticFunction.log - a * b * Z + (M - a) * (L - b) * Z := by rw [hsum]
    _ = trunc V (Λ : ArithmeticFunction Real)
          + trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log
          - (trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
              * (ζ : ArithmeticFunction Real)
          + (((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
              * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
              * (ζ : ArithmeticFunction Real) := by
        simp only [a, b, M, L, Z]

noncomputable def vaughanShortTerm (V N : Nat) (F : Nat → Real) : Real :=
  ∑ n ∈ Finset.Icc 1 N, (if n ≤ V then (Λ : ArithmeticFunction Real) n else 0) * F n

noncomputable def vaughanTypeISum (U N : Nat) (F : Nat → Real) : Real :=
  ∑ n ∈ Finset.Icc 1 N,
    ∑ x ∈ Nat.divisorsAntidiagonal n,
      (if x.1 ≤ U then (μ x.1 : Real) else 0) * ArithmeticFunction.log x.2 * F n

noncomputable def vaughanTypeI2Sum (U V N : Nat) (F : Nat → Real) : Real :=
  ∑ n ∈ Finset.Icc 1 N,
    ∑ x ∈ Nat.divisorsAntidiagonal n,
      (∑ y ∈ Nat.divisorsAntidiagonal x.1,
        (if y.1 ≤ U then (μ y.1 : Real) else 0)
          * (if y.2 ≤ V then (Λ : ArithmeticFunction Real) y.2 else 0))
        * (if x.2 = 0 then (0 : Real) else 1) * F n

noncomputable def vaughanTypeIISum (U V N : Nat) (F : Nat → Real) : Real :=
  ∑ n ∈ Finset.Icc 1 N,
    ∑ x ∈ Nat.divisorsAntidiagonal n,
      (∑ y ∈ Nat.divisorsAntidiagonal x.1,
        (if y.1 ≤ U then 0 else (μ y.1 : Real))
          * (if y.2 ≤ V then 0 else (Λ : ArithmeticFunction Real) y.2))
        * (if x.2 = 0 then (0 : Real) else 1) * F n

lemma vaughanShortTerm_eq (V N : Nat) (F : Nat → Real) :
    (∑ n ∈ Finset.Icc 1 N, (trunc V (Λ : ArithmeticFunction Real)) n * F n)
      = vaughanShortTerm V N F := by
  unfold vaughanShortTerm
  apply Finset.sum_congr rfl
  intro n hn
  simp [trunc]

lemma vaughanTypeI_eq (U N : Nat) (F : Nat → Real) :
    (∑ n ∈ Finset.Icc 1 N,
        (trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log) n * F n)
      = vaughanTypeISum U N F := by
  unfold vaughanTypeISum
  apply Finset.sum_congr rfl
  intro n hn
  rw [ArithmeticFunction.mul_apply, Finset.sum_mul]
  apply Finset.sum_congr rfl
  intro x hx
  simp [trunc, ArithmeticFunction.intCoe_apply, mul_assoc]

lemma vaughanTypeI2_eq (U V N : Nat) (F : Nat → Real) :
    (∑ n ∈ Finset.Icc 1 N,
        ((trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
          * (ζ : ArithmeticFunction Real)) n * F n)
      = vaughanTypeI2Sum U V N F := by
  unfold vaughanTypeI2Sum
  apply Finset.sum_congr rfl
  intro n hn
  rw [ArithmeticFunction.mul_apply, Finset.sum_mul]
  apply Finset.sum_congr rfl
  intro x hx
  rw [ArithmeticFunction.mul_apply]
  have hinner :
      (∑ y ∈ Nat.divisorsAntidiagonal x.1,
          (trunc U (μ : ArithmeticFunction Real)) y.1
            * (trunc V (Λ : ArithmeticFunction Real)) y.2)
        = ∑ y ∈ Nat.divisorsAntidiagonal x.1,
            (if y.1 ≤ U then (μ y.1 : Real) else 0)
              * (if y.2 ≤ V then (Λ : ArithmeticFunction Real) y.2 else 0) := by
    apply Finset.sum_congr rfl
    intro y hy
    simp [trunc, ArithmeticFunction.intCoe_apply]
  rw [hinner]
  simp [ArithmeticFunction.zeta_apply, ArithmeticFunction.natCoe_apply]

lemma vaughanTypeII_eq (U V N : Nat) (F : Nat → Real) :
    (∑ n ∈ Finset.Icc 1 N,
        ((((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
            * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
          * (ζ : ArithmeticFunction Real)) n * F n)
      = vaughanTypeIISum U V N F := by
  unfold vaughanTypeIISum
  apply Finset.sum_congr rfl
  intro n hn
  rw [ArithmeticFunction.mul_apply, Finset.sum_mul]
  apply Finset.sum_congr rfl
  intro x hx
  rw [ArithmeticFunction.mul_apply]
  have hinner :
      (∑ y ∈ Nat.divisorsAntidiagonal x.1,
          ((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real)) y.1
            * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)) y.2)
        = ∑ y ∈ Nat.divisorsAntidiagonal x.1,
            (if y.1 ≤ U then 0 else (μ y.1 : Real))
              * (if y.2 ≤ V then 0 else (Λ : ArithmeticFunction Real) y.2) := by
    apply Finset.sum_congr rfl
    intro y hy
    have h1 :
        ((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real)) y.1
          = if y.1 ≤ U then 0 else (μ y.1 : Real) := by
      rw [sub_apply]
      by_cases h : y.1 ≤ U
      · simp [h, trunc, ArithmeticFunction.intCoe_apply]
      · simp [h, trunc, ArithmeticFunction.intCoe_apply]
    have h2 :
        ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)) y.2
          = if y.2 ≤ V then 0 else (Λ : ArithmeticFunction Real) y.2 := by
      rw [sub_apply]
      by_cases h : y.2 ≤ V
      · simp [h, trunc]
      · simp [h, trunc]
    rw [h1, h2]
  rw [hinner]
  simp [ArithmeticFunction.zeta_apply, ArithmeticFunction.natCoe_apply]

theorem vaughan_finite_sum (F : Nat → Real) (N U V : Nat) :
    (∑ n ∈ Finset.Icc 1 N, (Λ : ArithmeticFunction Real) n * F n)
      = vaughanShortTerm V N F
        + vaughanTypeISum U N F
        - vaughanTypeI2Sum U V N F
        + vaughanTypeIISum U V N F := by
  have hpoint : ∀ n : Nat,
      (Λ : ArithmeticFunction Real) n * F n
        = (trunc V (Λ : ArithmeticFunction Real)) n * F n
          + (trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log) n * F n
          - ((trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
              * (ζ : ArithmeticFunction Real)) n * F n
          + ((((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
              * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
              * (ζ : ArithmeticFunction Real)) n * F n := by
    intro n
    have h := congrArg (fun g : ArithmeticFunction Real => g n) (vaughan_identity U V)
    calc
      (Λ : ArithmeticFunction Real) n * F n
          = (trunc V (Λ : ArithmeticFunction Real)
              + trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log
              - (trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
                  * (ζ : ArithmeticFunction Real)
              + (((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
                  * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
                  * (ζ : ArithmeticFunction Real)) n * F n := by rw [h]
      _ = ((trunc V (Λ : ArithmeticFunction Real)) n
              + (trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log) n
              - ((trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
                  * (ζ : ArithmeticFunction Real)) n
              + ((((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
                  * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
                  * (ζ : ArithmeticFunction Real)) n) * F n := by
        simp [add_mul, sub_mul]
      _ = _ := by ring
  calc
    (∑ n ∈ Finset.Icc 1 N, (Λ : ArithmeticFunction Real) n * F n)
        = ∑ n ∈ Finset.Icc 1 N,
            ((trunc V (Λ : ArithmeticFunction Real)) n * F n
              + (trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log) n * F n
              - ((trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
                  * (ζ : ArithmeticFunction Real)) n * F n
              + ((((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
                  * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
                  * (ζ : ArithmeticFunction Real)) n * F n) := Finset.sum_congr rfl (fun n _ => hpoint n)
    _ = (∑ n ∈ Finset.Icc 1 N, (trunc V (Λ : ArithmeticFunction Real)) n * F n)
          + (∑ n ∈ Finset.Icc 1 N,
              (trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log) n * F n)
          - (∑ n ∈ Finset.Icc 1 N,
              ((trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
                * (ζ : ArithmeticFunction Real)) n * F n)
          + (∑ n ∈ Finset.Icc 1 N,
              ((((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
                  * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
                * (ζ : ArithmeticFunction Real)) n * F n) := by
        simp only [Finset.sum_add_distrib, Finset.sum_sub_distrib]
    _ = vaughanShortTerm V N F
          + vaughanTypeISum U N F
          - vaughanTypeI2Sum U V N F
          + vaughanTypeIISum U V N F := by
        rw [vaughanShortTerm_eq, vaughanTypeI_eq, vaughanTypeI2_eq, vaughanTypeII_eq]

end GoldbachCircleToolkit.VaughanHeathBrownKitCore
