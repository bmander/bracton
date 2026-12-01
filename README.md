# owes

A first draft of the system in [who-owes-whom.md](who-owes-whom.md): records of what happened and
rules that apply go in; what each party owes, with the proof of it, comes out.

Python 3.12 or later, no dependencies.

```
python3 -m owes explain   examples/ana/ledger.owes        # the document's example, with its proof
python3 -m owes ask       examples/ana/unanswered.owes    # stops, and says what turns on the answer
python3 -m owes ask       examples/ana/unanswered-541.owes  # with more law loaded, nobody need be asked
python3 -m owes reconcile examples/ana/acme.owes examples/ana/ana.owes   # where two ledgers part
python3 -m owes state     examples/ana/november.owes --as-of 2026-12-01  # owed, paid, outstanding
python3 -m owes audit     examples/ana/november.owes --about irs         # recheck the proofs
python3 -m owes cases     cases                           # settled cases
python3 -m unittest                                       # tests
```

## The language

```
rule 207(a)(1) "hours over 40 in a workweek are owed at 1.5 times the regular rate"
    premium(E, W, Week) = max($0, cents((H - 40) * R / 2) - Credit)
    when employs(E, W)
         hours(E, W, Week) = H
         H > 40
         regular_rate(E, W, Week) = R
         Credit = sum of contract_premium(E, W, Week, _)

rule 213(a)(1) "unless the employee is exempt"
    disapplies 207(a)(1) for premium(E, W, Week)
    when employs(E, W)
         hours(E, W, Week) = _
         judged exempt_capacity(E, W)
```

| What legal text carries | Here |
|---|---|
| Exceptions, and exceptions to those | `disapplies` takes a rule out; `overrides` replaces its result |
| Definitions other rules lean on | Any conclusion can be a premise; `term` leaves a word for a contract to fill in |
| Dates in force | `from DATE until DATE at WHEN` |
| Who may create an obligation | A contract can speak only of its parties, and only once they have all signed |
| Who may change one | A contract can set aside a public rule only if that rule is `waivable` |
| Who may release one | `may_release`, an ordinary conclusion that other rules can take away |
| Words that cannot be computed | `judgment`: who answers, who may challenge, who settles it |
| Facts | `fact`: who is competent to attest it. Anyone else's word is ignored, with a warning |

A conclusion holds, does not hold, or is **undecided**: it turns on a judgment nobody has made, a
fact the parties dispute, or rules that conflict with neither prevailing. The engine does not
guess. It carries the open issue to what depends on it, and drops it where it cannot matter.

Arithmetic is exact, and money is a type: money times money is an error.

## What is where

| | |
|---|---|
| `owes/lang.py` | Syntax, parser, and what is refused before anything runs |
| `owes/engine.py` | Derivation |
| `owes/proof.py` | Showing, checking and comparing proofs |
| `owes/cli.py` | The views |
| `rules/` | Discharge; federal overtime; the exemption's salary tests; Social Security and Medicare |
| `cases/` | Worked examples from 29 CFR part 778 |

## How far it is checked

- The five settled cases are examples the regulations work themselves. They agree, but they were
  known when the rules were written, so they are a regression test and not evidence that the
  rules are right. Nothing yet tests the tax rules against a settled case.
- The salary-test chain, 207 < 213(a)(1) < 541.600(a) < 541.600(e), is tested on made-up facts.
- Random programs check the central promise: what is called decided comes out the same however the
  open questions are answered.
- `audit` rechecks each step of a proof without using the search that found it. It shares the
  arithmetic, and it trusts the engine's tables to be complete when a step says something is
  *absent*.

The rules are a reading by a language model, from section texts that were looked up on 1 December
2026 and from memory where the files say so. No lawyer has read them.

## What it does not do

- **No circular definitions.** They are refused. Some tax law is circular on purpose.
- **No income tax, and no state.** The proposed first step needs both.
- **Judgments are yes or no.** "A reasonable amount" needs a judgment that answers with a number.
- **Names are trusted.** Attestations are not signed. Anyone who writes `for court` is the court.
- **A debtor can attest its own payment.** `audit` marks it as one-sided; nothing prevents it.
- **A challenge does not suspend an answer.** The obligation stands and is marked contested.
- **Contracts do not bind later parties**, name classes of people, or benefit third parties.
- **Slow.** Every lookup scans. Fine for a payroll of a few, not for a ledger.

## Where it differs from the document

The document's example pays 40 hours at $30 and 6 at $45. Here it is 46 hours at $30 under clause 2,
and a premium of 6 hours at $15 under 207(a)(1). The total is the same; this split is the one that
still works when there is a bonus or piece rates.

The example also turns on a judgment that the law mostly settles. An hourly worker fails the salary
test, so under 541.600(a) nobody need ask whether ana is exempt under 213(a)(1). The exemption by
judgment matters for the salaried.
