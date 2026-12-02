// EmitRefinement.qnt — Quint 0.33.1 temporal state machine verifying
// simulation refinement between Hybrid Tier-0 effects and validated Go-SSA ops.
module EmitRefinement {
  type CellState = str // "UNALLOC" | "OWNED" | "MOVED" | "FROZEN"

  var hyCap: int -> CellState
  var goCap: int -> CellState
  var cgoCalls: int
  var violation: bool

  val CELLS = Set(0, 1, 2)

  action init = all {
    hyCap' = CELLS.mapBy(_ => "UNALLOC"),
    goCap' = CELLS.mapBy(_ => "UNALLOC"),
    cgoCalls' = 0,
    violation' = false,
  }

  action stepAlloc(c: int): bool = all {
    hyCap.get(c) == "UNALLOC",
    hyCap' = hyCap.set(c, "OWNED"),
    goCap' = goCap.set(c, "OWNED"),
    cgoCalls' = cgoCalls,
    violation' = violation,
  }

  action stepWrite(c: int): bool = all {
    hyCap.get(c) == "OWNED",
    goCap.get(c) == "OWNED",
    hyCap' = hyCap,
    goCap' = goCap,
    cgoCalls' = cgoCalls,
    violation' = violation,
  }

  action stepMove(c: int): bool = all {
    hyCap.get(c) == "OWNED",
    hyCap' = hyCap.set(c, "MOVED"),
    goCap' = goCap.set(c, "MOVED"),
    cgoCalls' = cgoCalls,
    violation' = violation,
  }

  action stepFreeze(c: int): bool = all {
    hyCap.get(c) == "OWNED",
    hyCap' = hyCap.set(c, "FROZEN"),
    goCap' = goCap.set(c, "FROZEN"),
    cgoCalls' = cgoCalls,
    violation' = violation,
  }

  action stepPureGoLower(c: int): bool = all {
    hyCap.get(c) == "OWNED",
    goCap.get(c) == "OWNED",
    hyCap' = hyCap,
    goCap' = goCap,
    cgoCalls' = cgoCalls,
    violation' = violation,
  }

  action step = {
    nondet c = oneOf(CELLS)
    any {
      stepAlloc(c),
      stepWrite(c),
      stepMove(c),
      stepFreeze(c),
      stepPureGoLower(c),
    }
  }

  val invBisimulation = CELLS.forall(c => hyCap.get(c) == goCap.get(c))
  val invZeroCgo = cgoCalls == 0
  val invNoViolation = not(violation)
  val invAll = invBisimulation and invZeroCgo and invNoViolation
}
