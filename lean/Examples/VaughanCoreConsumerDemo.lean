import Mathlib
import GoldbachCircleToolkit.VaughanHeathBrownKitCore

open scoped BigOperators
open ArithmeticFunction
open scoped ArithmeticFunction
open scoped zeta
open scoped Moebius
open GoldbachCircleToolkit.VaughanHeathBrownKitCore

namespace VaughanCoreConsumerDemo

example :
    (∑ n ∈ Finset.Icc 1 2,
        (Λ : ArithmeticFunction Real) n * (if n = 2 then (1 : Real) else 0))
      = vaughanShortTerm 1 2 (fun n => if n = 2 then (1 : Real) else 0)
          + vaughanTypeISum 1 2 (fun n => if n = 2 then (1 : Real) else 0)
          - vaughanTypeI2Sum 1 1 2 (fun n => if n = 2 then (1 : Real) else 0)
          + vaughanTypeIISum 1 1 2 (fun n => if n = 2 then (1 : Real) else 0) :=
  vaughan_finite_sum (fun n => if n = 2 then (1 : Real) else 0) 2 1 1

example :
    (∑ n ∈ Finset.Icc 1 4,
        (Λ : ArithmeticFunction Real) n * (if n = 4 then (1 : Real) else 0))
      = vaughanShortTerm 2 4 (fun n => if n = 4 then (1 : Real) else 0)
          + vaughanTypeISum 2 4 (fun n => if n = 4 then (1 : Real) else 0)
          - vaughanTypeI2Sum 2 2 4 (fun n => if n = 4 then (1 : Real) else 0)
          + vaughanTypeIISum 2 2 4 (fun n => if n = 4 then (1 : Real) else 0) :=
  vaughan_finite_sum (fun n => if n = 4 then (1 : Real) else 0) 4 2 2

example (U V : Nat) :
    (Λ : ArithmeticFunction Real) =
      trunc V (Λ : ArithmeticFunction Real)
        + trunc U (μ : ArithmeticFunction Real) * ArithmeticFunction.log
        - (trunc U (μ : ArithmeticFunction Real) * trunc V (Λ : ArithmeticFunction Real))
            * (ζ : ArithmeticFunction Real)
        + (((μ : ArithmeticFunction Real) - trunc U (μ : ArithmeticFunction Real))
            * ((Λ : ArithmeticFunction Real) - trunc V (Λ : ArithmeticFunction Real)))
            * (ζ : ArithmeticFunction Real) :=
  vaughan_identity U V

end VaughanCoreConsumerDemo
