"""Independent plan checker for the W-4940 spike.

The checker receives ONLY the two groupings and a plan (a list of
extra subtotals, each a set of atom indices) and answers, from first
principles:

1. Determinacy: is every consumer total a function of the stored
   summary (producer cell totals + the plan's extras)? Decided per
   producer cell by exact rational linear algebra: within a cell, the
   stored rows are the cell total plus the extras inside that cell;
   a consumer label's partial sum is determined iff it is constant on
   the solution set of that system. (Extras are per-cell subtotals by
   the spike's contract - a weekly reducer can only save sums of its
   own week's records - so cells never couple, and any plan whose
   extras cross a cell boundary is rejected as out of contract.)
2. Correctness: recovery, computed by solving those per-cell systems
   with fractions (free variables set to zero), reproduces the direct
   consumer totals on every basis input and on seeded random inputs.
3. Ablation: removing any single extra must break determinacy of its
   cell, and the checker exhibits the witness: two concrete inputs
   with identical stored summaries (under the reduced plan) but
   different consumer totals.
4. Minimality: the number of extras equals a lower bound derived
   independently of the generator - rank([P;C]) - rank(P) over two
   large prime fields - the minimum number of extra scalar linear
   measurements of ANY shape (not just prefixes) that can make the
   consumer totals recoverable.

This module imports nothing from plan.py. The groupings come from
fixtures.py (shared problem statement); every algorithm here -
Gaussian elimination, nullspaces, rank - is the checker's own.
"""
from fractions import Fraction
from math import gcd
import random


# ------------------------------------------------------------------
# small exact linear algebra over Fractions
# ------------------------------------------------------------------
def _rref(rows, rhs):
    """Solve a small linear system. rows: list of lists of Fraction
    (m x k), rhs: list of Fraction (m). Returns (particular, nullspace)
    where particular is one solution (free variables = 0) or None if
    inconsistent, and nullspace is a basis of the homogeneous kernel."""
    m = len(rows)
    k = len(rows[0]) if m else 0
    aug = [list(rows[i]) + [rhs[i]] for i in range(m)]
    pivots = []
    r = 0
    for c in range(k):
        piv = None
        for i in range(r, m):
            if aug[i][c] != 0:
                piv = i
                break
        if piv is None:
            continue
        aug[r], aug[piv] = aug[piv], aug[r]
        pv = aug[r][c]
        aug[r] = [x / pv for x in aug[r]]
        for i in range(m):
            if i != r and aug[i][c] != 0:
                f = aug[i][c]
                aug[i] = [a - f * b for a, b in zip(aug[i], aug[r])]
        pivots.append(c)
        r += 1
        if r == m:
            break
    for i in range(r, m):
        if all(aug[i][c] == 0 for c in range(k)) and aug[i][k] != 0:
            return None, []
    particular = [Fraction(0)] * k
    for i, c in enumerate(pivots):
        particular[c] = aug[i][k]
    free = [c for c in range(k) if c not in pivots]
    nullspace = []
    for f in free:
        v = [Fraction(0)] * k
        v[f] = Fraction(1)
        for i, c in enumerate(pivots):
            v[c] = -aug[i][f]
        nullspace.append(v)
    return particular, nullspace


def _rank_mod(rows, prime):
    """Rank of a 0/1 matrix over a prime field (fast, exact mod p)."""
    mat = [[x % prime for x in row] for row in rows if any(row)]
    if not mat:
        return 0
    m, k = len(mat), len(mat[0])
    rank = 0
    for c in range(k):
        piv = None
        for i in range(rank, m):
            if mat[i][c]:
                piv = i
                break
        if piv is None:
            continue
        mat[rank], mat[piv] = mat[piv], mat[rank]
        inv = pow(mat[rank][c], prime - 2, prime)
        mat[rank] = [(x * inv) % prime for x in mat[rank]]
        for i in range(m):
            if i != rank and mat[i][c]:
                f = mat[i][c]
                mat[i] = [(a - f * b) % prime
                          for a, b in zip(mat[i], mat[rank])]
        rank += 1
        if rank == m:
            break
    return rank


# ------------------------------------------------------------------
# the checker
# ------------------------------------------------------------------
class Checker:
    def __init__(self, n, producer_labels, consumer_labels, extras):
        self.n = n
        self.producer_labels = producer_labels
        self.consumer_labels = consumer_labels
        self.extras = [frozenset(e) for e in extras]
        self.cells = {}
        for i, lab in enumerate(producer_labels):
            self.cells.setdefault(lab, []).append(i)
        self.cell_labels = sorted(self.cells, key=lambda l: self.cells[l][0])
        # owner cell of each atom, for containment checks
        self.owner = {}
        for lab, atoms in self.cells.items():
            for a in atoms:
                self.owner[a] = lab

    # -- contract ----------------------------------------------------
    def cross_cell_extras(self):
        bad = []
        for i, e in enumerate(self.extras):
            owners = {self.owner[a] for a in e}
            if len(owners) != 1:
                bad.append(i)
        return bad

    def _cell_rows(self, cell_atoms, extra_indices):
        """Stored rows restricted to one cell: the cell total row plus
        each extra (by global index) that lies inside the cell."""
        pos = {a: j for j, a in enumerate(cell_atoms)}
        rows = [[Fraction(1)] * len(cell_atoms)]
        used = []
        for i in extra_indices:
            e = self.extras[i]
            if e and all(a in pos for a in e):
                row = [Fraction(0)] * len(cell_atoms)
                for a in e:
                    row[pos[a]] = Fraction(1)
                rows.append(row)
                used.append(i)
        return rows, used

    def _cell_system(self, lab, extra_indices):
        atoms = self.cells[lab]
        rows, _used = self._cell_rows(atoms, extra_indices)
        return atoms, rows

    # -- determinacy ---------------------------------------------------
    def cell_determinacy(self, lab, extra_indices):
        """Returns (determined_labels, nullspace) for one cell: the set
        of consumer labels whose partial sum is fixed by the stored
        rows, and the kernel of the stored system."""
        atoms, rows = self._cell_system(lab, extra_indices)
        _particular, nullspace = _rref(rows, [Fraction(0)] * len(rows))
        labels_here = []
        for a in atoms:
            c = self.consumer_labels[a]
            if c not in labels_here:
                labels_here.append(c)
        determined = set()
        for c in labels_here:
            f = [Fraction(1) if self.consumer_labels[a] == c
                 else Fraction(0) for a in atoms]
            if all(sum(fj * vj for fj, vj in zip(f, v)) == 0
                   for v in nullspace):
                determined.add(c)
        return determined, nullspace, atoms

    def determinacy(self, extra_indices=None):
        """(all_determined, {consumer_label: bool}) over all cells."""
        if extra_indices is None:
            extra_indices = list(range(len(self.extras)))
        per_label = {}
        for c in set(self.consumer_labels):
            per_label[c] = True
        for lab in self.cell_labels:
            determined, _ns, _atoms = self.cell_determinacy(lab, extra_indices)
            here = {self.consumer_labels[a] for a in self.cells[lab]}
            for c in here:
                if c not in determined:
                    per_label[c] = False
        return all(per_label.values()), per_label

    # -- the checker's own measure + recovery -------------------------
    def measure(self, amounts, extra_indices=None):
        if extra_indices is None:
            extra_indices = list(range(len(self.extras)))
        cell_totals = {lab: sum(amounts[a] for a in atoms)
                       for lab, atoms in self.cells.items()}
        extra_values = {i: sum(amounts[a] for a in self.extras[i])
                        for i in extra_indices}
        return cell_totals, extra_values

    def recover(self, stored, extra_indices=None):
        if extra_indices is None:
            extra_indices = list(range(len(self.extras)))
        cell_totals, extra_values = stored
        out = {}
        for lab in self.cell_labels:
            atoms = self.cells[lab]
            rows, used = self._cell_rows(atoms, extra_indices)
            rhs = [Fraction(cell_totals[lab])] + \
                  [Fraction(extra_values[i]) for i in used]
            if all(v == 0 for v in rhs):
                continue  # zero cell: particular solution is zero
            particular, _ns = _rref(rows, rhs)
            if particular is None:
                raise ValueError("inconsistent stored summary")
            for a, val in zip(atoms, particular):
                if val:
                    c = self.consumer_labels[a]
                    out[c] = out.get(c, Fraction(0)) + val
        return {c: int(v) for c, v in out.items() if v != 0}

    def direct(self, amounts):
        out = {}
        for a in range(self.n):
            if amounts[a]:
                c = self.consumer_labels[a]
                out[c] = out.get(c, 0) + amounts[a]
        # canonical sparse form: zero totals omitted
        return {c: v for c, v in out.items() if v != 0}

    # -- ablation ------------------------------------------------------
    def ablation_witness(self, drop_index):
        """Remove one extra; if its cell stays determinate, the extra
        was unnecessary (returns None). Otherwise returns a witness:
        two nonnegative integer inputs with identical stored summaries
        under the reduced plan but different direct consumer totals."""
        kept = [i for i in range(len(self.extras)) if i != drop_index]
        owners = {self.owner[a] for a in self.extras[drop_index]}
        if len(owners) != 1:
            return None  # out-of-contract extra; reported separately
        owner = next(iter(owners))
        determined, nullspace, atoms = self.cell_determinacy(owner, kept)
        here = {self.consumer_labels[a] for a in atoms}
        if here <= determined:
            return None
        # find a kernel vector that moves some consumer partial sum
        witness_v = None
        for v in nullspace:
            partial = {}
            for a, x in zip(atoms, v):
                if x:
                    c = self.consumer_labels[a]
                    partial[c] = partial.get(c, Fraction(0)) + x
            if any(val != 0 for val in partial.values()):
                witness_v = v
                break
        if witness_v is None:
            return None
        # scale to integers
        den = 1
        for x in witness_v:
            den = den * x.denominator // gcd(den, x.denominator)
        pos, neg = {}, {}
        for a, x in zip(atoms, witness_v):
            xi = int(x * den)
            if xi > 0:
                pos[a] = xi
            elif xi < 0:
                neg[a] = -xi
        return {"positive": pos, "negative": neg}

    # -- lower bound ---------------------------------------------------
    def lower_bound(self):
        def indicator_rows(labels):
            cells = {}
            for i, lab in enumerate(labels):
                cells.setdefault(lab, []).append(i)
            rows = []
            for lab in sorted(cells, key=lambda l: cells[l][0]):
                row = [0] * self.n
                for a in cells[lab]:
                    row[a] = 1
                rows.append(row)
            return rows
        p_rows = indicator_rows(self.producer_labels)
        c_rows = indicator_rows(self.consumer_labels)
        bounds = []
        for prime in (1_000_000_007, 998_244_353):
            bounds.append(_rank_mod(p_rows + c_rows, prime)
                          - _rank_mod(p_rows, prime))
        if bounds[0] != bounds[1]:
            raise ValueError(f"rank disagreement mod primes: {bounds}")
        return bounds[0]

    # -- full check ------------------------------------------------------
    def check(self, random_trials=200, seed=4940):
        bad = self.cross_cell_extras()
        all_det, per_label = self.determinacy()
        bound = self.lower_bound()
        basis_failures = 0
        for a in range(self.n):
            amounts = [0] * self.n
            amounts[a] = 1
            if self.recover(self.measure(amounts)) != self.direct(amounts):
                basis_failures += 1
        rng = random.Random(seed)
        random_failures = 0
        for _ in range(random_trials):
            amounts = [rng.randint(-50, 50) for _ in range(self.n)]
            if self.recover(self.measure(amounts)) != self.direct(amounts):
                random_failures += 1
        ablation = []
        for i in range(len(self.extras)):
            w = self.ablation_witness(i)
            ablation.append({"index": i, "necessary": w is not None,
                             "witness": w})
        return {
            "cross_cell_extras": bad,
            "determinate": all_det,
            "consumer_determined": per_label,
            "lower_bound": bound,
            "extra_count": len(self.extras),
            "minimal": all_det and len(self.extras) == bound,
            "basis_failures": basis_failures,
            "random_failures": random_failures,
            "ablation": ablation,
        }
