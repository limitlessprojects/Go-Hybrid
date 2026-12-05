"""Fixtures for the W-4940 spike: shared INPUT data only.

A fixture is a list of atoms (days) in a fixed order plus two label
functions over them: the producer grouping (what the task stores) and
the consumer grouping (what a downstream report needs). The generator
(plan.py) and the independent checker (checker.py) both consume these
groupings; they share no algorithm code. Groupings are the problem
statement, not the solution, so sharing them does not compromise the
checker's independence.

Calendar fixture (the issue's fixture): atoms are the days of one
calendar year; producer = Monday-Sunday weeks clipped to the year;
consumer = calendar months.

Fiscal fixture (the issue's second consumer): same atoms and producer,
consumer = fiscal periods that start on the 15th of a month (period =
15th of one month through 14th of the next). Its boundaries fall in the
middle of calendar months, where a calendar-month storage decision
saved no split.
"""
import datetime as dt


def days_of_year(year):
    d = dt.date(year, 1, 1)
    out = []
    while d.year == year:
        out.append(d)
        d += dt.timedelta(days=1)
    return out


def week_labels(days):
    """Monday-Sunday week index, clipped to the given day list."""
    labels = []
    w = 0
    for i, d in enumerate(days):
        if i > 0 and d.weekday() == 0:  # Monday starts a new week
            w += 1
        labels.append(w)
    return labels


def month_labels(days):
    return [d.month for d in days]


def fiscal15_labels(days):
    """Fiscal period id: the ordinal of the 15th that starts the period
    containing the day (15th of this month if day >= 15, else 15th of
    the previous month)."""
    labels = []
    for d in days:
        if d.day >= 15:
            start = dt.date(d.year, d.month, 15)
        elif d.month == 1:
            start = dt.date(d.year - 1, 12, 15)
        else:
            start = dt.date(d.year, d.month - 1, 15)
        labels.append(start.toordinal())
    return labels


def cells_from_labels(labels):
    """label -> ordered list of atom indices with that label."""
    cells = {}
    for i, lab in enumerate(labels):
        cells.setdefault(lab, []).append(i)
    return cells


class Fixture:
    def __init__(self, name, days, producer_labels, consumer_labels):
        self.name = name
        self.days = days
        self.n = len(days)
        self.producer_labels = producer_labels
        self.consumer_labels = consumer_labels

    def producer_cells(self):
        return cells_from_labels(self.producer_labels)

    def consumer_cells(self):
        return cells_from_labels(self.consumer_labels)


def calendar_fixture(year):
    days = days_of_year(year)
    return Fixture(
        name=f"calendar-{year}",
        days=days,
        producer_labels=week_labels(days),
        consumer_labels=month_labels(days),
    )


def fiscal_fixture(year):
    """Producer summary is the calendar one (weeks); the consumer asks
    for 15th-to-14th fiscal periods instead of calendar months."""
    days = days_of_year(year)
    return Fixture(
        name=f"fiscal15-{year}",
        days=days,
        producer_labels=week_labels(days),
        consumer_labels=fiscal15_labels(days),
    )
