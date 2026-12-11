"""Generator for the W-4940 spike: compile the extra subtotals.

Given two groupings over the same ordered atoms (producer partition P,
consumer partition C), choose a set of extra subtotals - one per
consumer-segment boundary inside a producer cell, each the prefix of
the cell up to that boundary - so that every consumer total is exactly
recoverable from the stored summary (producer cell totals + extras)
after the individual records are discarded.

The construction is grouping-driven, not calendar-driven: it walks each
producer cell in atom order, splits it into maximal runs of equal
consumer label, and saves the cumulative prefix ending at every run
boundary except the last run. A cell meeting k consumer labels needs
k-1 extras; a cell inside one consumer label needs none. Recovery
differences the prefixes back into run amounts and accumulates them
under their consumer labels.

Why prefixes suffice: inside one cell, the run amounts are the only
unknowns; the cell total plus the k-1 prefix sums determine all k run
amounts by subtraction. Whether this count is also NECESSARY - and
necessary among all scalar linear measurements, not just prefixes - is
not the generator's claim to make: checker.py derives that bound
independently.
"""


class Plan:
    """A generated subtotal plan for one (producer, consumer) pair."""

    def __init__(self, n, producer_labels, consumer_labels):
        self.n = n
        self.producer_labels = producer_labels
        self.consumer_labels = consumer_labels

        # Producer cells: label -> atoms in global order.
        self.cells = {}
        for i, lab in enumerate(producer_labels):
            self.cells.setdefault(lab, []).append(i)
        self.cell_labels = sorted(self.cells, key=lambda l: self.cells[l][0])

        # Runs per cell + extras. An extra is (cell_label, frozenset of
        # atom indices): the prefix of the cell through a run boundary.
        self.runs = {}   # cell_label -> list of (consumer_label, [atoms])
        self.extras = []  # list of (cell_label, frozenset)
        for lab in self.cell_labels:
            atoms = self.cells[lab]
            runs = []
            for a in atoms:
                c = consumer_labels[a]
                if runs and runs[-1][0] == c:
                    runs[-1][1].append(a)
                else:
                    runs.append((c, [a]))
            self.runs[lab] = runs
            prefix = []
            for _c, run_atoms in runs[:-1]:
                prefix = prefix + run_atoms
                self.extras.append((lab, frozenset(prefix)))

    # -- producer side: what the reducer stores ----------------------
    def measure(self, amounts):
        """amounts: sequence of n integers (one per atom).
        Returns (cell_totals, extra_values) - the stored summary."""
        cell_totals = {}
        for lab in self.cell_labels:
            cell_totals[lab] = sum(amounts[a] for a in self.cells[lab])
        extra_values = [sum(amounts[a] for a in atoms)
                        for _lab, atoms in self.extras]
        return cell_totals, extra_values

    # -- consumer side: exact recovery from the stored summary -------
    def recover(self, stored):
        """stored: the pair returned by measure(). Returns a dict
        consumer_label -> total, reconstructed without the records."""
        cell_totals, extra_values = stored
        extra_by_cell = {}
        for (lab, _atoms), val in zip(self.extras, extra_values):
            extra_by_cell.setdefault(lab, []).append(val)
        out = {}
        for lab in self.cell_labels:
            runs = self.runs[lab]
            prefixes = extra_by_cell.get(lab, [])
            prev = 0
            for j, (c, _atoms) in enumerate(runs):
                if j < len(runs) - 1:
                    run_amount = prefixes[j] - prev
                    prev = prefixes[j]
                else:
                    run_amount = cell_totals[lab] - prev
                out[c] = out.get(c, 0) + run_amount
        # canonical sparse form: zero totals are omitted, matching
        # direct_totals and the checker's recovery
        return {c: v for c, v in out.items() if v != 0}

    def extra_atom_sets(self):
        """The plan as pure data for the independent checker: the list
        of atom sets, one per extra subtotal."""
        return [atoms for _lab, atoms in self.extras]


def direct_totals(n, consumer_labels, amounts):
    """The consumer totals computed from the records themselves - the
    ground truth every recovery is compared against."""
    out = {}
    for a in range(n):
        if amounts[a]:
            c = consumer_labels[a]
            out[c] = out.get(c, 0) + amounts[a]
    # canonical sparse form, as in Plan.recover: zero totals omitted
    return {c: v for c, v in out.items() if v != 0}
