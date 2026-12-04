# A primer on the Bracton language

Bracton is the language of this repository: records of what happened and rules that apply go in;
what each party owes, with the proof of it, comes out. The design and its reasons are in
[who-owes-whom.md](who-owes-whom.md); how far the encoded law is checked is in the
[README](README.md). The parser is `bracton/lang.py`, and where this primer and the parser disagree,
the parser is right.

The first part builds one example in eighteen steps, from a two-line rule to an ordinance, a
contract and a ledger that use most of the language. Each step adds one thing. The second part is
a reference.

Every step was run, and the outputs are copied from the runs.

**To follow along**, make a folder `scratch/` beside `rules/` and run the commands from the top
of the repository. The example grows in three files: `scratch/delivery.brac` (the rules),
`scratch/contract.brac` (from step 5) and `scratch/spring.brac` (what happened).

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
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes $5.00 for carriage, 2026-03-02, due 2026-03-09
corner_shop owes quick_bikes $5.00 for carriage, 2026-03-03, due 2026-03-10
```

What is here:

- **Files and blocks.** A file is a sequence of blocks. A block starts at the left margin with a
  keyword, and the indented lines under it belong to it. `#` starts a comment.
- **The first block says what the file is.** `public` holds rules anyone is bound by; `ledger`
  holds what happened. The word after it (`delivery`, `spring`) is the file's name.
- **`use`** brings in another file, by its name from the top of the project: `scratch.delivery`
  is `scratch/delivery.brac`, wherever the line is written. The top is the folder that holds
  `bracton.toml`, here the repository. The ledger uses the rules it is about.
- **Atoms.** `delivered(corner_shop, quick_bikes, 2026-03-02)` is a predicate and its arguments.
- **In a rule, a name is a variable**: `S`, `C` and `Day` stand for whatever matches. **A name
  after a colon is a symbol**: a party, a kind, anything named. `:carriage` is the kind of
  obligation. **In a ledger nothing can be a variable**, so a name there is a symbol, and needs
  no colon: `corner_shop`.
- **Case means nothing**, and a name can be in any script: `家賃(貸主, 借主, 月)` would do as well.
- **A `fact`** is something that happens and is recorded. Its declaration says who may attest it.
- **A `rule`** has a label (`1`), a gloss (the text it encodes, which appears in every proof), a
  conclusion on one line, and under `when`, each on a line of its own, the premises it rests on. It fires once for every way
  its premises match: two deliveries, two obligations.
- **An `event`** records a fact: the atom, the date it was recorded, and who attests it.
- **`owes`** is what the system is for. Its four arguments are debtor, creditor, kind and period;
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
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
corner_shop owes quick_bikes $700.00 for carriage, 2026-04-01, due 2026-05-15
```

- **An atom can have a value**: `parcels(...) = N`. A fact or atom without `=` is yes or no.
- **A premise binds variables.** `parcels(S, C, Month) = N` binds all four.
- **Values** are symbols, numbers (`120`), amounts (`$5`), dates (`2026-03-01`), percentages,
  strings and `yes`/`no`. **Arithmetic is exact**, and **an amount carries its unit**: `N * $5`
  is dollars; `$5 * $5` is an error. Step 16 has other units.
- **Functions**: `next_month(Month, 15)` is the 15th of the month after. There are twenty-two; see
  the reference.

`explain` shows the proof:

```console
$ python3 -m bracton explain scratch/spring.brac --about 2026-03-01
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
  owes(corner_shop, quick_bikes, carriage, 2026-03-01) = $600.00    delivery/1
      “parcels delivered in a month are paid $5 each, by the 15th of the next”
    parcels(corner_shop, quick_bikes, 2026-03-01) = 120    [attested by quick_bikes, 2026-03-31]
```

Rule labels are qualified by the file's name: rule `1` in `delivery` is `delivery/1`.

## Step 3. Who may say so

Replace the events with these:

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
$ python3 -m bracton state scratch/spring.brac
warning: spring.brac:12: parcels(corner_shop, quick_bikes, 2026-05-01) ignored: slow_vans cannot attest it, only corner_shop or quick_bikes
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
    disputed: parcels(corner_shop, quick_bikes, 2026-04-01): 140 according to quick_bikes (dispatch app); 138 according to corner_shop (receipts)
```

- `attested by Shop or Courier` in the declaration says who is **competent**. An event attested
  by anyone else is ignored, with a warning. It is not an error, so read the warnings.
- `via "..."` says how they know. Several attesters are separated by commas. A block can run over
  several lines.
- The same value for the same atom from several events is one fact with all their attesters.
- **Different values for the same atom is a dispute.** What rests on it is **undecided**, and the
  engine says why instead of guessing. More on undecided in step 9.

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
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15
corner_shop owes quick_bikes $685.00 for carriage, 2026-04-01, due 2026-05-15
```

- **Rules can conclude anything**, not only `owes`. `earned` is not declared: a predicate some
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
- `cents()` rounds an amount to the cent, halves up.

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
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes $510.00 for carriage, 2026-03-01, due 2026-04-15; $510.00 outstanding
corner_shop owes quick_bikes $582.25 for carriage, 2026-04-01, due 2026-05-15; $582.25 outstanding
```

- **A `term`** declares a word the rules use and leave for a contract, or other rules, to fill
  in. Rules can read it before anyone has defined it; if nobody does, they do not fire.
- **A `contract`** is a set of rules like a `public` one, naming its parties after `between`.
- **It binds nobody until everybody has signed.** Every rule in it has the hidden premises
  `signed(shop_bikes, corner_shop)` and `signed(shop_bikes, quick_bikes)`. Take out one
  signature and nothing is owed at all.
- **It speaks only of its parties**: the first two arguments of whatever it concludes. A clause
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

and a December to the ledger:

```bracton
event parcels(corner_shop, quick_bikes, 2025-12-01) = 100 on 2025-12-31
    attested by quick_bikes via "dispatch app", corner_shop
```

```console
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes $450.00 for carriage, 2025-12-01, due 2026-01-15; $450.00 outstanding
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; $540.00 outstanding
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $617.25 outstanding
```

Where `1-floor` holds for a key, it **replaces** what rule `1` says about that key. Without
`overrides 1` the two would conflict. It must conclude the same predicate. The proof says what it
replaced:

```
    earned(corner_shop, quick_bikes, 2026-03-01, parcels) = $540.00    delivery/1-floor
        “but never less than $4.50”
      ...
      R $4.25 < $4.50
      prevails over delivery/1, under which $510.00
```

Where an exception fails, the proof shows that it was considered, and why it failed:
`except under delivery/1-floor?  no: not R $5.00 < Least $4.50`.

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
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes $425.00 for carriage, 2025-12-01, due 2026-01-15; $425.00 outstanding
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; $540.00 outstanding
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $617.25 outstanding
```

- The first line of a table says what a row means. Each `row` gives values for its variables, in
  order. **Each row is a rule**, labelled with the table's label.
- Premises are read top to bottom. `least_rate(year(Month))` can use `Month` because an earlier
  premise bound it; the other way round is refused before anything runs.

December went down to $425. The table has no row for 2025, so `1-floor` simply did not match, and
nothing said so. The next two steps deal with silence.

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
$ python3 -m bracton explain scratch/spring.brac --about slow_vans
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

`not` holds when nothing matches. With `where`, it holds when nothing matches for which the
conditions hold, and variables new in it are its own:

```
not w4(E, W, Earlier) = _ where Earlier < From
```

**A fact nobody recorded is absent, not unknown.** That is right for a deduction nobody claimed.
It is wrong for December's floor, which is not zero but missing.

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
$ python3 -m bracton state scratch/spring.brac
corner_shop owes quick_bikes ? for carriage, 2025-12-01: undecided
    gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; $540.00 outstanding
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $617.25 outstanding
corner_shop owes slow_vans $135.00 for carriage, 2026-03-01, due 2026-04-15; $135.00 outstanding
```

`= unencoded` says there is law here that nobody has written down. It is an open issue, not zero.
Rule 1 says $425; rule `1-unlisted` says the answer may be something else; so December is
**undecided**. A conclusion holds, does not hold, or is undecided, and undecided is carried to
everything that rests on it. It turns on one of:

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
the lookup gives the key, as `least_rate(year(Month))` does.

The issue is dropped where it cannot matter: two rules that give the same value do not conflict,
and an open question under a rule that fails anyway changes nothing. Whatever is called decided
comes out the same however the open questions are answered.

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
$ python3 -m bracton state scratch/spring.brac --about 2026-04-01
corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
    judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?

$ python3 -m bracton ask scratch/spring.brac
gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
    to be answered by quick_bikes
    open to challenge by corner_shop
    settled by court
    corner_shop owes quick_bikes for carriage, 2026-04-01:  if yes $630.00, if no $617.25
```

- A judgment is a question no rule can answer: "reasonable", "bona fide", "in the capacity of".
  The system is formal up to these words and not through them.
- It names the question (with `{Variable}` filled in), who answers it first, who may challenge
  that answer, and who settles it. Each is a variable from the arguments or a symbol, like
  `:court`.
- A rule reads it only with `judged` (holds if the answer is yes) or `judged not` (if no).
- Unanswered, it leaves what rests on it undecided, and `ask` says what each answer would give.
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

`--as-of` counts only what had been recorded by a date. On 10 May the courier has answered and
the shop has challenged:

```console
$ python3 -m bracton state scratch/spring.brac --as-of 2026-05-10 --about 2026-04-01
corner_shop owes quick_bikes $630.00 for carriage, 2026-04-01, due 2026-05-15; $630.00 outstanding

$ python3 -m bracton ask scratch/spring.brac --as-of 2026-05-10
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
- An answer is for exact arguments. This one says nothing about May.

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
$ python3 -m bracton state scratch/spring.brac --as-of 2026-06-30
corner_shop owes quick_bikes ? for carriage, 2025-12-01: undecided
    gap: not encoded: the floor for a year not in the table: earned(corner_shop, quick_bikes, 2025-12-01, parcels)
corner_shop owes quick_bikes $540.00 for carriage, 2026-03-01, due 2026-04-15; discharged
corner_shop owes quick_bikes $617.25 for carriage, 2026-04-01, due 2026-05-15; $17.25 outstanding, overdue on 2026-06-30
corner_shop owes slow_vans $135.00 for carriage, 2026-03-01, due 2026-04-15; $135.00 outstanding, overdue on 2026-06-30
```

After 2 July, April is discharged too. `rules/settlement.brac` is 51 lines and worth reading. A
payment, attested by either side, discharges what it pays, if it is in the unit owed. A release, attested by the creditor,
discharges what it releases if the creditor **may** release it. `outstanding` is what is owed less
what is discharged.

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
$ python3 -m bracton state scratch/spring.brac --about 2026-05-01
corner_shop owes quick_bikes $450.00 for carriage, 2026-05-01, due 2026-06-15; $450.00 outstanding
```

Vouchers are not dollars, so they pay nothing. Add to the contract:

```bracton
rule clause-2 "the shop may pay in its vouchers, at a dollar each"
    accepts(:quick_bikes, :corner_shop, :carriage, :vouchers) = $1 / 1 vouchers
```

```console
$ python3 -m bracton state scratch/spring.brac --about 2026-05-01
corner_shop owes quick_bikes $450.00 for carriage, 2026-05-01, due 2026-06-15; $25.00 outstanding
```

- **A `unit`** has a name, a gloss, `minor`, the decimal places of its least part, and optionally
  `written`, the sign put before an amount. `$` is the US dollar and is built in.
  `rules/currencies.brac` declares the currencies of ISO 4217: `€1,470.50`, `800 JPY`. Scrip,
  points and hours are units too.
- **An amount is a number and a unit**: `425 vouchers`. A name after a number that nobody declared
  as a unit is refused: without the `unit` line, `no unit is called vouchers`.
- **Units multiply and divide.** `$1 / 1 vouchers` is a rate in dollars per voucher, and 425
  vouchers at that rate is $425.00. Had the clause said `= 1`, the voucher payment would come to
  425 vouchers, which cannot be taken from dollars owed, and May would read `what is left is
  undecided`. Dollars plus vouchers is an error, as dollars times dollars is.
- **Nothing converts one unit into another except a rule.** A rate of exchange is a fact someone
  attests or a table someone publishes, and the proof says which.
- **A payment discharges in the unit owed**, or in another the creditor `accepts`, at a rate, if
  it **may**. Like `may_release`, `may_accept` is an ordinary conclusion that other rules take
  away: under the Fair Labor Standards Act, scrip does not pay wages (rule `531.34` in
  `rules/flsa.brac`).

## Step 17. Cases

A case is a ledger with the outcome it is known to have. It is how rules are tested against
worked examples, settled disputes and published tables. Make `scratch/cases/` and put in it:

**`scratch/cases/april-excused.brac`**

```bracton
case april_excused "April's lateness, excused by the court"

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

**`scratch/cases/april-open.brac`**: the same without the answer, and

```bracton
expect asks excused(corner_shop, quick_bikes, 2026-04-01)
```

**`scratch/cases/next-year.brac`**: a month in 2028, with

```bracton
event parcels(corner_shop, quick_bikes, 2028-01-01) = 10 on 2028-01-31 attested by quick_bikes

expect owes(corner_shop, quick_bikes, carriage, 2028-01-01) = $42.50
```

```console
$ python3 -m bracton cases scratch/cases
agrees   april-excused: April's lateness, excused by the court
agrees   april-open: April's lateness, before anyone has answered
DIFFERS  next-year: A month in 2028, for which no floor is published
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

Copy `spring.brac` to `shop.brac`, rename the ledger `shop`, and record March as the shop saw it:

```bracton
event parcels(corner_shop, quick_bikes, 2026-03-01) = 118 on 2026-03-31
    attested by corner_shop via "receipts"
```

`reconcile` finds the step at which two derivations part, which is either a fact or the reading
of a rule:

```console
$ python3 -m bracton reconcile scratch/spring.brac scratch/shop.brac
corner_shop owes quick_bikes for carriage, 2025-12-01: undecided, agreed
corner_shop owes quick_bikes for carriage, 2026-03-01: spring has $540.00, shop has $531.00
    they part on a fact: parcels(corner_shop, quick_bikes, 2026-03-01)
        spring: 120, attested by quick_bikes (dispatch app), corner_shop, 2026-03-31
        shop: 118, attested by corner_shop (receipts), 2026-03-31
corner_shop owes quick_bikes for carriage, 2026-04-01: $617.25, agreed
corner_shop owes quick_bikes for carriage, 2026-05-01: $450.00, agreed
corner_shop owes slow_vans for carriage, 2026-03-01: $135.00, agreed
```

`audit` rechecks each proof without the search that found it, and lists what it rests on, by how
many parties attest each fact:

```console
$ python3 -m bracton audit scratch/spring.brac --about 2026-04-01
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
$ python3 -m bracton state scratch/spring.brac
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

| Header | What it is | What it may hold |
|---|---|---|
| `public NAME "title"` | rules anyone is bound by | `unit`, `fact`, `term`, `judgment`, `rule`, `table` |
| `contract NAME "title" between a, b` | rules only its parties are bound by, once all have signed | the same |
| `ledger NAME "title"` | what happened | `event`, `events`, `answer`, `challenge`, `assume` |
| `case NAME "title"` | a ledger with its known outcome | those, and `expect` |

Any file may `use` another. Each file is read once. All the files reached are one program.

- `use rules.fica` is `rules/fica.brac` under the project's root, from any file in the project.
  The root is the nearest folder, from the file's own upward, that holds `bracton.toml`. Nothing
  is searched for: a name is one file. A folder or file whose name is not a name of the language
  (`wa-wage`, say) cannot be used this way.
- `use "path"` is a file by its path from the file that says it. It is for a file outside any
  project.

`bracton.toml` says what the project is. All three fields are required, and no others are known:

```toml
name = "payroll"                      # a name, as the language writes them
description = "What the firm owes"    # one line, for people
bracton = "0.1"                       # the version of the language the files are written in
```

A project written in a later version of the language than the one reading it is refused.

## Values

| Written | Is | Notes |
|---|---|---|
| `E`, `week`, `週` | in a rule, a variable; in a ledger, a case, a table row or `between`, a symbol | any script; case means nothing. There a word of the language, such as `unit`, is a symbol too |
| `:wages`, `:court` | a symbol, anywhere | |
| `_` | anything | binds nothing |
| `_week` | a variable that may be written only once | |
| `46`, `38.5`, `1,240` | a number | exact. A comma groups only before three digits: `46, 8` is two numbers |
| `$30`, `€1,246.26`, `800 JPY`, `425 vouchers` | an amount in a unit | exact, until a rule rounds it. A sign or a unit must be declared, but for `$` |
| `22%` | a number | `0.22` |
| `2026-11-02` | a date | |
| `2026-11`, `2026-Q3` | a month, a quarter | in order within a kind; `2026-Q3 + 1` is `2026-Q4` |
| `2025-07-01..2026-06-30` | a span of days, both ends included | a period, such as a fiscal year; equal or not, not in order |
| `"time clock"` | a string | a quotation mark inside is written twice: `"the term ""wages"" means"` |
| `yes`, `no` | yes or no | |

| | Gives |
|---|---|
| amount ± amount, in one unit | an amount in that unit |
| amount × number, amount ÷ number | an amount in its unit |
| amount ÷ amount, in one unit | a number |
| amount ÷ amount, in two units | a rate: `$30 / 1 hour` is `$30.00/hour`, and times `46 hour` is `$1,380.00` |
| amounts in two units ±, a unit times itself, amount ± number | an error, which makes what rests on it undecided |
| date ± number | a date that many days away |
| date − date | a number of days |
| period ± number, period − period | the period that many on; a number of periods |

The exception is `0`: a sum of nothing is a plain `0`, and may be added to or compared with an
amount in any unit.

| Function | Gives |
|---|---|
| `max(a, b)`, `min(a, b)` | the larger, the smaller |
| `cents(m)`, `whole(m)` | an amount rounded to the hundredth, to a whole unit, halves up. `dollars` is `whole` |
| `minor(m)` | an amount rounded to its unit's least part: a cent, a yen, a thousandth of a dinar |
| `unit_of(m)` | the unit's name, as a symbol: `:USD`, `:vouchers` |
| `nearest(x, n)` | a number or an amount rounded to the nearest multiple of `n`, halves up |
| `floor(x, n)` | the same rounded down: `floor($1,234, $50)` is `$1,200.00` |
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
term NAME(Arg[: type], ...) [= Var[: type]] [over Arg] ["gloss"]
stub NAME(Arg[: type], ...) [= Var[: type]] "gloss"
judgment NAME(Arg[: type], ...) [= Var[: type]] "question with {Args}"
    answered by Party
    open to Party
    settled by Party
table LABEL ["gloss"] [otherwise unencoded]
    NAME(Args) [= Var]
    row VALUE ...
types Arg: type, ...
```

- **`otherwise unencoded`**: a lookup that gives the table's key and finds no row is a gap, not
  silence (step 9 does this by hand).
- **`_` in a row** is a row for any value of that argument. A row for the value itself wins over it.
- **`types`** gives an argument name its type in every declaration of the file that leaves it out.
- **A judgment with a value** is answered with one, as `is $412`, and read as `judged j(X) = V`.
  Unanswered, what rests on it is undecided.
- **`over Arg`** lets a term rest on itself at earlier values of that argument: a balance carried
  from year to year. Each value is worked out in turn, from the earliest, seeing only earlier ones;
  the rule must give the argument before it reads the term, and reading the same or a later value
  is an error.
- **Terms over a time may rest on each other**, when each is declared `over` its time: a balance and
  what is used of it, each year reading the other's last year. They are worked out together, a
  time at a time. One may read another at the same time, which is then worked out first; but not
  round in a circle at the same time. A rule must give its time before it reads any of them.
- **A term may be a function of its arguments.** A rule whose premises leave an argument of its
  conclusion without a value, such as `factor(B, Y) = index(Y - 1) / index(B)` with no premises at
  all, is worked out for whatever arguments it is read with, when it is read. Whatever reads it
  gives all of them. This suits a term, like an inflation factor, that no fact lists the arguments
  of. It needs no keyword: it is so for a declared term, or a conclusion something reads; any
  other rule that leaves its conclusion without a value is refused.
- **No arguments**: `fact year_found() = Year` is one value, read as `year_found() = F`.
- **`stub`** declares a word the rules rest on whose law is not encoded yet, such as taxable income
  before section 63 is: `stub taxable_income(Taxpayer, Year) = Amount "taxable income (section 63)"`.
  No rule may conclude it, and nobody attests it. A ledger or case `assume`s what it comes to, and
  every proof that rests on the value says it was assumed. Where nothing is assumed there is none,
  as for a fact nobody attested. When its law is encoded, it becomes a `term` with rules, and the
  assumptions go. It is not a fact: a fact is what a record shows, a stub is law still to be
  written.
- **In a table**, a cell may be a fraction, `1/6`. A `cites` line among the rows cites for every row
  after it, until the next.

A rules file may say where the text its rules encode is published, and a rule may say for itself:

```bracton
link "(2\d\d)((?:\([^)]+\))*).*" "https://www.law.cornell.edu/uscode/text/29/{1}#{2|_}"
link ".*" "https://www.law.cornell.edu/uscode/text/29/207"

rule (a)(7) "the optional flat rate of 22 percent"
    source "https://www.ecfr.gov/current/title-26/section-31.3402(g)-1#p-31.3402(g)-1(a)(7)"
    ...
```

A label is matched against each `link` pattern in turn, the whole label; the first that fits gives
the address, with `{1}` for the first group, `{1|_}` for it with `(a)(1)` written `a_1`, and
`{label}` for the label. A rule's own `source` comes first. `explain --links` prints the address
under each rule, and `serve` makes each label in a proof a link.

A rule may also say which words of that text it takes:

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

`cites "WORDS"` quotes the place the rule's label names. `cites PLACE "WORDS"` quotes another
place, written as a label is and sent through the same `link` patterns, and `cites PLACE` names one
without quoting it. A rule may have any number, before its conclusion. A table may have them before
the line that says what its rows mean, for all its rows, and a row may end with its own. With
`--links`, `explain` prints the address of each, which opens the published page at the words in a
browser that can link to text. The words are not checked against the text: the interpreter does
not hold it.

A type is `party`, `symbol`, `date`, `number`, `text`, `yes_or_no`, `amount` (in any unit), a unit
or rate (`USD`, `USD/hour`), or `one of (:single, :joint, :head)`. Without one, an argument may be
anything. An argument named after `attested by`, `answered by`, `open to` or `settled by` is a
party. A declaration may run over several lines, its gloss on the last.

```bracton
fact hours(Employer: party, Worker: party, Week: date) = H: number
    "hours worked in the workweek"
    attested by Employer or Worker
```

A unit's amounts can be written anywhere after it is declared, in its own file or any file that
uses it. A predicate is a `fact`, a `term`, a `judgment`, or concluded by rules, and has the same number
of arguments everywhere. No rule may conclude a fact or a judgment.

## Rules

```bracton
rule LABEL ["gloss"]
    [overrides LABEL ...]
    [disapplies LABEL for NAME(Args)]
    [waivable]
    [source "ADDRESS"]
    [cites [PLACE] ["WORDS"]]
    NAME(Args) [= EXPR | = unencoded] [due EXPR]
    when
        PREMISE
        PREMISE
    [from DATE] [until DATE] at EXPR
```

A rule that only `disapplies` has no conclusion, and the variables of its `for` key that its body does
not give range over what the rules it sets aside conclude. One that concludes `owes` must have
`due`. A conclusion may have `_` for an argument, and then holds for any value of it.

| Premise | Holds when |
|---|---|
| `p(X, Y) = V` | there is such an atom; unbound variables are bound, once for each match |
| `p(X, Y)` | the atom holds (its value is yes); for something with values, it has one |
| `p(X, _) = _` | there is such an atom, whatever its value |
| `not p(X)` | there is none |
| `not p(X, Z) where Z < D` | there is none for which the conditions hold |
| `judged j(X)`, `judged not j(X)` | the judgment was answered yes, no |
| `judged j(X) = V` | the judgment, answered with a value, was answered `V` |
| `A < B` (`= != < <= > >=`) | the comparison holds. Ordering is only between numbers, amounts in one unit, or dates |
| `V = EXPR` | with `V` unbound, binds it |
| `T = sum of p(X, _)` | binds `T` to the sum of the matching values |
| `T = sum of p(X, D) where D <= Day` | the same, of those for which the conditions hold |
| `T = min of p(X, _)`, `max of`, `count of` | the least, the greatest, how many. Of nothing, min and max do not hold; a count is 0 |
| `V = latest of p(X, D) by D` | the value of the match latest by `D`; of nothing, it does not hold |
| `N = count of p(X, Y) = V where V > $0` | the aggregate of the matches whose value meets the conditions |
| `A > 1983 or B < 3 and C = 2` | the condition holds; `and` binds closer than `or`, parentheses group. If it cannot be told, it is undecided |
| `rate(Y) * Hours > $100` | reads the term's value for those arguments; where it has none, the comparison does not hold |

A condition is comparisons joined by `and` and `or`, grouped by parentheses: on a line of its own,
after `where` on an aggregate or `not`, anywhere one is wanted. A term's value may be read in any
expression, as `rate(Y)`, with all its arguments: in a condition, the conclusion's value, or its
due date, but not inside the arguments of another premise, where it is read as a premise of its
own. In a condition, a comparison that reads a term with no value is false; in a conclusion's value,
the rule does not hold. A line that starts `p(...)` and has only `= VALUE` after it is a premise
that reads `p`, and may give `VALUE` a value; anything more makes it a condition.

Premises are read top to bottom; a variable must be bound before it is used anywhere but as a
bare argument or value of an atom.

## Contradictions

Some things the law says cannot all be so: a person is an individual or a trust, not both; nobody
has an age below nothing. A contradiction is a rule with no conclusion, only the premises that
cannot all hold:

```bracton
contradiction LABEL ["gloss"]
    [source "ADDRESS"]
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

`exclusive` is short for a contradiction for each pair of the atoms under it: no two of them may
hold together, joined on the variables they share.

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

A contradiction does not say which premise is wrong, so where its premises all hold each of them
is undecided, with an `inconsistent` issue, and so is everything that rests on any of them. Where
they may all hold, because one of them turns on an open question, each is undecided on that
question: whatever is called decided comes out the same however it is answered. Making something
undecided can bring another contradiction within reach, through a `not`; the engine goes round
until there are no more. `bracton explain` shows the contradiction's proof under the issue.

Its premises are those of a rule, but for `not`: a contradiction is of what is so, and with `not`
it would be one of what nobody has said yet. Where the law says which of two things prevails, write
that as a rule, with `overrides`; a contradiction is for where it says only that they cannot both
be. Nor is it a prohibition: a return filed that should not have been is a fact with consequences,
for rules to work out.

The interview does not ask what a contradiction rules out: told that the taxpayer is an individual,
it does not ask whether it is also a trust.

## Ledgers and cases

```bracton
event NAME(values) [= value] on DATE attested by who [via "how"], who [via "how"]
answer JUDGMENT(values) is yes|no on DATE by person for party because "reason"
challenge JUDGMENT(values) on DATE by party because "reason"
expect NAME(values) = value [within value]
expect no NAME(values)
expect asks JUDGMENT(values)
expect undecided NAME(values) [because "WORDS"]
assume STUB(values) [= value] [because "why"]
events NAME from "file.csv" [on DATE | on COLUMN] attested by who [via "how"], who [via "how"]
```

`events` makes an event of each row of a CSV file, for records too many to write one by one: a
price index month by month, a table the Secretary publishes. The file's first row names a column
for each argument of the fact, as its declaration names them, and one for its value if it has one,
in any order. The day of each event is the `on` column, or one day for every row (`on 2016-12-31`),
or a column already there (`on Published`). With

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
a unit is an amount in it (`2243` for `$2,243`), and text is taken as it is, without quotes. The
path is from the file that says it. Whatever is wrong is reported at the row of the CSV file.

## Commands

| | |
|---|---|
| `python3 -m bracton state FILE` | each obligation and what is left of it |
| `python3 -m bracton explain FILE` | each obligation with its proof; `--links` adds where each rule is published |
| `python3 -m bracton ask FILE` | the open issues, who answers each, and what each answer would change |
| `python3 -m bracton audit FILE` | each proof rechecked, and how its facts are attested |
| `python3 -m bracton reconcile OURS THEIRS` | where two ledgers part |
| `python3 -m bracton cases FILE_OR_DIR ...` | run the cases |
| `python3 -m bracton serve LEDGER` | the same in a browser, with forms that record events and answers in the ledger |

All but `cases` and `serve` take `--as-of DATE` and `--about WORD` (a party, kind or period; repeatable).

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
- a character that changes the order in which text is shown from the order it is read, anywhere;
  an invisible one outside quotes and comments;
- a unit declared twice, a sign that already writes a unit, or an amount in a unit nobody declared;
- `owes` without a due date or without four arguments;
- `overrides` or `disapplies` naming no rule, or a rule about another predicate;
- a contradiction with `not` among its premises, or that reads nothing; `exclusive` with fewer than
  two atoms;
- `cites` with neither a place nor words;
- rules that override each other in a circle;
- a circular definition: a predicate that rests, through other rules, on itself, but for terms
  declared `over` an argument, resting on themselves and each other. Some tax law is circular on
  purpose, at the same time; it cannot be written here yet;
- a rule for a term declared `over` an argument that reads it, or a term worked out with it, before
  it knows the argument;
- a term worked out for the arguments it is read with, or a term's value in an expression, read
  without all its arguments; a term's value read inside another premise's arguments, the
  conclusion's arguments, or the date a rule is in force at;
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
- **Silence is absence.** A missing fact makes `not` succeed and a sum smaller. Where silence
  should be a gap, say so with `unencoded` (step 9) or `otherwise unencoded` on a table. A rule
  that lists a table with its key left open, as `wage(Y) = W when rate(Y) = W` does, still goes
  silent: read the table by its key where it is used.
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
- `rules/settlement.brac`: payment, release, payment in another unit, and what is outstanding.
- `rules/currencies.brac`: the currencies of ISO 4217, as `unit`s.
- `examples/points/`: points earned on purchases, spent at a cent each and lapsing after a year,
  oldest first.
- `rules/flsa.brac` and `rules/cfr541.brac`: exceptions to exceptions, from a statute and its
  regulations.
- `rules/fit.brac`: long tables and exact arithmetic.
- `rules/seattle_pay.brac`: guarding against silence with `unencoded`.
- `cases/`: nearly 480 cases, many of them written by an agent that had not seen the rules.
