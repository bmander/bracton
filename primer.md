# A primer on the Bracton language

Bracton is a language for working out who owes whom. You give it rules and a record of events;
it tells you what each party owes, with a proof. [who-owes-whom.md](who-owes-whom.md) explains
the design, and the [overview](docs/overview.md#how-far-it-is-checked) says how thoroughly the
encoded law is checked. The parser, `src/lang.rs`, has the last word: where it and this primer
disagree, the parser is right.

Part 1 builds one example in eighteen steps, from a two-line rule to an ordinance, a contract and
a ledger that together use most of the language. Each step adds one idea. Part 2 is a reference.

Every output shown was copied from a real run.

**To follow along**, make a folder `scratch/` beside `rules/` and run the commands from the top
of the repository. The example grows in three files: `scratch/delivery.brac` (the rules),
`scratch/contract.brac` (from step 5) and `scratch/spring.brac` (the events).

---

# Part 1: step by step

## Step 1. Hello, world

A made-up ordinance: a courier who delivers a parcel for a shop is owed $5 within a week.

**`scratch/delivery.brac`**

```bracton
public delivery "A made-up ordinance on parcel couriers"

term owes(Debtor, Creditor, Kind, Period) = Amount "an obligation"

fact delivered(Shop, Courier, Day) "the courier delivered a parcel for the shop"
    attested by Shop or Courier

rule 1 "a parcel delivered is paid $5 within a week"
    owes(S, C, :carriage, Day) = $5  due Day + 7
    when
        delivered(S, C, Day)
```

**`scratch/spring.brac`**

```bracton
ledger spring "Corner Shop and Quick Bikes"

use scratch.delivery

event delivered(corner_shop, quick_bikes, 2026-03-02) on 2026-03-02 attested by quick_bikes
event delivered(corner_shop, quick_bikes, 2026-03-03) on 2026-03-03 attested by quick_bikes
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes $5.00 for carriage, 2026-03-02, due 2026-03-09
corner_shop owes quick_bikes $5.00 for carriage, 2026-03-03, due 2026-03-10
```

In this example:

- **Files and blocks.** A file is a sequence of blocks. A block starts at the left margin with a
  keyword, and the indented lines under it belong to it. `#` starts a comment.
- **The first block says what kind of file it is.** `public` holds rules anyone is bound by;
  `ledger` holds events. The word after it (`delivery`, `spring`) is the file's name.
- **`use`** brings in another file, named by its path from the project's root with dots for
  slashes: `scratch.delivery` is `scratch/delivery.brac`, whichever file the line is in. The root
  is the folder that holds `bracton.toml`, here the repository. A ledger uses the rules that apply
  to it.
- **Atoms.** `delivered(corner_shop, quick_bikes, 2026-03-02)` is a predicate and its arguments.
- **In a rule, a name is a variable**: `S`, `C` and `Day` stand for whatever matches. **A name
  after a colon is a symbol**: a party, a kind, anything named. `:carriage` is the kind of
  obligation. **In a ledger nothing can be a variable**, so a name there is a symbol, and needs
  no colon: `corner_shop`.
- **Case is not significant**, and a name can be in any script: `家賃(貸主, 借主, 月)` would do as well.
- **A `fact`** is something that happens and is recorded. Its declaration says who may attest it.
- **A `rule`** has a label (`1`), a gloss (the text it encodes, which appears in every proof), a
  conclusion on one line, and, under `when`, its premises, one to a line. It fires once for every
  way its premises match: two deliveries, two obligations.
- **An `event`** records a fact: the atom, the date it was recorded, and who attests it.
- **`owes`** is the conclusion the system exists to reach. Its four arguments are debtor, creditor, kind and period;
  its value is the amount; and a rule that concludes it must say when it is `due`.
- **`term`** declares a word that rules will define. More on it in step 5.

## Step 2. Values

Couriers are paid by the month, so the record becomes a count. Replace the fact and the rule:

```bracton
fact parcels(Shop, Courier, Month) = N "parcels delivered in the month"
    attested by Shop or Courier

rule 1 "parcels delivered in a month are paid $5 each, by the 15th of the next"
    owes(S, C, :carriage, Month) = N * $5  due next_month(Month, 15)
    when
        parcels(S, C, Month) = N
```

and the events:

```bracton
# Months are named by their first day.
event parcels(corner_shop, quick_bikes, 2026-03-01) = 120 on 2026-03-31 attested by quick_bikes
event parcels(corner_shop, quick_bikes, 2026-04-01) = 140 on 2026-04-30 attested by quick_bikes
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
corner_shop owes quick_bikes $700.00 for carriage, 2026-04-01, due 2026-05-15
```

- **An atom can have a value**: `parcels(...) = N`. An atom without `=` is either yes or no.
- **A premise binds variables.** `parcels(S, C, Month) = N` binds all four.
- **Values** are symbols, numbers (`120`), amounts (`$5`), dates (`2026-03-01`), percentages,
  strings and `yes`/`no`. **Arithmetic is exact**, and **an amount carries its unit**: `N * $5`
  is dollars; `$5 * $5` is an error. Step 16 has other units.
- **Functions**: `next_month(Month, 15)` is the 15th of the following month. The reference lists
  them all.

`explain` shows the proof:

```console
$ bracton explain scratch/spring.brac --about 2026-03-01
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
  owes(corner_shop, quick_bikes, carriage, 2026-03-01) = $600.00    delivery/1
      “parcels delivered in a month are paid $5 each, by the 15th of the next”
    parcels(corner_shop, quick_bikes, 2026-03-01) = 120    [attested by quick_bikes, 2026-03-31]
```

Rule labels are qualified by the file's name: rule `1` in `delivery` is `delivery/1`.

## Step 3. Who may say so

Replace the two `parcels` events with these:

```bracton
event parcels(corner_shop, quick_bikes, 2026-03-01) = 120 on 2026-03-31
    attested by quick_bikes via "dispatch app", corner_shop
event parcels(corner_shop, quick_bikes, 2026-04-01) = 140 on 2026-04-30
    attested by quick_bikes via "dispatch app"
event parcels(corner_shop, quick_bikes, 2026-04-01) = 138 on 2026-04-30
    attested by corner_shop via "receipts"
event parcels(corner_shop, quick_bikes, 2026-05-01) = 90 on 2026-05-31
    attested by slow_vans
```

```console
$ bracton state scratch/spring.brac
warning: spring.brac:12: parcels(corner_shop, quick_bikes, 2026-05-01) ignored: slow_vans cannot attest it, only corner_shop or quick_bikes
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
    disputed: parcels(corner_shop, quick_bikes, 2026-04-01): 140 according to quick_bikes (dispatch app); 138 according to corner_shop (receipts)
```

- `attested by Shop or Courier` in the declaration says who is **competent**. An event attested
  by anyone else is ignored with a warning, not an error, so read the warnings.
- `via "..."` says how they know. Several attesters are separated by commas. A block can run over
  several lines.
- Several events that give an atom the same value make one fact, attested by all of them.
- **Different values for the same atom are a dispute.** Anything that depends on the atom is
  **undecided**, and the engine says why instead of guessing. Step 9 says more about undecided
  results.

Take out the `138` and `slow_vans` events before going on.

## Step 4. Adding up

Late parcels forfeit half their pay, so a month's pay has parts. Add a fact and replace the rule:

```bracton
fact late(Shop, Courier, Month) = N "parcels delivered after the promised day"
    attested by Shop

rule 1 "a parcel delivered pays $5"
    earned(S, C, Month, :parcels) = N * $5
    when
        parcels(S, C, Month) = N

rule 2 "a late parcel forfeits half its pay"
    earned(S, C, Month, :lateness) = -L * $5 / 2
    when
        late(S, C, Month) = L

rule 3 "what is earned in a month is owed by the 15th of the next"
    owes(S, C, :carriage, Month) = cents(T)  due next_month(Month, 15)
    when
        parcels(S, C, Month) = _
        T = sum of earned(S, C, Month, _)
        T > 0
```

and record the lateness:

```bracton
event late(corner_shop, quick_bikes, 2026-04-01) = 6 on 2026-04-30
    attested by corner_shop
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
corner_shop owes quick_bikes $685.00 for carriage, 2026-04-01, due 2026-05-15
```

- **Rules can conclude anything**, not only `owes`. `earned` is not declared: a predicate that a
  rule concludes needs no declaration. Rules read each other's conclusions.
- **A predicate and its arguments are a key, and a key has one value.** The two parts of the
  month's pay have different keys because the last argument differs (`parcels`, `lateness`).
  Had rule 2 also concluded `earned(S, C, Month, :parcels)`, the rules would conflict:

  ```
  corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
      conflict: earned(corner_shop, quick_bikes, 2026-04-01, parcels): $700.00 by delivery/1; -$15.00 by delivery/2
  ```

- `_` matches anything and binds nothing.
- `T = sum of earned(S, C, Month, _)` adds up the values of every match.
- **A premise can be a comparison**: `T > 0`. A sum of nothing is `0`, and without this line a
  month with nothing earned would still owe `$0.00`.
- `cents()` rounds an amount to the nearest cent, halves up.

## Step 5. Contracts and terms

The rate should be agreed between the parties, not fixed by the ordinance. In
`scratch/delivery.brac`, replace the `term owes` line with

```bracton
use rules.settlement
```

which declares `owes`, signatures and payments (step 15). Then add a term, and make rules 1 and 2
read it:

```bracton
term rate(Shop, Courier) = Price "what one parcel pays"

rule 1 "a parcel delivered pays the agreed rate"
    earned(S, C, Month, :parcels) = N * R
    when
        parcels(S, C, Month) = N
        rate(S, C) = R

rule 2 "a late parcel forfeits half its pay"
    earned(S, C, Month, :lateness) = -L * R / 2
    when
        late(S, C, Month) = L
        rate(S, C) = R
```

**`scratch/contract.brac`**

```bracton
contract shop_bikes "Carriage agreement of 1 December 2025" between corner_shop, quick_bikes

use scratch.delivery

rule clause-1 "each parcel pays $4.25"
    rate(:corner_shop, :quick_bikes) = $4.25
```

In `scratch/spring.brac`, use the contract instead of the rules, and record the signatures:

```bracton
use scratch.contract

event signed(shop_bikes, corner_shop) on 2025-12-01 attested by corner_shop
event signed(shop_bikes, quick_bikes) on 2025-12-01 attested by quick_bikes
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes $510.00 for carriage, 2026-03-01, due 2026-04-15; $510.00 outstanding
corner_shop owes quick_bikes $582.25 for carriage, 2026-04-01, due 2026-05-15; $582.25 outstanding
```

- **A `term`** declares a word the rules use but leave to a contract, or to other rules, to
  define. A rule that reads a term nobody has defined does not fire.
- **A `contract`** is a set of rules like a `public` one, naming its parties after `between`.
- **It binds nobody until everybody has signed.** Every rule in it has the hidden premises
  `signed(shop_bikes, corner_shop)` and `signed(shop_bikes, quick_bikes)`. Take out one
  signature and nothing is owed at all.
- **It speaks only of its parties**: the first two arguments of anything it concludes must be
  its parties. A clause
  `rate(:corner_shop, :slow_vans) = $3` is refused before anything runs:

  ```
  error: contract.brac:8: a contract between corner_shop and quick_bikes can only speak of them
  ```

- The proof now reaches into the contract:

  ```
      rate(corner_shop, quick_bikes) = $4.25    shop_bikes/clause-1
          “each parcel pays $4.25”
        signed(shop_bikes, corner_shop)    [attested by corner_shop, 2025-12-01]
        signed(shop_bikes, quick_bikes)    [attested by quick_bikes, 2025-12-01]
  ```

## Step 6. Exceptions that replace: `overrides`

The ordinance sets a floor. Add after rule 1:

```bracton
rule 1-floor "but never less than $4.50"
    overrides 1
    earned(S, C, Month, :parcels) = N * $4.50
    when
        parcels(S, C, Month) = N
        rate(S, C) = R
        R < $4.50
```

and add December to the ledger:

```bracton
event parcels(corner_shop, quick_bikes, 2025-12-01) = 100 on 2025-12-31
    attested by quick_bikes via "dispatch app", corner_shop
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes $450.00 for carriage, 2025-12-01, due 2026-01-15; $450.00 outstanding
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; $540.00 outstanding
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $617.25 outstanding
```

Where `1-floor` holds for a key, it **replaces** rule `1`'s conclusion for that key. Without
`overrides 1` the two would conflict. A rule can only override rules that conclude the same
predicate. The proof shows the value it replaced:

```
    earned(corner_shop, quick_bikes, 2026-03-01, parcels) = $540.00    delivery/1-floor
        “but never less than $4.50”
      ...
      R $4.25 < $4.50
      prevails over delivery/1, under which $510.00
```

Where an exception fails, the proof shows that it was considered and why it failed. Had the
contract said $5, the proof would show `except under delivery/1-floor?  no: not R $5.00 < $4.50`.

`overrides` takes several labels, separated by spaces. A rule in another file is named with its
file: `overrides flsa/207(a)(1)`. Priority is transitive: if A overrides B and B overrides C, A
overrides C.

## Step 7. Tables

The floor changes each year. Add a table and make `1-floor` read it:

```bracton
table floor "the least a parcel may pay"
    least_rate(Year) = Price
    row 2026 $4.50
    row 2027 $4.75

rule 1-floor "but never less than the floor for the year"
    overrides 1
    earned(S, C, Month, :parcels) = N * Least
    when
        parcels(S, C, Month) = N
        rate(S, C) = R
        least_rate(year(Month)) = Least
        R < Least
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes $425.00 for carriage, 2025-12-01, due 2026-01-15; $425.00 outstanding
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; $540.00 outstanding
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $617.25 outstanding
```

- The first line of a table is the pattern every row fills in. Each `row` gives values for
  its variables, in order. **Each row is a rule**, labelled with the table's label.
- Premises are read top to bottom. `least_rate(year(Month))` can use `Month` because an earlier
  premise bound it; the other way round is refused before anything runs.

December dropped to $425: the table has no row for 2025, so `1-floor` did not match, and nothing
said so. The next two steps deal with this kind of silence.

## Step 8. Absence: `not`

A courier with no contract is paid the floor. Add:

```bracton
rule 1-unagreed "with no rate agreed, the floor"
    earned(S, C, Month, :parcels) = N * Least
    when
        parcels(S, C, Month) = N
        not rate(S, C) = _
        least_rate(year(Month)) = Least
```

and a second courier:

```bracton
# Slow Vans has no contract with the shop.
event parcels(corner_shop, slow_vans, 2026-03-01) = 30 on 2026-03-31
    attested by slow_vans
```

```console
$ bracton explain scratch/spring.brac --about slow_vans
corner_shop owes slow_vans $135.00 for carriage, 2026-03-01, due 2026-04-15
  owes(corner_shop, slow_vans, carriage, 2026-03-01) = $135.00    delivery/3
      “what is earned in a month is owed by the 15th of the next”
    parcels(corner_shop, slow_vans, 2026-03-01) = 30    [attested by slow_vans, 2026-03-31]
    earned(corner_shop, slow_vans, 2026-03-01, parcels) = $135.00    delivery/1-unagreed
        “with no rate agreed, the floor”
      parcels(corner_shop, slow_vans, 2026-03-01) = 30    [attested by slow_vans, 2026-03-31]
      no rate(corner_shop, slow_vans)
      least_rate(2026) = $4.50    delivery/floor
          “the least a parcel may pay”
    T $135.00 > 0
```

Here `rate` is a term. With no rule concluding a rate, `not rate(S, C) = _` holds.
With `where`, a match counts only when it meets the conditions.
Variables that first appear inside a `not` are local to it:

```
not w4(E, W, Earlier) = _ where Earlier < From
```

**A fact is open by default.** Suppose the courier can claim a waiver.

```bracton
fact waived(Shop, Courier)
    attested by Courier
```

If the ledger says nothing about a waiver for this pair, both `waived(S, C)` and
`not waived(S, C)` leave a rule undecided once S and C are known. The interview asks
the courier. A negative answer is part of the ledger.

```bracton
event not waived(corner_shop, slow_vans) on 2026-03-31 attested by slow_vans
```

This means the same as `event waived(corner_shop, slow_vans) = no`. A contrary
attestation opens a dispute. If the law itself presumes no waiver, instead write
`otherwise no` under `attested by Courier`. A proof using the presumption says so.
An attestation of a waiver then replaces that default.

## Step 9. Law not yet written: `unencoded`

Add:

```bracton
rule 1-unlisted "the floor for a year not in the table"
    earned(S, C, Month, :parcels) = unencoded
    when
        parcels(S, C, Month) = _
        not least_rate(year(Month)) = _
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes ? for carriage, 2025-12-01: undecided
    gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; $540.00 outstanding
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $617.25 outstanding
corner_shop owes slow_vans $135.00 for carriage, 2026-03-01, due 2026-04-15; $135.00 outstanding
```

`= unencoded` marks law that applies here but that nobody has written down. It is an open issue,
not zero. Rule 1 says $425; rule `1-unlisted` says the answer may be something else; so December
is **undecided**. A conclusion holds, does not hold, or is undecided, and anything that depends on
an undecided conclusion is undecided too. Every undecided result traces back to one of these
issues:

| Issue | Means |
|---|---|
| `disputed` | attested facts that disagree (step 3) |
| `conflict` | rules that give different values for one key, neither prevailing (step 4) |
| `inconsistent` | premises the law says cannot all be so ([Contradictions](#contradictions)) |
| `gap` | law marked `unencoded` |
| `judgment` | a question nobody has answered (step 11) |
| `error` | arithmetic that makes no sense, such as dollars times dollars, or dollars plus yen |

A table can say this for itself: `table floor "the least a parcel may pay" otherwise unencoded`
makes a lookup with no row for its key a gap, without a rule like `1-unlisted`. It works only where
the lookup supplies the key, as `least_rate(year(Month))` does.

An issue is dropped where it cannot matter: two rules that give the same value do not conflict,
and an open question under a rule that fails anyway changes nothing. So a result reported as
decided comes out the same however the open questions are answered.

## Step 10. Exceptions that remove: `disapplies`

A shop may let a month's lateness pass. Add a fact and an exception to rule 2:

```bracton
fact waived_lateness(Shop, Courier, Month) "the shop let the month's lateness pass"
    attested by Shop

rule 2(a) "unless the shop lets it pass"
    disapplies 2 for earned(S, C, Month, :lateness)
    when
        waived_lateness(S, C, Month)
```

```bracton
event waived_lateness(corner_shop, quick_bikes, 2026-04-01) on 2026-05-02 attested by corner_shop
```

April goes from $617.25 to $630.00.

A rule with `disapplies LABEL for ATOM` concludes nothing. It takes the rule out of play for the
keys `ATOM` names, and puts nothing in its place. Unlike `overrides`, it is not transitive: **an
exception to an exception brings the general rule back**, which is how statutes are written.
`rules/flsa.brac` uses this throughout, for exemptions and the limits on them.

Labels may be citations: `2(a)`, `207(a)(1)`, `541.600(a)-basis`. A label is one word.

## Step 11. Judgments

Whether lateness is excused should not be up to the shop alone. It is a judgment. Replace the
fact `waived_lateness` with:

```bracton
judgment excused(Shop, Courier, Month)
    "Were {Courier}'s late deliveries in {Month} caused by {Shop}, or by something nobody could foresee?"
    answered by Courier
    open to Shop
    settled by :court
```

and rule `2(a)` with:

```bracton
rule 2(a) "unless the lateness is excused"
    disapplies 2 for earned(S, C, Month, :lateness)
    when
        late(S, C, Month) = _
        judged excused(S, C, Month)
```

Remove the `waived_lateness` event.

```console
$ bracton state scratch/spring.brac --about 2026-04-01
corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
    judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?

$ bracton ask scratch/spring.brac
gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
    to be answered by quick_bikes
    open to challenge by corner_shop
    settled by court
    corner_shop owes quick_bikes for carriage, 2026-04-01:  if yes $630.00, if no $617.25
```

- A judgment is a question no rule can answer: "reasonable", "bona fide", "in the capacity of".
  The system reasons formally up to these words, not through them.
- It names the question (with `{Variable}` filled in), who answers it first, who may challenge
  that answer, and who settles it. Each of these parties is a variable from the arguments or a
  symbol, like `:court`.
- A rule reads it only with `judged` (holds if the answer is yes) or `judged not` (if no).
- Until it is answered, anything that depends on it is undecided, and `ask` shows the result each
  answer would give.
- The question can go on its own line, starting with `"`. So can a rule's gloss.

## Step 12. Answers and challenges

Add to the ledger:

```bracton
answer excused(corner_shop, quick_bikes, 2026-04-01) is yes on 2026-05-02
    by dispatcher for quick_bikes because "the bridge was shut for two days"
challenge excused(corner_shop, quick_bikes, 2026-04-01) on 2026-05-04
    by corner_shop because "the closure was announced a week ahead"
answer excused(corner_shop, quick_bikes, 2026-04-01) is no on 2026-06-20
    by small_claims for court because "the closure was announced, and another route was open"
```

`--as-of` counts only records made on or before a date. On 10 May the courier has answered and
the shop has challenged:

```console
$ bracton state scratch/spring.brac --as-of 2026-05-10 --about 2026-04-01
corner_shop owes quick_bikes $630.00 for carriage, 2026-04-01, due 2026-05-15; $630.00 outstanding

$ bracton ask scratch/spring.brac --as-of 2026-05-10
gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
contested: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
    answered yes by dispatcher for quick_bikes: the bridge was shut for two days
    challenged by corner_shop, 2026-05-04: the closure was announced a week ahead
    corner_shop owes quick_bikes for carriage, 2026-04-01:  if yes $630.00, if no $617.25
```

Without `--as-of`, the court's answer stands, and April is $617.25.

- `by` is the person who answered; `for` is the party they answer for, which must be the one the
  judgment names to answer or to settle. Anyone else's answer is ignored with a warning.
- Among first answers, the latest stands. **An answer for the party that settles is final.**
- Only the party the judgment is `open to` may challenge. **A challenge does not suspend the
  answer**: the obligation stands, marked contested, until it is settled.
- An answer covers only its exact arguments: this one says nothing about May.

## Step 13. Dates in force

The shop also records two late parcels in March:

```bracton
event late(corner_shop, quick_bikes, 2026-03-01) = 2 on 2026-03-31
    attested by corner_shop
```

March is now undecided, waiting on whether its lateness was excused. But suppose the forfeit only
took effect in April. Add a line at the end of rule 2:

```bracton
rule 2 "a late parcel forfeits half its pay"
    earned(S, C, Month, :lateness) = -L * R / 2
    when
        late(S, C, Month) = L
        rate(S, C) = R
    from 2026-04-01 at Month
```

March is back to $540.00, and `ask` reports March's question as one nobody need answer:

```
not needed: Were quick_bikes's late deliveries in 2026-03-01 caused by corner_shop, or by something nobody could foresee?
    nothing owed turns on the answer
```

`from DATE`, `until DATE` or both, then `at EXPR`: the rule is in force for a match only if `EXPR`
falls in the period, both ends included. Give several lines for several periods. `EXPR` is the
date the matter is about (here the month), not the date the program is run. The rules in `rules/`
mostly do this with ordinary premises instead (`Week < 2020-01-01`) or with tables keyed by year.

## Step 14. What a contract may waive

Mark rule 2 as one the parties may set aside:

```bracton
rule 2 "a late parcel forfeits half its pay"
    waivable
    ...
```

Now the contract could say:

```bracton
rule clause-2 "lateness forfeits nothing"
    disapplies delivery/2 for earned(:corner_shop, :quick_bikes, Month, :lateness)
    when
        late(:corner_shop, :quick_bikes, Month) = _
```

and April would be $630.00 whatever the court said. The floor is not waivable, so a clause that
disapplies `delivery/1-floor` is refused before anything runs:

```
error: contract.brac:8: a contract cannot set aside delivery/1-floor: that rule is not marked waivable
```

A contract may override another contract only if both are between the same parties. Leave
`waivable` on rule 2 and take `clause-2` out again.

## Step 15. Payment and release

Add to the ledger:

```bracton
event paid(corner_shop, quick_bikes, carriage, 2026-03-01, transfer_1) = $540 on 2026-04-10
    attested by corner_shop, quick_bikes
event paid(corner_shop, quick_bikes, carriage, 2026-04-01, transfer_2) = $600 on 2026-05-12
    attested by corner_shop, quick_bikes
event released(quick_bikes, corner_shop, carriage, 2026-04-01, email) = $17.25 on 2026-07-02
    attested by quick_bikes
```

```console
$ bracton state scratch/spring.brac --as-of 2026-06-30
corner_shop owes quick_bikes ? for carriage, 2025-12-01: undecided
    gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; discharged
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $17.25 outstanding, overdue on 2026-06-30
corner_shop owes slow_vans $135.00 for carriage, 2026-03-01, due 2026-04-15; $135.00 outstanding, overdue on 2026-06-30
```

After 2 July, April is discharged too. `rules/settlement.brac` is short and worth reading. A
payment attested by either side discharges its amount, if it is in the unit owed. A release
attested by the creditor discharges its amount, if the creditor **may** release it. `outstanding`
is the amount owed less the amount discharged.

`may_release` is an ordinary conclusion, so other rules can take the power away. The Fair Labor
Standards Act does, for a week's wages that include overtime:

```bracton
rule 541.4 "a worker cannot waive what the Act gives"
    disapplies settlement/power-to-release for may_release(W, E, :wages, Week)
    when
        premium(E, W, Week) = P
        P > 0
```

## Step 16. Other units

The shop runs short of cash in May and pays in its own vouchers. In `scratch/contract.brac`, add
after the `use` line

```bracton
unit vouchers "Corner Shop vouchers, good for anything in the shop" minor 2
```

and to the ledger:

```bracton
event parcels(corner_shop, quick_bikes, 2026-05-01) = 100 on 2026-05-31
    attested by quick_bikes via "dispatch app", corner_shop
event paid(corner_shop, quick_bikes, carriage, 2026-05-01, book_1) = 425 vouchers on 2026-06-05
    attested by corner_shop, quick_bikes
```

```console
$ bracton state scratch/spring.brac --about 2026-05-01
corner_shop owes quick_bikes $450.00 for carriage, 2026-05-01, due 2026-06-15; $450.00 outstanding
```

Vouchers are not dollars, so they pay nothing. Add to the contract:

```bracton
rule clause-2 "the shop may pay in its vouchers, at a dollar each"
    accepts(:quick_bikes, :corner_shop, :carriage, :vouchers) = $1 / 1 vouchers
```

```console
$ bracton state scratch/spring.brac --about 2026-05-01
corner_shop owes quick_bikes $450.00 for carriage, 2026-05-01, due 2026-06-15; $25.00 outstanding
```

- **A `unit`** has a name, a gloss, `minor` (the decimal places of its smallest part) and,
  optionally, `written` (a sign written before its amounts). `$` is the US dollar and is built in.
  `rules/currencies.brac` declares the currencies of ISO 4217: `€1,470.50`, `800 JPY`. Scrip,
  points and hours are units too.
- **An amount is a number and a unit**: `425 vouchers`. A number followed by a name that is not a
  declared unit is refused: without the `unit` line, the error ends `no unit is called vouchers`.
- **Units multiply and divide.** `$1 / 1 vouchers` is a rate in dollars per voucher, and 425
  vouchers at that rate is $425.00. Had the clause said `= 1`, the voucher payment would come to
  425 vouchers, which cannot be taken from dollars owed, and May would read `what is left is
  undecided`. Dollars plus vouchers is an error, as dollars times dollars is.
- **Nothing converts one unit into another except a rule.** A rate of exchange is a fact someone
  attests or a table someone publishes, and the proof says which.
- **A payment counts only in the unit owed**, or in another unit the creditor `accepts` at a
  rate, if the creditor **may** accept it. Like `may_release`, `may_accept` is an ordinary
  conclusion that other rules can take away: under the Fair Labor Standards Act, scrip does not pay wages (rule `531.34` in
  `rules/flsa.brac`).

## Step 17. Cases

A case is a ledger with a known outcome. Cases test rules against worked examples, settled
disputes and published tables. Make `scratch/cases/` and put in it:

**`scratch/cases/april-excused.brac`**

```bracton
case april_excused "The court excuses April's lateness"

use scratch.contract

event signed(shop_bikes, corner_shop) on 2025-12-01 attested by corner_shop
event signed(shop_bikes, quick_bikes) on 2025-12-01 attested by quick_bikes
event parcels(corner_shop, quick_bikes, 2026-04-01) = 140 on 2026-04-30 attested by quick_bikes
event late(corner_shop, quick_bikes, 2026-04-01) = 6 on 2026-04-30 attested by corner_shop
answer excused(corner_shop, quick_bikes, 2026-04-01) is yes on 2026-06-20
    by small_claims for court because "a flood closed the only road"

expect owes(corner_shop, quick_bikes, carriage, 2026-04-01) = $630
expect no earned(corner_shop, quick_bikes, 2026-04-01, lateness)
```

**`scratch/cases/april-open.brac`**: a copy of `april-excused.brac` headed
`case april_open "Nobody has answered whether April's lateness is excused"`, without the `answer`,
and with only this `expect`:

```bracton
expect asks excused(corner_shop, quick_bikes, 2026-04-01)
```

**`scratch/cases/next-year.brac`**: headed `case next_year "No floor is published for 2028"`, with
the same `use` line and signatures, and:

```bracton
event parcels(corner_shop, quick_bikes, 2028-01-01) = 10 on 2028-01-31 attested by quick_bikes

expect owes(corner_shop, quick_bikes, carriage, 2028-01-01) = $42.50
```

```console
$ bracton cases scratch/cases
agrees   april-excused: The court excuses April's lateness
agrees   april-open: Nobody has answered whether April's lateness is excused
DIFFERS  next-year: No floor is published for 2028
    owes(corner_shop, quick_bikes, carriage, 2028-01-01): settled at $42.50, but undecided: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2028-01-01, parcels)
2 of 3 settled cases come out as they were settled
```

| | Passes when |
|---|---|
| `expect ATOM = VALUE` | it is derived, decided, with that value, and its proof checks |
| `expect ATOM = VALUE within X` | the same, to within `X`, for a source that rounds (see `cases/seattle/`) |
| `expect no ATOM` | nothing is derived for it, decided or not |
| `expect asks JUDGMENT(...)` | something undecided turns on that judgment |
| `expect undecided ATOM because "WORDS"` | it is derived but undecided, and one of its open issues says the words |

A warning, or a case that expects nothing, also counts as a difference.

## Step 18. Two sets of books

Copy `spring.brac` to `shop.brac`, rename the ledger `shop`, and replace March's `parcels` event
with the shop's count:

```bracton
event parcels(corner_shop, quick_bikes, 2026-03-01) = 118 on 2026-03-31
    attested by corner_shop via "receipts"
```

`reconcile` finds where two derivations diverge, at a fact or at a rule:

```console
$ bracton reconcile scratch/spring.brac scratch/shop.brac
corner_shop owes quick_bikes for carriage, 2025-12-01: undecided, agreed
corner_shop owes quick_bikes for carriage, 2026-03-01: spring has $540.00, shop has $531.00
    they part on a fact: parcels(corner_shop, quick_bikes, 2026-03-01)
        spring: 120, attested by quick_bikes (dispatch app), corner_shop, 2026-03-31
        shop: 118, attested by corner_shop (receipts), 2026-03-31
corner_shop owes quick_bikes for carriage, 2026-04-01: $617.25, agreed
corner_shop owes quick_bikes for carriage, 2026-05-01: $450.00, agreed
corner_shop owes slow_vans for carriage, 2026-03-01: $135.00, agreed
```

`audit` rechecks each proof independently of the search that found it, and lists the facts it
rests on, marking those that only one side attests:

```console
$ bracton audit scratch/spring.brac --about 2026-04-01
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15
    proof checked
    one side only  parcels(corner_shop, quick_bikes, 2026-04-01) = 140    [attested by quick_bikes (dispatch app), 2026-04-30]
    one side only  signed(shop_bikes, corner_shop)    [attested by corner_shop, 2025-12-01]
    one side only  signed(shop_bikes, quick_bikes)    [attested by quick_bikes, 2025-12-01]
    one side only  late(corner_shop, quick_bikes, 2026-04-01) = 6    [attested by corner_shop, 2026-04-30]
    judgment       excused(corner_shop, quick_bikes, 2026-04-01)?  no: judged by small_claims for court, 2026-06-20
```

## The whole example

**`scratch/delivery.brac`**

```bracton
public delivery "A made-up ordinance on parcel couriers"

use rules.settlement

fact parcels(Shop, Courier, Month) = N "parcels delivered in the month"
    attested by Shop or Courier
fact late(Shop, Courier, Month) = N "parcels delivered after the promised day"
    attested by Shop

term rate(Shop, Courier) = Price "what one parcel pays"

judgment excused(Shop, Courier, Month)
    "Were {Courier}'s late deliveries in {Month} caused by {Shop}, or by something nobody could foresee?"
    answered by Courier
    open to Shop
    settled by :court

table floor "the least a parcel may pay"
    least_rate(Year) = Price
    row 2026 $4.50
    row 2027 $4.75

rule 1 "a parcel delivered pays the agreed rate"
    earned(S, C, Month, :parcels) = N * R
    when
        parcels(S, C, Month) = N
        rate(S, C) = R

rule 1-floor "but never less than the floor for the year"
    overrides 1
    earned(S, C, Month, :parcels) = N * Least
    when
        parcels(S, C, Month) = N
        rate(S, C) = R
        least_rate(year(Month)) = Least
        R < Least

rule 1-unagreed "with no rate agreed, the floor"
    earned(S, C, Month, :parcels) = N * Least
    when
        parcels(S, C, Month) = N
        not rate(S, C) = _
        least_rate(year(Month)) = Least

rule 1-unlisted "the floor for a year not in the table"
    earned(S, C, Month, :parcels) = unencoded
    when
        parcels(S, C, Month) = _
        not least_rate(year(Month)) = _

rule 2 "a late parcel forfeits half its pay"
    waivable
    earned(S, C, Month, :lateness) = -L * R / 2
    when
        late(S, C, Month) = L
        rate(S, C) = R
    from 2026-04-01 at Month

rule 2(a) "unless the lateness is excused"
    disapplies 2 for earned(S, C, Month, :lateness)
    when
        late(S, C, Month) = _
        judged excused(S, C, Month)

rule 3 "what is earned in a month is owed by the 15th of the next"
    owes(S, C, :carriage, Month) = cents(T)  due next_month(Month, 15)
    when
        parcels(S, C, Month) = _
        T = sum of earned(S, C, Month, _)
        T > 0
```

**`scratch/contract.brac`**

```bracton
contract shop_bikes "Carriage agreement of 1 December 2025" between corner_shop, quick_bikes

use scratch.delivery

unit vouchers "Corner Shop vouchers, good for anything in the shop" minor 2

rule clause-1 "each parcel pays $4.25"
    rate(:corner_shop, :quick_bikes) = $4.25

rule clause-2 "the shop may pay in its vouchers, at a dollar each"
    accepts(:quick_bikes, :corner_shop, :carriage, :vouchers) = $1 / 1 vouchers
```

**`scratch/spring.brac`**

```bracton
ledger spring "Corner Shop and Quick Bikes"

use scratch.contract

event signed(shop_bikes, corner_shop) on 2025-12-01 attested by corner_shop
event signed(shop_bikes, quick_bikes) on 2025-12-01 attested by quick_bikes

# Months are named by their first day.
event parcels(corner_shop, quick_bikes, 2025-12-01) = 100 on 2025-12-31
    attested by quick_bikes via "dispatch app", corner_shop
event parcels(corner_shop, quick_bikes, 2026-03-01) = 120 on 2026-03-31
    attested by quick_bikes via "dispatch app", corner_shop
event late(corner_shop, quick_bikes, 2026-03-01) = 2 on 2026-03-31
    attested by corner_shop
event parcels(corner_shop, quick_bikes, 2026-04-01) = 140 on 2026-04-30
    attested by quick_bikes via "dispatch app"
event late(corner_shop, quick_bikes, 2026-04-01) = 6 on 2026-04-30
    attested by corner_shop
event parcels(corner_shop, quick_bikes, 2026-05-01) = 100 on 2026-05-31
    attested by quick_bikes via "dispatch app", corner_shop

# Slow Vans has no contract with the shop.
event parcels(corner_shop, slow_vans, 2026-03-01) = 30 on 2026-03-31
    attested by slow_vans

answer excused(corner_shop, quick_bikes, 2026-04-01) is yes on 2026-05-02
    by dispatcher for quick_bikes because "the bridge was shut for two days"
challenge excused(corner_shop, quick_bikes, 2026-04-01) on 2026-05-04
    by corner_shop because "the closure was announced a week ahead"
answer excused(corner_shop, quick_bikes, 2026-04-01) is no on 2026-06-20
    by small_claims for court because "the closure was announced, and another route was open"

event paid(corner_shop, quick_bikes, carriage, 2026-03-01, transfer_1) = $540 on 2026-04-10
    attested by corner_shop, quick_bikes
event paid(corner_shop, quick_bikes, carriage, 2026-04-01, transfer_2) = $600 on 2026-05-12
    attested by corner_shop, quick_bikes
event released(quick_bikes, corner_shop, carriage, 2026-04-01, email) = $17.25 on 2026-07-02
    attested by quick_bikes
event paid(corner_shop, quick_bikes, carriage, 2026-05-01, book_1) = 425 vouchers on 2026-06-05
    attested by corner_shop, quick_bikes
```

```console
$ bracton state scratch/spring.brac
corner_shop owes quick_bikes ? for carriage, 2025-12-01: undecided
    gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; discharged
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; discharged
corner_shop owes quick_bikes $450.00 for carriage, 2026-05-01, due 2026-06-15; $25.00 outstanding
corner_shop owes slow_vans $135.00 for carriage, 2026-03-01, due 2026-04-15; $135.00 outstanding
```

---

# Part 2: reference

## Files

| Header | Contents | May contain |
|---|---|---|
| `public NAME "title"` | rules anyone is bound by | `document`, `unit`, `fact`, `term`, `judgment`, `rule`, `table` |
| `contract NAME "title" between a, b` | rules only its parties are bound by, once all have signed | the same |
| `ledger NAME "title"` | events, answers and challenges | `event`, `events`, `answer`, `challenge`, `assume` |
| `case NAME "title"` | a ledger with a known outcome | those, and `expect` |

Any file may `use` another. Each file is read once, and all the files reached form one program.

- `use rules.fica` is `rules/fica.brac` under the project's root, from any file in the project.
  The root is the nearest folder, from the file's own upward, that holds `bracton.toml`. There is
  no search path: a name means exactly one file. A file or folder whose name is not a valid
  Bracton name (`wa-wage`, say) cannot be used this way.
- `use "path"` takes a path relative to the file that contains it, for a file outside any
  project.

`bracton.toml` describes the project. All three fields are required, and no others are allowed:

```toml
name = "payroll"                      # a name, as the language writes them
description = "What the firm owes"    # one line, for people
bracton = "0.1"                       # the version of the language the files are written in
```

A project written for a later version of the language than the interpreter's is refused.

The documents its files cite are written down in `documents/` beside it, one file each, named by
the document's code: `documents/RCW.toml` is the document `RCW`.

```toml
name = "Revised Code of Washington"
system = "rcw"                        # how its provisions are addressed
default = "2026"                      # the edition meant where none is named

[editions.2026]
title = "Revised Code of Washington, 2026 edition"
link = "https://app.leg.wa.gov/RCW/default.aspx?cite={section}"

[editions.2026.links]                 # optional: where some sections or chapters are instead
"82.04" = "https://..."
```

A `system` is how the document writes its places, and how a label is read as one:

| System | Places | A label read as one |
|---|---|---|
| `usc` | `45AA(b)(1)(A)` | `152(b)(3)(A)-cut` is 152(b)(3)(A) |
| `rcw` | `84.36.381(5)(b)(ii)`; a chapter, `84.36` | `82.04.4284(1)-bad-debt` |
| `wac` | `296-128-535(1)(c)` | `192-510-060(1)` |
| `cfr` | `778.113(b)`; a part, `541` | `541.600(a)-basis` |
| `treasreg` | `31.3402(f)(3)-1(a)`, `301.7701-4(c)` | `301.7701-4(c)(1)-classes` |
| `dotted` | `5.38.040.A.4`; a chapter, `5.38` | `8.37.020-engaged` |
| `numbered` | `70-050(1)(a)`; a chapter, `70` | `5-013(4)(b)` |
| `plain` | none: the document as a whole | nothing |

A link fills in `{section}`, `{path}` (the subdivisions as written, `(a)(1)`), `{path|_}` (the
same as `a_1`), and `{1}`, `{2}` ... for the parts of the section between its dots and dashes. A
fragment that names a subdivision is left off where there is none. Of `links`, the longest whose
section or chapter the place is in is used before `link`.

A family of documents is one file whose `family` is a pattern for what follows its code in each
member's: `documents/PL.toml` with `family = '\d+-\d+'` makes `PL114-113` a document. With
`noted = true`, a member is published as set out in the notes of the section the citing file is
about, and needs no editions of its own. Where the notes of another section set them out, the file
says which, naming the family by its own code: `document PL 38`.

What a section says may be kept beside its document, one file to a section and edition:
`documents/USC26/2024/62.json` is section 62 of the 2024 edition, its paragraphs each with the
subdivision it is in (`"c": "(a)(2)(B)"`), its depth, whether it is a heading, and its text. These
are written from the printed code, not by hand (`cargo run --release -p site-build -- --index`;
with `--check`, compared instead), and only for the sections the rules cite. A section under whose
notes the rules cite public laws keeps those notes too, each with its heading, the laws it names
(`"pl": ["115-97"]`) and its text; a cite of `PL115-97` is found in a note that names it. With them,
`bracton check` sets each cite beside the text, an editor shows it on hover, and a cite of a
subdivision the section does not have, or of words found elsewhere in it, is a warning.

## Values

| Written | Is | Notes |
|---|---|---|
| `E`, `week`, `週` | in a rule, a variable; in a ledger, a case, a table row or `between`, a symbol | any script; case is not significant. In those places a keyword, such as `unit`, is a symbol too |
| `:wages`, `:court` | a symbol, anywhere | |
| `_` | anything | binds nothing |
| `_week` | a variable that may be written only once | |
| `46`, `38.5`, `1,240` | a number | exact. A comma groups only before three digits: `46, 8` is two numbers |
| `$30`, `€1,246.26`, `800 JPY`, `425 vouchers` | an amount in a unit | exact, until a rule rounds it. Every sign and unit but `$` must be declared |
| `22%` | a number | `0.22` |
| `2026-11-02` | a date | |
| `2026-11`, `2026-Q3` | a month, a quarter | in order within a kind; `2026-Q3 + 1` is `2026-Q4` |
| `2025-07-01..2026-06-30` | a span of days, both ends included | a period, such as a fiscal year; periods can be compared for equality but not ordered |
| `"time clock"` | a string | a quotation mark inside is written twice: `"the term ""wages"" means"` |
| `yes`, `no` | yes or no | |

| | Gives |
|---|---|
| amount ± amount, in one unit | an amount in that unit |
| amount × number, amount ÷ number | an amount in its unit |
| amount ÷ amount, in one unit | a number |
| amount ÷ amount, in two units | a rate: `$30 / 1 hour` is `$30.00/hour`, and times `46 hour` is `$1,380.00` |
| amounts in two units ±, a unit times itself, amount ± number | an error, which makes anything that depends on it undecided |
| date ± number | a date that many days away |
| date − date | a number of days |
| period ± number, period − period | the period that many periods later or earlier; the number of periods between |

One exception: a sum of nothing is a plain `0`, which may be added to or compared with an
amount in any unit.

| Function | Gives |
|---|---|
| `max(a, b)`, `min(a, b)` | the larger, the smaller |
| `cents(m)`, `whole(m)` | an amount rounded to the hundredth, to a whole unit, halves up. `dollars` is `whole` |
| `minor(m)` | an amount rounded to its unit's least part: a cent, a yen, a thousandth of a dinar |
| `unit_of(m)` | the unit's name, as a symbol: `:USD`, `:vouchers` |
| `nearest(x, n)` | a number or an amount rounded to the nearest multiple of `n`, halves up |
| `floor(x, n)` | the same rounded down: `floor($1,234, $50)` is `$1,200.00` |
| `ceiling(x, n)` | the same rounded up: `ceiling($48,600.50, $1,000)` is `$49,000.00` |
| `year(d)` | the year, as a number |
| `day(y, m, d)` | the date |
| `next_month(d, n)` | day `n` of the month after `d` |
| `month(d)` | the month, 1 to 12 |
| `month_end(d)`, `add_months(d, n)` | the last day of `d`'s month; the same day `n` months on, or that month's last |
| `quarter_start(d)`, `quarter_end(d)` | the first and last days of `d`'s quarter |
| `quarter_of(d)`, `month_of(d)` | the quarter, the month, as a period |
| `start(p)`, `end(p)` | a period's first and last days |
| `span(a, b)` | the days from date `a` to date `b`, as a period |
| `days(p)` | how many days a period has |
| `overlap(p, q)` | how many days two periods have in common: `overlap(P, calendar_year(2018))` |
| `calendar_year(y)` | January 1 to December 31 of the year, as a span |
| `weekday(d)` | 1 for Monday to 7 for Sunday |

So "the last day of the month after the quarter" is `month_end(add_months(quarter_end(Day), 1))`.

## Declarations

```bracton
unit NAME ["gloss"] [minor PLACES] [written SIGN]
fact NAME(Arg[: type], ...) [= Var[: type]] ["gloss"]
    attested by Party or Party
    [otherwise EXPR | otherwise absent]
    [defined in [DOCUMENT] PLACE, ...]
    [cites [DOCUMENT] PLACE ["WORDS"]]
term NAME(Arg[: type], ...) [= Var[: type]] [over Arg] [otherwise EXPR] ["gloss"]
stub NAME(Arg[: type], ...) [= Var[: type]] "gloss"
judgment NAME(Arg[: type], ...) [= Var[: type]] "question with {Args}"
    answered by Party
    open to Party
    settled by Party
table LABEL ["gloss"] [otherwise unencoded | otherwise EXPR]
    NAME(Args, [from | above] Arg, Args) [= Var]
    row VALUE ...
    [otherwise unencoded | otherwise EXPR]
types Arg: type, ...
```

- **`otherwise absent`** on a fact says the record is complete. This suits a register
  of claims where only recorded claims count. An omitted key has no value, so
  `not claimed(P) = _` holds. Use this for a list or a value where there is no amount
  to presume. The interview can still collect entries for the register, for instance
  the birthday needed to work out an age. To presume a boolean value, write
  `otherwise no` (also `otherwise false`)
  or `otherwise yes`.
- **`otherwise EXPR`** on a fact, term, or table: where a premise, an expression, or a top-level
  goal (`expect`, the interview, or `cell_or_otherwise`) evaluates it with every argument given, and
  nothing is stated or concluded for those arguments, it has this value.
  `fact reporting_months(B, Y) = M ... otherwise 12` replaces a rule for when it is stated and
  another, with `not`, for when it is not; `term wa_tax(P) = Amt otherwise $0` replaces boilerplate
  `$0` fallback rules for exempt or out-of-window cases. A presence-only fact or term (with no
  `= Var`) may take `otherwise yes` or `otherwise no`, unifying presence-only and `yes_or_no`
  predicates: `event certified(a) = no` turns off a `fact certified(P) ... otherwise yes`, and both
  `certified(P)` and `not certified(P)` respect `otherwise yes`. The value may be worked out from
  the declaration's arguments (`otherwise $100 * Y`) but reads nothing else.
  A default is available for a ground value comparison. A check for an actual entry
  (`p(X) = _`), enumeration and aggregates still see only recorded rows. The proof says
  `[nothing stated: the value otherwise]` or `[nothing concluded: the value otherwise]`.
  The interview uses a ground default without asking. An answer can still be given on
  the fact's declaration. On a `term`, if every concluding rule for a key is taken out of
  play by `disapplies`, the term resolves to its `otherwise` value (`[set aside: the value
  otherwise]`), citing the disapplying rule in the proof.
- **A column of ranges**: `rate(Kind, from Gross) = R` makes `Gross` a column of ranges, one to a
  table. A cell `A` holds from `A` up to the next row's start (among rows with the same other
  values), or on without end if there is none; `A..B` from `A` to `B`, and `B` too; `..B` for all
  up to `B`. With `above Gross`, a row holds for values above its start, not at it, and up to and
  including the next row's start: `over $10,000 but not over $20,000`. Rows whose ranges overlap
  are refused. A value no row's range holds has no row: silence, under `otherwise EXPR` that
  default value, or under `otherwise unencoded` a gap. A row's value may be `unencoded`, for a
  range whose law is not encoded. The proof names the row as written:
  `rate(a, $1,000.00..$4,999.99) = 0.02`. With the column's argument left open, a premise finds
  every row and binds where each starts.
- **Multi-column rows**: `share(one of (1, 2, 3), from Year) = Share` puts a column of choices in
  the table's pattern line, one to a table, so each `row` gives the other key columns followed by
  one value cell per choice (each of which may be `unencoded`). Each row expands to one rule per
  choice, with ranges tracked separately for each choice.
- **A column of dates read for a period**: a table ranged over dates may be read for a month, a
  quarter or a span, `rate(calendar_year(Y))`. A row whose range holds all of the period gives its
  value, and so do rows that between them hold all of it and give one value. Where the value
  changes during the period, or the rows leave part of it uncovered, the reading is undecided, with
  a gap that says on which day it changes.
- **`otherwise unencoded` / `otherwise EXPR` on a table**: written on the `table` line or as an
  indented line inside the table. `otherwise unencoded` makes a lookup that gives the table's key
  and finds no row a gap rather than silence (step 9 does this by hand); `otherwise EXPR` gives any
  unmatched key that default value (replacing dummy `$0` catch-all rows).
- **`_` in a row** matches any value of that argument. A row with the exact value takes precedence.
- **`types`** gives an argument name a type in every declaration in the file that does not give
  one.
- **A judgment with a value** is answered with one, as `is $412`, and read as `judged j(X) = V`.
  Until it is answered, anything that depends on it is undecided.
- **`over Arg`** lets a term depend on its own earlier values along that argument: a balance
  carried from year to year, say. Values are worked out in order from the earliest, each seeing
  only earlier ones. The rule must bind the argument before it reads the term, and reading the
  same or a later value is an error.
- **Terms declared `over` a time may depend on each other**: a balance and the amount used of it,
  say, each reading the other's value for the year before. They are worked out together, one time
  at a time. One may read another at the same time, which is then worked out first, but not in a
  circle. A rule must bind the time before it reads any of them.
- **A term may be worked out on demand for the arguments it is read with.** A rule whose premises
  leave an argument of its conclusion unbound before it is needed — such as
  `factor(B, Y) = index(Y - 1) / index(B)` or a rule that starts with `not` — is worked out on
  demand for whatever arguments it is read with, and every reader must give all of them. A rule
  whose head variables appear only in `otherwise`-defaulted premises is also worked out on demand
  when read with concrete arguments (without needing a dummy anchor premise), while still deriving
  eager rows from stated facts for open-variable reads. No keyword is needed: this applies to a
  declared term, or to a conclusion some rule reads. Any other rule that leaves an argument of its
  conclusion unbound is refused.
- **No arguments**: `fact year_found() = Year` is one value, read as `year_found() = F`.
- **`defined in`** on a fact says where the law that works it out is written, where that law is not
  encoded yet and the fact stands in for it: `defined in 1222(6)`, or several, a comma between,
  each after its document where it is not the file's: `defined in 7701(a)(3), CFR26 301.7701-2`.
  The places are links, and are checked as cites are.
- **`cites`** on a fact, a term, a stub, a judgment, or a choice inside `one of (...)`, any number
  of them, says where the words of its gloss are, as on a rule; but none of those has a rule label
  to be a place, so each names one: `cites 2053(a)(4)`, `cites USC26 166 "bad debts"`. A gloss says
  what the thing is, and `cites` says where the law says it, as a link: write `"net short-term
  capital loss"` and `cites 1222(6)` on the line below, not `"net short-term capital loss (section
  1222(6))"`. `bracton check` lists a gloss that still ends with a citation. A place named without
  words needs no text kept of it.
- **`stub`** declares something the rules depend on whose law is not encoded yet, such as taxable
  income before section 63 is: `stub taxable_income(Taxpayer, Year) = Amount "taxable income"`, with
  `cites 63` on the line below.
  No rule may conclude it, and nobody attests it. Instead a ledger or case `assume`s its value, and
  every proof that uses the value says it was assumed. Where nothing is assumed, it has no value,
  like a fact nobody attested. Once its law is encoded, it becomes a `term` with rules, and the
  assumptions are dropped. A stub is not a fact: a fact is what a record shows; a stub is law still
  to be written.
- **In a table**, a cell may be a fraction, `1/6`. A `cites` line among the rows applies to every
  row after it, until the next.

A rules file says which documents its labels are places in, and the place it is about:

```bracton
document USC29 207                    # title 29 of the Code, about section 207
document CFR29                        # and its regulations, about no place in particular

rule 207(e)(2) "gifts are not regular pay"
    ...

rule (a)(7) "the optional flat rate of 22 percent"
    source CFR26 31.3402(g)-1(a)(7)
    ...
```

`document CODE`, `document CODE@EDITION`, either followed by a place: the document must be one the
project's `documents/` has, in an edition it has. A label is a place in the first of the file's
documents whose system reads a place at its start, followed by nothing or by `-` and more:
`778.113(b)-weekly` is 778.113(b) of CFR29, and `207(e)(2)` is in USC29 because USC29 comes first.
A label that starts with a document's code, `PL114-113.205(c)` or `PL99-514-before-1987`, is in
that document. Any other label, `alone`, is about the place the first `document` line gives; one of
subdivisions alone, `(b)(2)`, is about them in that place. Without a place, it is the whole of the
first document with none (a `plain` publication), if any.

A rule's own `source` takes precedence: a document and a place in it, `source USC26@2018
45E(b)(1)` for a rule that encodes an earlier edition, or, for what no document in `documents/`
holds, an address in quotes. `explain --links` prints the address under each rule, and
`serve` turns each label in a proof into a link. A file outside a project has no documents, and its
rules no addresses.

A rule may also quote the words it encodes:

```bracton
rule 3101(b)(2) "0.9 percent more, on what the employer pays over $200,000"
    cites "0.9 percent of wages"
    cites 3102(f)(1) "in excess of $200,000"
    ...

table exclusions "3121(a)" otherwise unencoded
    cites 3121(a) "except that such term shall not include"
    not_wages(Kind)
    row medical_plan    cites 3121(a)(2)(B)
    row meals           cites 3121(a)(19) "meals or lodging"
```

`cites "WORDS"` quotes the provision the rule's label names. `cites PLACE "WORDS"` quotes another
provision, read as a label is; `cites PLACE` names one without quoting it. `cites DOCUMENT PLACE`
names a place in any of the project's documents, whether the file names it or not, and
`cites DOCUMENT@EDITION PLACE` one in another edition than the file means:

```bracton
    cites USC26 166 "bad debts"
    cites RCW@2023 84.36.381(5)
    cites USC26@2014 "words of the 2014 edition"   # a document with an edition, as a whole
    cites PL114-113 205(c) "shall apply to"       # a public law, as the notes set it out
```

A document named without an edition is in the edition the file means, if it names the document,
and otherwise in its default. A rule may have any number of `cites` lines, before its conclusion.
A table may have them before its pattern line, for all its rows, and a row may end with its own.
With `--links`, `explain` prints the address of each, which opens the published page at the quoted
words in browsers that can link to text. Where `documents/` keeps the text of the place,
`bracton check` and an editor check the words against it (see [Documents](#files)); loading a file
does not.

A type is `party`, `symbol`, `date`, `number`, `text`, `yes_or_no`, `amount` (in any unit), a unit
or rate (`USD`, `USD/hour`), or `one of (:single, :joint, :head)`. Each choice in `one of (...)`
may carry a label in quotes and one or more `cites` clauses (`:food "food" cites 82.19.020(1)`).
Without a type, an argument may be
anything. An argument named in `attested by`, `answered by`, `open to` or `settled by` is a
party. A declaration's first line may be split, with the gloss on a line of its own:

```bracton
fact hours(Employer: party, Worker: party, Week: date) = H: number
    "hours worked in the workweek"
    attested by Employer or Worker
```

Amounts in a unit can be written anywhere after the unit is declared, in its own file or any
file that uses it. Every predicate is a `fact`, a `term`, a `judgment`, or concluded by rules, and
takes the same number of arguments everywhere. No rule may conclude a fact or a judgment.

## Rules

```bracton
rule LABEL ["gloss"]
    [overrides LABEL ... | overrides all]
    [disapplies LABEL for NAME(Args) | disapplies all for NAME(Args)]
    [waivable]
    [source "ADDRESS" | source DOCUMENT[@EDITION] PLACE]
    [cites [PLACE] ["WORDS"]]
    NAME(Args) [= EXPR | = unencoded] [due EXPR]
    when
        PREMISE
        PREMISE
    [from DATE] [until DATE] at EXPR
```

`overrides all` overrides every other concluding rule for the same predicate that does not itself
use `overrides all` (or already override this rule). `disapplies all for NAME(Args)` does the same
without concluding a value — and if the predicate is a `term` declared with `otherwise EXPR`, a
disapplied key resolves to that `otherwise` value. A rule that only `disapplies` has no conclusion.
Variables in its `for` key that its premises do not bind range over the conclusions of the rules it
sets aside. A rule that concludes `owes` must have `due`. A conclusion may have `_` for an argument,
and then holds for any value of it.

| Premise | Holds when |
|---|---|
| `p(X, Y) = V` | there is such an atom; unbound variables are bound, once for each match |
| `p(X, Y)` | the atom holds (its value is yes); for a predicate with values, it has a value |
| `p(X, _) = _` | there is such an atom, whatever its value |
| `p(X) = V without "label"` | the value is V when that rule is suspended |
| `p(X) = V assuming q(X) = 0` | the value is V with that one key of q set to zero |
| `not p(X)` | there is none |
| `not p(X, Z) where Z < D` | there is none for which the conditions hold |
| `judged j(X)`, `judged not j(X)` | the judgment was answered yes, no |
| `judged j(X) = V` | the judgment was answered with the value `V` |
| `A < B` (`= != < <= > >=`) | the comparison holds. Ordering is only between numbers, amounts in one unit, or dates |
| `V = EXPR` | with `V` unbound, binds it |
| `T = sum of p(X, _)` | binds `T` to the sum of the matching values |
| `T = sum of p(X, D) where D <= Day` | the same, of those for which the conditions hold |
| `T = min of p(X, _)`, `max of`, `count of` | the least, the greatest, how many. With no matches, min and max do not hold, and count is 0 |
| `sum of (e1, e2, ...)`, `min of (...)`, `max of (...)`, `count of (...)` | aggregates over an explicit list of optional expressions, skipping any that have no value. With none having a value, min and max do not hold, and sum and count are 0 |
| `V = latest of p(X, D) by D` | the value of the match with the latest `D`; with no matches, it does not hold |
| `T = marginal of rate(S, Over) by Over at X` | each rate applied to the part of `X` above its threshold `Over` and not above the next: the sum of those parts. At or below the lowest threshold, 0. The proof lists each part |
| `N = count of p(X, Y) = V where V > $0` | the aggregate of the matches whose value meets the conditions |
| `K = one of (:a, :b)`, `K != one of (:a, :b)` | with `K` bound, tests whether `K` is one of (or none of) them; with `K` unbound, `K = one of (...)` (or `K = a or K = b`) binds `K` to each choice in turn |
| `A > 1983 or B < 3 and C = 2` | the condition holds; `and` binds closer than `or`, parentheses group. If it cannot be determined, it is undecided |
| `rate(Y) * Hours > $100` | reads the term's value for those arguments; where it has none, the comparison does not hold |

A condition is one or more comparisons joined by `and` and `or`, grouped with parentheses. It
can stand on a line of its own, or follow `where` on an aggregate or a `not`. A term's value can be
read in any expression, as `rate(Y)`, with all its arguments: in a condition, a premise's
arguments (including `not` and `judged`), a conclusion's value, or its due date. In a condition, a
comparison that reads a term with no value is false; in a premise's arguments or a conclusion's
value, the rule does not fire. A line of the form `p(...) = VALUE` is a premise that reads `p`,
and binds `VALUE` if it is a new variable. It may end with `without` or `assuming` clauses.

Premises are read top to bottom; a variable must be bound before it is used anywhere but as a
bare argument or value of an atom (or on the left of `V = EXPR` / `V = one of (...)`).

### Reading a term under different assumptions

Section 62(b)(1)(C) tests a performing artist's income before allowing the deduction. The
premise below uses the ordinary calculation of adjusted gross income, suspending just the rule
that allows those expenses.

```bracton
adjusted_gross_income(T, Y) = Income without "62(a)(2)(B)"
```

Quote a rule label, using `"ruleset/label"` for a rule in another file. An unquoted predicate
name suspends all its rules and recorded values. Its declaration still applies, including any
`otherwise` value. A sum of the suspended rows has nothing to add.

Use `assuming` to give one key a value for this calculation. For example, Washington's test
for qualified family-owned business interests needs the estate before the business deduction
and with the applicable exclusion set to zero.

```bracton
wa_taxable_estate(E) = Base without wa_estate_qfobi_deduction assuming wa_estate_exclusion(E) = $0
```

- Add these clauses to a positive atom under a rule's `when`. They apply to that read and
  everything it depends on. The next premise sees the original rules and record.
- Give the arguments and value of each assumption using literals or expressions whose
  variables are already bound. They are evaluated in the enclosing scope. For a yes-or-no
  fact or judgment, `assuming elected(T)` means yes and `assuming elected(T) = no` means no.
- An assumption replaces the value of a declared fact, stub, term or judgment at that key,
  leaving other keys alone. Terms declared `over` and tables of ranges cannot be overridden
  by key. Clauses can be repeated. The last binding of a key wins. Nested reads inherit
  the enclosing changes and can supply their own.
- The proof shows the changes above the calculation they govern. The auditor checks the
  changes against the rule and checks the calculation in that scope. A rule can read a
  result that ordinarily depends on it if the exclusions break the cycle. A binding for one
  key alone cannot break a dependency between whole predicates.

## Contradictions

Some combinations the law rules out: a person is an individual or a trust, not both; nobody's age
is below zero. A contradiction is a rule with no conclusion, only the premises that
cannot all hold:

```bracton
contradiction LABEL ["gloss"]
    [source "ADDRESS" | source DOCUMENT[@EDITION] PLACE]
    [cites [PLACE] ["WORDS"]]
    when
        PREMISE
        PREMISE

exclusive LABEL ["gloss"]
    [cites [PLACE] ["WORDS"]]
    NAME(Args) [= VALUE]
    NAME(Args) [= VALUE]
    ...
```

`exclusive` is shorthand for one contradiction per pair of the atoms under it: no two of them may
hold together, matched on the variables they share.

```bracton
exclusive 7701(a)(1) "a person: an individual, a trust, an estate or a corporation, and not two of them"
    cites "shall be construed to mean and include an individual, a trust, estate, partnership, association, company or corporation"
    individual(Taxpayer)
    trust(Taxpayer)
    estate(Taxpayer)
    corporation(Taxpayer)

contradiction spouses "no more than one spouse at once"
    when
        spouse(T, _)
        N = count of spouse(T, _)
        N > 1
```

A contradiction does not say which premise is wrong, so where its premises all hold, each of
them becomes undecided with an `inconsistent` issue, and so does everything that depends on any of
them. Where they might all hold, because one of them turns on an open question, each is undecided
on that question, so that a decided result comes out the same however it is answered. Making
something undecided can, through a `not`, set off another contradiction; the engine repeats until
nothing more changes. `bracton explain` shows the contradiction's proof under the issue.

Its premises are those of a rule, except `not`: a contradiction is about facts, and with `not` it
would be about records nobody has made yet. Where the law says which of two things prevails, write
that as a rule with `overrides`; a contradiction is for where the law says only that they cannot
both be so. Nor is it a prohibition: a return filed when it should not have been is a fact with
consequences, for rules to work out.

The interview the site's tax form runs (`src/interview.rs`) does not ask about anything a
contradiction rules out: told that the taxpayer is an individual, it does not ask whether the
taxpayer is also a trust.

## Ledgers and cases

```bracton
event NAME(values) [= value] on DATE attested by who [via "how"], who [via "how"]
event not NAME(pattern) on DATE attested by who [via "how"]
answer JUDGMENT(values) is yes|no on DATE by person for party because "reason"
challenge JUDGMENT(values) on DATE by party because "reason"
expect NAME(values) = value [within value]
expect no NAME(values)
expect asks JUDGMENT(values)
expect undecided NAME(values) [because "WORDS"]
assume STUB(values) [= value] [because "why"]
assume not STUB(pattern) [because "why"]
events NAME from "file.csv" [on DATE | on COLUMN] attested by who [via "how"], who [via "how"]
```

A negative event takes the same date and attester checks as any other event.
For a valued fact, `event not fee(ana)` attests there is no entry. A declared
fallback still applies to a value read. For a list, `event not fee(ana, _)` says
that all of Ana's entries have been supplied, including when there are none.
It leaves the entries in place and says nothing about anyone else. Only the
negative form allows `_` here. State the date and attester as in the example above.

`events` turns each row of a CSV file into an event, for records too many to write out one by one:
a monthly price index, say, or a table the Secretary publishes. The file's first row names a
column for each argument of the fact, as its declaration names them, and one for its value if it
has one, in any order. Each event's date comes from a column named `on`, or is one date for every
row (`on 2016-12-31`), or comes from one of the fact's own columns (`on Published`). With

```bracton
fact chained_consumer_price_index(Month, Published: date) = Index: number
```

declared in a file the ledger uses, `cases/title26/price_indexes.brac` reads

```bracton
events chained_consumer_price_index from "price_indexes/c-cpi-u.csv" on Published
    attested by bureau_of_labor_statistics via "ALFRED"
```

from a file that starts

```text
Month,Published,Index
2013-09,2015-09-16,134.293
```

A cell is written as it would be in an event, except that a plain number where the declaration has
a unit is an amount in that unit (`2243` for `$2,243`), and text is taken as it is, without
quotes. The path is relative to the file that contains it. Errors are reported at the row of the
CSV file.

## Commands

| Command | Does |
|---|---|
| `bracton state FILE` | lists each obligation and how much of it is outstanding |
| `bracton explain FILE` | lists each obligation with its proof; `--links` adds where each rule is published |
| `bracton ask FILE` | lists the open issues, who answers each, and what each answer would change |
| `bracton audit FILE` | rechecks each proof and shows how its facts are attested |
| `bracton reconcile OURS THEIRS` | shows where two ledgers diverge |
| `bracton cases FILE_OR_DIR ...` | runs the cases; `--jobs N` runs them in parallel |
| `bracton check FILE_OR_DIR ...` | sets each cite beside the text `documents/` keeps of the place it names; fails where a cite names a subdivision the text does not have, or quotes a section it does not keep; lists each gloss that still ends with a citation |
| `bracton serve LEDGER` | shows the same in a browser, with forms that record events and answers in the ledger |
| `bracton lsp` | runs a language server, for editors |

`state`, `explain`, `ask`, `audit` and `reconcile` take `--as-of DATE` and `--about WORD` (a party,
kind or period; repeatable).

## Refused before anything runs

- a block in the wrong kind of file, or a keyword that starts nothing;
- a `use` by name where no `bracton.toml` is found, or of a file that is not there; a
  `bracton.toml` missing a field, with one it does not know, or written in a later version;
- a predicate nothing declares or concludes, or used with different numbers of arguments;
- a rule that concludes a fact or a judgment;
- a judgment read without `judged`, or `judged` on something that is not one;
- `when` with a condition on its own line, or a condition not indented under it;
- a variable used before it is bound;
- a variable written only once in a rule: it matches anything and joins nothing, and is usually a
  symbol without its colon. Write `_`, or a name that starts with `_`;
- a word of the language (`for`, `from`, `when`, `unit` ...) as a name. `:for` is the symbol;
- a character that reorders how text is displayed (a bidirectional control), anywhere; an
  invisible character outside quotes and comments;
- a unit declared twice, a sign that already writes a unit, or an amount in a unit nobody declared;
- `owes` without a due date or without four arguments;
- `overrides` or `disapplies` naming no rule, or a rule about another predicate;
- a contradiction with `not` among its premises, or that reads nothing; `exclusive` with fewer than
  two atoms;
- `cites` with neither a place nor words, or on a declaration without a place; `cites` or
  `defined in` naming a document the project does not have, an edition it does not have, or a
  place not written as the document's system writes places; `defined in` with something other
  than places, each perhaps after its document, between its commas;
- `document` in a file outside a project, naming a document or an edition the project's
  `documents/` does not have, with a place its system does not read, or twice;
- a document in `documents/` without a `name`, a known `system` or a `default` edition among its
  editions, with a field it does not know, or with a link that is not an http or https address or
  fills in something other than a section, a path or a part;
- rules that override each other in a circle;
- a circular definition: a predicate that depends, through other rules, on itself, except terms
  declared `over` an argument, as described under Declarations. In a scoped read the check
  follows only the rules still in effect after applying `without`;
- a rule for a term declared `over` an argument that reads that term, or one worked out with it,
  before binding the argument;
- a term worked out for the arguments it is read with, or a term's value in an expression, read
  without all its arguments; a term's value read inside the conclusion's arguments, what an
  aggregate reads, or the date a rule is in force at;
- a contract that speaks of others, sets aside a public rule not marked `waivable`, or sets aside a
  contract between other parties;
- an event, answer or challenge about something undeclared, or with the wrong arguments;
- `events` from a file that is not there, whose columns are not the fact's, or with an empty cell or
  a row of the wrong length;
- a value written down that does not fit its declared type: in a ledger, a case, or a rule.

## Things that catch people out

- **A symbol in a rule needs its colon.** In `owes(S, C, carriage, Month)`, `carriage` is a
  variable, and matches every kind. Written once in the rule, it is refused; written twice, it
  matches anything both times, and nothing says so.
- **A name that looks like another is warned of, not refused.** `аcme` with a Cyrillic `а` is not
  `acme`. Read the warnings.
- **Check which facts are open.** A negative premise needs evidence or an explicit default. Where missing law
  should be a gap, say so with `unencoded` (step 9) or `otherwise unencoded` on a table. A rule
  that copies a table with its key left open, as `wage(Y) = W when rate(Y) = W` does, is still
  silent about missing rows: look the table up by its key where it is used.
- **A sum of nothing is 0**, so guard obligations with `T > 0` (step 4).
- **One key, one value.** Parts of a total need distinct keys (step 4).
- **A conclusion is one line**, with its `due`. Premises are one to a line.
- **Rules in other files are named with their file**: `settlement/power-to-release`.
- **Warnings are not errors.** Events and answers from the wrong party are dropped, and the run
  goes on.
- **A payment in another unit pays nothing** unless the creditor accepts that unit (step 16).
- **Names are trusted.** Attestations are not signed. Anyone who writes `for court` is the court.

## Where to read next

- `examples/ana/`: the example from [who-owes-whom.md](who-owes-whom.md), with two ledgers that
  disagree (`acme.brac`, `ana.brac`), a month of taxes and payments (`november.brac`), and the
  same month in Oregon.
- `rules/settlement.brac`: payment, release, payment in another unit, and outstanding balances.
- `rules/currencies.brac`: the currencies of ISO 4217, as `unit`s.
- `examples/points/`: points earned on purchases, spent at a cent each and lapsing after a year,
  oldest first.
- `rules/flsa.brac` and `rules/cfr541.brac`: exceptions to exceptions, from a statute and its
  regulations.
- `rules/fit.brac`: long tables and exact arithmetic.
- `rules/seattle_pay.brac`: guarding against silence with `unencoded`.
- `cases/`: hundreds of cases, many of them written by an agent that had not seen the rules.
