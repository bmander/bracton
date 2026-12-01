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
python3 -m tests.test_withholding                         # every published withholding amount, under a minute
python3 -m owes state     examples/ana/oregon.owes        # the same November, with Oregon's share
python3 -m tests.test_oregon                              # Oregon's tables, three minutes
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
| Published schedules | `table`: one rule for each row |
| Law nobody has encoded yet | `= unencoded`: an open issue, not zero |
| Words that cannot be computed | `judgment`: who answers, who may challenge, who settles it |
| Facts | `fact`: who is competent to attest it. Anyone else's word is ignored, with a warning |

A conclusion holds, does not hold, or is **undecided**: it turns on a judgment nobody has made, a
fact the parties dispute, rules that conflict with neither prevailing, or law not yet encoded, such
as the tax tables for another year. The engine does not
guess. It carries the open issue to what depends on it, and drops it where it cannot matter.

Arithmetic is exact, and money is a type: money times money is an error.

## What is where

| | |
|---|---|
| `owes/lang.py` | Syntax, parser, and what is refused before anything runs |
| `owes/engine.py` | Derivation |
| `owes/proof.py` | Showing, checking and comparing proofs |
| `owes/cli.py` | The views |
| `rules/` | Discharge; federal overtime; the exemption's salary tests; Social Security and Medicare; federal and Oregon income tax withholding; deposit |
| `cases/` | Worked examples from 29 CFR part 778 and IRS Publication 15-T, Oregon's examples, and the published tables as CSV |
| `tools/` | Copies published tables out of their PDFs |

## How far it is checked

- **Federal income tax withholding is the cleanest test.** The rules were written from the method in IRS
  Publication 15-T (2026), worksheet 1A and the annual table, and then frozen before its other
  tables were opened. The first comparison was that each amount in its wage bracket tables is the
  percentage method at the middle of the range, rounded to the dollar. 16,408 of 17,939 agreed;
  all 1,531 misses were in the daily tables, which turned out to be in dimes. Compared to the
  dime, with no rule changed, all 17,939 agree.
- Those tables stop near $100,000 a year and use about half the rate rows. Section 4's tables by
  pay period reach the rest: 450 points, the worst off by 10 cents, against a bound of 20 cents
  set beforehand from how those tables round.
- No table touches W-4 steps 3 and 4, the fallbacks when there is no form, or exemption. Those
  have only tests worked by hand. The nonresident example in the publication agrees, but was seen
  first.
- **Oregon's tables do not agree with Oregon's formula.** The rules are the 2026 computer formula
  (150-206-436), frozen before the tables (150-206-430) were opened. As
  predicted beforehand, with the federal form the tables were taken to assume, 2,104 of 3,996
  amounts agree (2,066 if single employees with 3 or more allowances are read from that column
  instead of married). Below $50,000 a year the formula starts "263 +" and the tables leave that out: a
  difference of $263 a year, or about $22 a month. The formula's own example has it. Oregon's 2020
  tables had it too, judging by their lowest rows; the 2023 ones do not, and those of 2024 and
  2025 have it in some rows. Without it, 3,891 agree. Three smaller departures, found from the
  differences, bring it to 3,980: a federal base of $1,240 for married employees where the federal
  table has $2,480; the last row figured at its bottom; and 50 cents rounded down. Of the last 16,
  three are the cent that federal tax is rounded to, and 13 in the daily table, where the formula is
  a dollar low, are unexplained.
  The adjustments were fitted afterwards, so they describe the tables and prove nothing. The rules
  still follow the formula.
- The formula also contradicts itself, with figures left over from 2025. The readings taken are at
  the head of `rules/oregon.owes`. Nothing tests the phase-outs or the 9.9 percent row but hand
  calculation, since the tables stop near $51,000.
- The cases from 29 CFR part 778 agree, but were known when the rules were written, so they are a
  regression test and not evidence. Social Security and Medicare have no settled case.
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
- **No income tax return.** Withholding is federal and Oregon, for 2026 only. Every wage is treated
  as regular: no flat rates for bonuses, no pre-tax deductions. Oregon's transit tax, paid leave
  and workers' benefit contributions are not encoded, nor work partly outside the state.
- **One method.** An employer may choose between the percentage and wage bracket methods, which
  differ by a dollar or so. Only the first is encoded. In Oregon the choice is worth $263 a year.
- **What should be withheld is taken as what was.** A short deduction is not a fact the rules see.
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
