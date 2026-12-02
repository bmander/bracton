# A primer on the Owes language

Owes is the language of this repository: records of what happened and rules that apply go in;
what each party owes, with the proof of it, comes out. This primer teaches it from a small example
and then goes through each part. The design and its reasons are in
[who-owes-whom.md](who-owes-whom.md); how far the encoded law is checked is in the
[README](README.md). The parser is `owes/lang.py`, and where this primer and the parser disagree,
the parser is right.

Every example below was run. The outputs are copied from the runs.

## 1. A first example

A made-up ordinance on parcel couriers, a contract between a shop and a courier, and the
records of two months. Save the three files in a folder beside `rules/`, say `scratch/`, and run:

```
python3 -m owes state scratch/spring.owes
```

**`scratch/delivery.owes`**, the public rules:

```
public delivery "A made-up ordinance on parcel couriers"

use "../rules/settlement.owes"

# ---- what may be recorded, and by whom
fact carries_for(Shop, Courier) "the courier carries the shop's parcels"
    attested by Shop or Courier
fact parcels(Shop, Courier, Month) = N "parcels delivered in the month"
    attested by Shop or Courier
fact late(Shop, Courier, Month) = N "parcels delivered after the promised day"
    attested by Shop

# ---- what is left to a contract
term rate(Shop, Courier) = Price "what one parcel pays"

# ---- what only a person can say
judgment excused(Shop, Courier, Month)
    "Were {Courier}'s late deliveries in {Month} caused by {Shop}, or by something nobody could foresee?"
    answered by Courier
    open to Shop
    settled by court

table floor "the least a parcel may pay"
    least_rate(Year) = Price
    row 2025 $4.00
    row 2026 $4.50

rule 1 "a parcel delivered pays the agreed rate"
    earned(S, C, Month, parcels) = N * R
    when carries_for(S, C)
         parcels(S, C, Month) = N
         rate(S, C) = R

rule 1-floor "but never less than the floor for the year"
    overrides 1
    earned(S, C, Month, parcels) = N * Least
    when parcels(S, C, Month) = N
         rate(S, C) = R
         least_rate(year(Month)) = Least
         R < Least

rule 2 "a late parcel forfeits half its pay"
    waivable
    earned(S, C, Month, lateness) = -L * R / 2
    when late(S, C, Month) = L
         rate(S, C) = R
    from 2026-04-01 at Month

rule 2(a) "unless the lateness is excused"
    disapplies 2 for earned(S, C, Month, lateness)
    when late(S, C, Month) = _
         judged excused(S, C, Month)

rule 3 "what is earned in a month is owed by the 15th of the next"
    owes(S, C, carriage, Month) = cents(T)  due next_month(Month, 15)
    when carries_for(S, C)
         parcels(S, C, Month) = _
         T = sum of earned(S, C, Month, _)
```

**`scratch/contract.owes`**, a contract that fills in the rate:

```
contract shop_bikes "Carriage agreement of 2 March 2026" between corner_shop, quick_bikes

use "delivery.owes"

rule clause-1 "each parcel pays $5"
    rate(corner_shop, quick_bikes) = $5
```

**`scratch/spring.owes`**, a ledger of what happened:

```
ledger spring "Corner Shop and Quick Bikes, spring 2026"

use "contract.owes"

event signed(shop_bikes, corner_shop) on 2026-03-02 attested by corner_shop
event signed(shop_bikes, quick_bikes) on 2026-03-02 attested by quick_bikes
event carries_for(corner_shop, quick_bikes) on 2026-03-02
    attested by corner_shop, quick_bikes

# Months are named by their first day.
event parcels(corner_shop, quick_bikes, 2026-03-01) = 120 on 2026-03-31
    attested by quick_bikes via "dispatch app", corner_shop
event parcels(corner_shop, quick_bikes, 2026-04-01) = 140 on 2026-04-30
    attested by quick_bikes via "dispatch app"
event late(corner_shop, quick_bikes, 2026-04-01) = 6 on 2026-04-30
    attested by corner_shop

event paid(corner_shop, quick_bikes, carriage, 2026-03-01, transfer_1) = $600 on 2026-04-10
    attested by corner_shop, quick_bikes
```

What comes out:

```
$ python3 -m owes state scratch/spring.owes
corner_shop owes quick_bikes $600.00 for carriage, 2026-03-01, due 2026-04-15; discharged
corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
    judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
```

March is owed and paid. April is **undecided**: six parcels were late, and whether that forfeits
$15 turns on a question no rule can answer. The engine does not guess. It says who must answer,
and what each answer would mean:

```
$ python3 -m owes ask scratch/spring.owes
judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
    to be answered by quick_bikes
    open to challenge by corner_shop
    settled by court
    corner_shop owes quick_bikes for carriage, 2026-04-01:  if yes $700.00, if no $685.00
```

`explain` shows the proof of each obligation, every step down to the attested facts:

```
$ python3 -m owes explain scratch/spring.owes --about 2026-04-01
corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
  owes(corner_shop, quick_bikes, carriage, 2026-04-01) = ?    delivery/3
      “what is earned in a month is owed by the 15th of the next”
    carries_for(corner_shop, quick_bikes)    [attested by corner_shop, quick_bikes, 2026-03-02]
    parcels(corner_shop, quick_bikes, 2026-04-01) = 140    [attested by quick_bikes (dispatch app), 2026-04-30]
    earned(corner_shop, quick_bikes, 2026-04-01, parcels) = $700.00    delivery/1
        “a parcel delivered pays the agreed rate”
      ...
      rate(corner_shop, quick_bikes) = $5.00    shop_bikes/clause-1
          “each parcel pays $5”
        signed(shop_bikes, corner_shop)    [attested by corner_shop, 2026-03-02]
        signed(shop_bikes, quick_bikes)    [attested by quick_bikes, 2026-03-02]
      except under delivery/1-floor?  no: not R $5.00 < Least $4.50
    earned(corner_shop, quick_bikes, 2026-04-01, lateness) = -$15.00    delivery/2
        “a late parcel forfeits half its pay”
      late(corner_shop, quick_bikes, 2026-04-01) = 6    [attested by corner_shop, 2026-04-30]
      rate(corner_shop, quick_bikes) = $5.00    shop_bikes/clause-1  (as above)
      except under delivery/2(a)?  OPEN
        excused(corner_shop, quick_bikes, 2026-04-01)?  OPEN
  judgment: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
```

The rest of this primer explains each piece.

## 2. Files and blocks

A file is a sequence of **blocks**. A block starts at the left margin with a keyword; the indented
lines under it belong to it. `#` starts a comment, except inside a string. Blank lines are
ignored. Indentation inside a block is free, but by custom the body of a rule lines up under the
first premise after `when`.

The first block says what the file is:

| Header | What it is | What it may hold |
|---|---|---|
| `public NAME "title"` | Rules anyone is bound by: a statute, a regulation, a published table | `fact`, `term`, `judgment`, `rule`, `table` |
| `contract NAME "title" between a, b` | Rules only its parties are bound by, once they have signed | the same |
| `ledger NAME "title"` | What happened: events, answers to judgments, challenges | `event`, `answer`, `challenge` |
| `case NAME "title"` | A ledger with the outcome it is known to have, for testing | those, and `expect` |

`NAME` is the name of the ruleset. Rule labels are qualified by it: rule `2` in `delivery` is
`delivery/2`.

`use "path"` brings in another file, relative to this one. Each file is read once however many
times it is used. A ledger uses the contracts and rules it is about; a contract uses the public
rules it builds on. All the files reached are one program, so a name declared anywhere can be used
anywhere.

## 3. Values

| Written | Is | Notes |
|---|---|---|
| `ana`, `wages`, `outside_sales` | a **symbol** | starts lower case. A party, a kind, a name |
| `E`, `Week`, `Rate` | a **variable** | starts upper case |
| `_` | anything | matches any value and binds nothing |
| `46`, `38.5`, `1,240` | a number | exact. A comma groups only before three digits: `46, 8` is two numbers |
| `$30`, `$1,246.26`, `$9.375` | **money** | exact, not rounded until a rule rounds it |
| `22%`, `9.9%` | a number | `22%` is `0.22` |
| `2026-11-02` | a date | |
| `"time clock"` | a string | no escapes |
| `yes`, `no` | yes or no | |

Arithmetic is `+ - * /` with the usual precedence, parentheses and unary minus. It is exact: there
are no floating-point numbers anywhere. **Money is a type**:

| | Gives |
|---|---|
| money + money, money − money | money |
| money × number, money ÷ number | money |
| money ÷ money | a number |
| money × money, money + number | an error |
| date + number | the date that many days later |
| date − date | a number of days |

The one exception is `0`: a sum of nothing is a plain `0`, and may be added to or compared with
money.

An error in arithmetic does not stop the run. It makes what depended on it undecided, with the
error as the reason:

```
corner_shop owes quick_bikes ? for carriage, 2026-03-01: undecided
    error: shop_bikes/a: cannot compute $5.00 * $5.00
```

Functions:

| Function | Gives |
|---|---|
| `max(a, b)`, `min(a, b)` | the larger, the smaller |
| `cents(m)` | money rounded to the cent, halves up |
| `dollars(m)` | money rounded to the dollar, halves up |
| `nearest(x, n)` | a number rounded to the nearest multiple of `n`, halves up |
| `year(d)` | the year of a date, as a number |
| `day(y, m, d)` | the date |
| `next_month(d, n)` | day `n` of the month after `d` |
| `weekday(d)` | 1 for Monday to 7 for Sunday |

There are no others, and a function's name followed by `(` cannot be used as a predicate.

## 4. Atoms

Everything the system knows is an **atom**: a predicate, its arguments, and a value.

```
hours(acme, ana, 2026-11-02) = 46
rate(corner_shop, quick_bikes) = $5
carries_for(corner_shop, quick_bikes)          # no value: the value is yes
```

The predicate and its arguments are the **key**. For one key there is at most one value; two
different values for the same key is a dispute or a conflict (section 9). Where several things
add up, as pay for the week does from hours, overtime, bonuses, give each its own key with an
extra argument and sum them:

```
earned(S, C, Month, parcels) = ...
earned(S, C, Month, lateness) = ...
T = sum of earned(S, C, Month, _)
```

A predicate has the same number of arguments everywhere it appears, and this is checked.

## 5. Declarations: what may be recorded, left open or asked

Before a rule can read a predicate, something must say where it comes from. There are four
sources: a `fact`, a `term`, a `judgment`, or a rule that concludes it.

### fact

```
fact parcels(Shop, Courier, Month) = N "parcels delivered in the month"
    attested by Shop or Courier
```

A fact is something that happens and is recorded in a ledger. The declaration says who is
**competent to attest** it: a variable from the arguments (here, either party), or a fixed symbol
(`attested by Employer or irs`). An event attested only by someone else is ignored, with a warning
(section 8). A fact without `= Value` is a yes or no.

No rule may conclude a fact. If it could be derived, it is not a fact.

### term

```
term rate(Shop, Courier) = Price "what one parcel pays"
```

A word the rules use and leave for a contract, or for other rules, to fill in. The declaration
gives its shape, so rules can read it before anyone has defined it. If nobody defines it, rules
that need it do not fire.

`owes` is itself a term, declared in `rules/settlement.owes`:

```
term owes(Debtor, Creditor, Kind, Period) = Amount "an obligation; its rule gives the due date"
```

### judgment

```
judgment excused(Shop, Courier, Month)
    "Were {Courier}'s late deliveries in {Month} caused by {Shop}, or by something nobody could foresee?"
    answered by Courier
    open to Shop
    settled by court
```

A question no rule can answer: "reasonable", "bona fide", "in the capacity of". The system is
formal up to these words and not through them. A judgment names the question (with `{Variable}`
filled in from the arguments), who answers it in the first place, who may challenge the answer,
and who settles it. Each is a variable from the arguments or a fixed symbol like `court`.

A rule reads a judgment only with `judged`, never as a plain premise:

```
judged excused(S, C, Month)         # holds if the answer is yes
judged not excused(S, C, Month)     # holds if the answer is no
```

Until somebody answers, the premise is open and whatever rests on it is undecided. Judgments are
yes or no; there is no judgment that answers with a number.

## 6. Rules

```
rule 1 "a parcel delivered pays the agreed rate"
    earned(S, C, Month, parcels) = N * R
    when carries_for(S, C)
         parcels(S, C, Month) = N
         rate(S, C) = R
```

- `rule LABEL "gloss"`. The label is one word with no spaces; legal citations such as `207(a)(1)`
  or `541.600(a)-basis` are fine. The gloss is the text the rule encodes, quoted, and appears in
  every proof. If it is too long for the line, put the whole of it on the next line instead,
  indented and starting with `"`. A judgment's question can go there the same way.
- **The conclusion**, on one line of its own: an atom, and an expression for its value. Variables
  in it must be bound by the premises.
- `when` and the **premises**, one to a line, all of which must hold.

### Premises

| Premise | Holds when |
|---|---|
| `parcels(S, C, Month) = N` | there is such an atom. Unbound variables are bound by it, once for each match |
| `parcels(S, C, Month) = _` | there is such an atom, whatever its value |
| `carries_for(S, C)` | the atom holds (its value is yes) |
| `not salary_basis(E, W) = _` | there is no such atom |
| `not w4(E, W, Earlier) = _ where Earlier < From` | there is none for which the conditions hold. Variables new in the `not` are its own |
| `judged excused(S, C, Month)` | the judgment was answered yes (section 5) |
| `H > 40` | the comparison holds: `= != < <= > >=` |
| `Least = N * 4` | with `Least` unbound, binds it |
| `T = sum of earned(S, C, Month, _)` | binds `T` to the sum of the values of all matching atoms |
| `T = sum of in_period(E, D2, Close) where D2 <= Day` | the same, of those for which the conditions hold |

Premises are read **top to bottom**, and every variable must be bound before it is used in an
expression, a comparison, a `not`, a `judged`, or an argument that is not a bare variable. So
`least_rate(year(Month)) = Least` must come after something has bound `Month`. This is checked
before anything runs:

```
error: bad.owes:5: in shop_bikes/unbound, X has no value in the conclusion
```

A rule fires once for every way its premises can be matched. One rule can conclude many keys.

Ordering comparisons (`<`, `>` and the rest) are only between two numbers, two amounts of money or
two dates.

### Obligations and due dates

A rule that concludes `owes` must say when it is due, after the value on the same line:

```
owes(S, C, carriage, Month) = cents(T)  due next_month(Month, 15)
```

`owes` always has four arguments: debtor, creditor, kind, period. Its value is the amount.

### Law nobody has encoded

```
rule kind-unlisted "whether this kind of payment is in the regular rate"
    remuneration(E, W, Week, Item) = unencoded
    when other_pay(E, W, Week, Item, Kind) = _
         not pay_kind(Kind) = _
```

`= unencoded` says there is law here that has not been written down. It is an open issue, not
zero: whatever rests on it is undecided, and says why.

```
    gap: not encoded: whether this kind of payment is in the regular rate: remuneration(...)
```

Use it to fence the edge of what is encoded: years whose tables are missing, kinds of payment no
rule lists, a place of work nobody recorded.

### Tables

A published schedule is a `table`. The first indented line says what a row means; each `row` gives
values for its variables, in order:

```
table floor "the least a parcel may pay"
    least_rate(Year) = Price
    row 2025 $4.00
    row 2026 $4.50
```

Each row is a rule labelled with the table's label. Arguments that are not variables in the first
line are fixed for every row. A table can have no value, for a list:

```
table salary-tested "541.600(a), 541.400(b), 541.601(b)"
    salary_test(Capacity)
    row executive
    row administrative
```

Two rows with the same key are refused. Row values are plain values, not expressions.

## 7. Exceptions

Legal text is mostly general rules with exceptions, and exceptions to those. There are two ways to
write one.

### overrides: a different result

```
rule 1-floor "but never less than the floor for the year"
    overrides 1
    earned(S, C, Month, parcels) = N * Least
    when ...
         R < Least
```

Where `1-floor` holds for a key, it **replaces** the result of `1` for the same key. It must
conclude the same predicate. `overrides` takes one or more labels, separated by spaces, and may be
given on more than one line. A label with no `/` is in the same ruleset; another ruleset's rule is
`ruleset/label`.

Priority is transitive among rules that conclude something: if A overrides B and B overrides C, A
overrides C too.

### disapplies: no result

```
rule 2(a) "unless the lateness is excused"
    disapplies 2 for earned(S, C, Month, lateness)
    when late(S, C, Month) = _
         judged excused(S, C, Month)
```

A rule with `disapplies LABEL for ATOM` and no conclusion takes `LABEL` out of play for the keys
`ATOM` names, and puts nothing in its place. It is not transitive: an exception to an exception
**brings the general rule back**. `rules/flsa.owes` uses this throughout, for exemptions and the
limits on them.

### What happens when the exception is open

If the exception is undecided (its judgment unanswered, its facts disputed), the rule it attacks
is undecided too. If the exception plainly fails, it is shown in the proof and dropped:

```
      except under delivery/1-floor?  no: not R $5.00 < Least $4.50
      except under delivery/2(a)?  OPEN
```

Rules that override each other in a circle are refused.

### Dates in force

```
rule 2 "a late parcel forfeits half its pay"
    ...
    from 2026-04-01 at Month
```

`from DATE`, `until DATE`, or both, then `at EXPR`: the rule is in force for a match only if the
value of `EXPR` falls in the period, both ends included. Give several lines for several periods.
`EXPR` is usually the date the key is about (a week, a month, a pay date), not the date the
program is run. A rule that is not in force is out, and the proof says so.

The rules in `rules/` mostly do this with ordinary premises instead (`Week < 2020-01-01`) or with
tables keyed by year, which keeps the dates in the proof.

## 8. Contracts

```
contract shop_bikes "Carriage agreement of 2 March 2026" between corner_shop, quick_bikes
```

A contract is a set of rules like any other, with three limits that are checked before anything
runs.

**It binds nobody until everybody has signed.** Every rule in a contract has the hidden premises
`signed(shop_bikes, corner_shop)` and `signed(shop_bikes, quick_bikes)`. A ledger records the
signatures as events, each attested by its party.

**It speaks only of its parties.** The first two arguments of everything a contract concludes must
be its parties:

```
error: bad.owes:5: a contract between corner_shop and quick_bikes can only speak of them
```

**It sets aside a public rule only if that rule is `waivable`.** Rule `2` above is, so the
contract may say:

```
rule no-forfeit "lateness forfeits nothing"
    disapplies delivery/2 for earned(corner_shop, quick_bikes, Month, lateness)
    when late(corner_shop, quick_bikes, Month) = _
```

Rule `1-floor` is not, so this is refused:

```
error: bad.owes:5: a contract cannot set aside delivery/1-floor: that rule is not marked waivable
```

A contract may override another contract only if both are between the same parties.

## 9. Ledgers

### Events

```
event parcels(corner_shop, quick_bikes, 2026-04-01) = 140 on 2026-04-30
    attested by quick_bikes via "dispatch app"
```

An event is an atom with plain values (no variables), the date it was recorded, and who attests
it, each optionally `via` how they know. Several attesters are separated by commas. Events may
run over several lines.

- An event attested by nobody competent is **ignored, with a warning**. It is not an error:

  ```
  warning: answered.owes:9: late(corner_shop, quick_bikes, 2026-03-01) ignored: quick_bikes cannot attest it, only corner_shop
  ```

- The same atom with the same value from several events is one fact with all their attesters.
- The same key with **different values** is a dispute. What rests on it is undecided:

  ```
  corner_shop owes quick_bikes ? for carriage, 2026-04-01: undecided
      disputed: parcels(corner_shop, quick_bikes, 2026-04-01): 140 according to quick_bikes (dispatch app); 138 according to corner_shop (receipts)
  ```

- **A fact nobody recorded is absent, not unknown.** A deduction nobody recorded is no deduction.
  Where silence should be a gap, the rules must say so with `unencoded` (see `place-unrecorded`
  in `rules/seattle-pay.owes`).

### Answers

```
answer excused(corner_shop, quick_bikes, 2026-04-01) is yes on 2026-05-02
    by dispatcher for quick_bikes because "the bridge was shut for two days"
```

`by` is the person who answered; `for` is the party they answer for, which must be the one the
judgment names in `answered by` or `settled by`. Anyone else's answer is ignored with a warning.
Among first answers, the latest stands. An answer for the party that settles is final: later first
answers do not displace it.

### Challenges

```
challenge excused(corner_shop, quick_bikes, 2026-04-01) on 2026-05-04
    by corner_shop because "the closure was announced a week ahead"
```

Only the party the judgment is `open to` may challenge. A challenge does not suspend the answer:
the obligation stands and is marked contested, and `ask` shows what the other answer would give.
With the answer and challenge above in `scratch/contested.owes`, a ledger that starts with
`use "spring.owes"`:

```
$ python3 -m owes state scratch/contested.owes --as-of 2026-05-10
corner_shop owes quick_bikes $700.00 for carriage, 2026-04-01, due 2026-05-15; $700.00 outstanding

$ python3 -m owes ask scratch/contested.owes --as-of 2026-05-10
contested: Were quick_bikes's late deliveries in 2026-04-01 caused by corner_shop, or by something nobody could foresee?
    answered yes by dispatcher for quick_bikes: the bridge was shut for two days
    challenged by corner_shop, 2026-05-04: the closure was announced a week ahead
    corner_shop owes quick_bikes for carriage, 2026-04-01:  if yes $700.00, if no $685.00
```

When the court answers, that is the end of it:

```
answer excused(corner_shop, quick_bikes, 2026-04-01) is no on 2026-06-20
    by small_claims for court because "the closure was announced; another route was open"
```

```
$ python3 -m owes state scratch/contested.owes --as-of 2026-07-01
corner_shop owes quick_bikes $685.00 for carriage, 2026-04-01, due 2026-05-15; $685.00 outstanding, overdue on 2026-07-01
```

`--as-of DATE` counts only events, answers and challenges recorded on or before that date.

## 10. Payment, release and what is outstanding

`rules/settlement.owes` is short and worth reading whole. It declares:

```
fact paid(Debtor, Creditor, Kind, Period, Ref) = Amount       attested by Debtor or Creditor
fact released(Creditor, Debtor, Kind, Period, Ref) = Amount   attested by Creditor
```

and concludes `discharged` from each, `may_release` for every creditor, and

```
rule outstanding "what is owed less what is discharged"
    outstanding(D, C, Kind, Period) = Owed - Done
    when owes(D, C, Kind, Period) = Owed
         Done = sum of discharged(D, C, Kind, Period, _)
```

The power to release is an ordinary conclusion, so other rules can take it away. The Fair Labor
Standards Act does, for wages that include an overtime premium:

```
rule 541.4 "a worker cannot waive what the Act gives"
    disapplies settlement/power-to-release for may_release(W, E, wages, Week)
    when premium(E, W, Week) = P
         P > 0
```

A release without the power discharges nothing; `examples/ana/november.owes` has one.

## 11. Three outcomes

A conclusion holds, does not hold, or is **undecided**. It is undecided when it turns on:

| Issue | Means |
|---|---|
| `judgment` | a judgment nobody has answered |
| `disputed` | attested facts that disagree |
| `conflict` | rules that give different values for one key, neither prevailing |
| `gap` | law marked `unencoded` |
| `error` | arithmetic that makes no sense, such as money times money |

The issue is carried to everything that depends on it, and dropped wherever it cannot matter: an
open exception to a rule that fails anyway, or a rival that would give the same value. Two rules
that give the same value for a key do not conflict. Two that give different values do:

```
    conflict: rate(corner_shop, quick_bikes): $5.00 by shop_bikes/a; $6.00 by shop_bikes/b
```

The promise is that whatever is called decided comes out the same however the open questions are
answered.

## 12. Cases

A case is a ledger with the outcome it is known to have. It is how the rules are tested against
worked examples, settled disputes and published tables.

```
case march_late "Lateness in March, before section 2 is in force"

use "contract.owes"

event ...

expect owes(corner_shop, quick_bikes, carriage, 2026-03-01) = $600
expect no earned(corner_shop, quick_bikes, 2026-03-01, lateness)
expect asks excused(corner_shop, quick_bikes, 2026-04-01)
```

| | Passes when |
|---|---|
| `expect ATOM = VALUE` | it is derived, decided, with that value, and its proof checks |
| `expect ATOM = VALUE within X` | the same, within `X` (for a source that states its answer roughly, as in `cases/seattle/`) |
| `expect no ATOM` | nothing is derived for that key, decided or not |
| `expect asks JUDGMENT(...)` | something undecided turns on that judgment |

```
$ python3 -m owes cases scratch
agrees   march-late: Lateness in March, before section 2 is in force
1 of 1 settled cases come out as they were settled
```

A warning, or a case that expects nothing, counts as a difference.

## 13. The views

| Command | Shows |
|---|---|
| `python3 -m owes state FILE` | each obligation, and what is left of it: outstanding, discharged, overpaid, overdue, contested |
| `python3 -m owes explain FILE` | each obligation with its proof |
| `python3 -m owes ask FILE` | the open issues, who answers each, and what each answer would change |
| `python3 -m owes audit FILE` | rechecks each proof without the search that found it, and lists each fact by how many parties attest it |
| `python3 -m owes reconcile OURS THEIRS` | where two ledgers part |
| `python3 -m owes cases FILE_OR_DIR ...` | runs the cases |

All but `cases` take `--as-of DATE` and `--about WORD`, which keeps only obligations naming that
party, kind or period and may be repeated.

`reconcile` finds the first step at which two derivations differ, which is either a fact or the
reading of a rule:

```
$ python3 -m owes reconcile scratch/shop-books.owes scratch/bike-books.owes
corner_shop owes quick_bikes for carriage, 2026-03-01: shop_books has $590.00, bike_books has $600.00
    they part on a fact: parcels(corner_shop, quick_bikes, 2026-03-01)
        shop_books: 118, attested by corner_shop (receipts), 2026-03-31
        bike_books: 120, attested by quick_bikes (dispatch app), 2026-03-31
```

## 14. What is refused before anything runs

A program is checked whole when it is loaded. Each of these is an error with the file and line:

- a block in the wrong kind of file, or a keyword that starts nothing;
- a predicate used with different numbers of arguments, or that nothing declares or concludes;
- a rule that concludes a `fact` or a `judgment`;
- a judgment read without `judged`, or `judged` on something that is not a judgment;
- a variable used before it is bound;
- `owes` without a due date, or without four arguments;
- `overrides` or `disapplies` naming a rule that does not exist, or one about another predicate;
- rules that override each other in a circle;
- a **circular definition**: a predicate that rests, through other rules, on itself. Some tax law
  is circular on purpose; it cannot be written here yet;
- a contract that speaks of others, sets aside a public rule not marked `waivable`, or sets aside a
  contract between other parties;
- an event, answer or challenge about something not declared, or with the wrong number of
  arguments.

## 15. Things that catch people out

- **A lower-case name is a symbol, not a variable.** `least_rate(2026) = r` asks whether the floor
  is the symbol `r`. It never is, so the rule never fires, and nothing says so.
- **A sum of nothing is 0.** If the atoms a sum reads are missing, the sum is `0` and the
  obligation is `$0.00`, not absent. Add `T > 0` if nothing should be owed then, as
  `flsa/778.106` does.
- **Missing facts are absent.** `not` succeeds on them. Make silence a gap with `unencoded` where
  that is what the law means.
- **One key, one value.** Two rules adding to the same total need distinct keys (an item argument),
  or they conflict.
- **A conclusion is one line**, with its `due`. Premises are one to a line.
- **Labels across files need their ruleset**: `disapplies settlement/power-to-release ...`.
- **Answers are for exact arguments.** `excused(corner_shop, quick_bikes, 2026-04-01)` says
  nothing about May.
- **Warnings are not errors.** An event attested by the wrong party, or an answer given for the
  wrong party, is dropped and the run goes on. Read the warnings.
- **Names are trusted.** Attestations are not signed. Anyone who writes `for court` is the court.

## 16. Where to read next

- `examples/ana/`: the example from [who-owes-whom.md](who-owes-whom.md), with two ledgers that
  disagree (`acme.owes`, `ana.owes`), a month of taxes and payments (`november.owes`), and the
  same month in Oregon.
- `rules/settlement.owes`: payment, release and what is outstanding, in 32 lines.
- `rules/flsa.owes` and `rules/cfr541.owes`: exceptions to exceptions, from the statute and the
  regulations.
- `rules/fit.owes`: long tables and exact arithmetic.
- `rules/seattle-pay.owes`: guarding against silence with `unencoded`.
- `cases/`: nearly 480 cases, many of them written by an agent that had not seen the rules.
