# Bracton: an overview

A first draft of the system in [who-owes-whom.md](../who-owes-whom.md): records of what happened and
rules that apply go in; what each party owes, with the proof of it, comes out. The language is
Bracton, and its files end in `.brac`. It is named for Henry de Bracton, who set out the laws of
England as rules, from a notebook of cases, around 1235.

Rust, stable; nothing else. `cargo install --path .` gives the `bracton` command; in this repository,
`cargo run --release --` in place of `bracton` does the same without installing it. The commands
are run from the root of the repository. The language is taught step by step in the
[primer](../primer.md).

```sh
bracton explain   examples/ana/ledger.brac       # the document's example, with its proof
bracton ask       examples/ana/unanswered.brac   # stops, and says what turns on the answer
bracton reconcile examples/ana/acme.brac examples/ana/ana.brac   # where two ledgers part
bracton state     examples/ana/november.brac --as-of 2026-12-01   # owed, paid, outstanding
bracton audit     examples/ana/november.brac --about irs   # recheck the proofs
bracton cases     cases                          # settled cases
cargo test --release                             # tests
cargo test --release --test withholding          # every published withholding amount
bracton state     examples/ana/oregon.brac       # the same November, with Oregon's share
bracton ask       examples/seattle/ledger.brac   # Seattle's taxes, and what they turn on
cargo test --release --test oregon               # Oregon's tables
bracton state     examples/points/ledger.brac    # coffee paid for in part with points
bracton serve     examples/ana/unanswered.brac   # the same, in the browser: ask, answer, record
bracton lsp                                      # a language server, for editors
```

## The language

```bracton
rule 207(a)(1) "hours over 40 in a workweek at one and one-half times the regular rate"
    premium(E, W, Week) = max($0, cents((H - 40) / 2 * R + Straight) - Credit)
    when
        employs(E, W)
        hours(E, W, Week) = H
        H > 40
        regular_rate(E, W, Week) = R
        uncovered_pay(E, W, Week) = Straight
        overtime_credit(E, W, Week) = Credit

rule 213(a)(1) "not one employed in a bona fide executive, administrative or professional capacity"
    disapplies 207(a)(1) for premium(E, W, Week)
    when
        employs(E, W)
        hours(E, W, Week) = _
        capacity_1(Capacity)
        eligible(E, W, Week, Capacity)
        judged exempt_capacity(E, W, Capacity)
```

| What legal text carries | Here |
|---|---|
| Exceptions, and exceptions to those | `disapplies` takes a rule out, and its own exceptions bring it back; `overrides` replaces its result, and whatever that would have replaced |
| Definitions other rules lean on | Any conclusion can be a premise; `term` leaves a word for a contract to fill in |
| Dates in force | `from DATE until DATE at WHEN` |
| Who may create an obligation | A contract can speak only of its parties, and only once they have all signed |
| Who may change one | A contract can set aside a public rule only if that rule is `waivable` |
| Who may release one | `may_release`, an ordinary conclusion that other rules can take away |
| Published schedules | `table`: one rule for each row |
| Law nobody has encoded yet | `= unencoded`: an open issue, not zero |
| Words that cannot be computed | `judgment`: who answers, who may challenge, who settles it |
| Things that cannot all be so | `contradiction`, and `exclusive` for kinds of which nothing is two: each premise is left undecided, and all that rests on it |
| Facts | `fact`: who is competent to attest it. Anyone else's word is ignored, with a warning |
| A fact that stands in for law not encoded yet | `defined in 1222(6)` under the fact: where the law that would work it out is |
| Records by the hundred | `events NAME from "file.csv"`: an event for each row of a CSV file whose columns the fact's declaration names and types |

A conclusion holds, does not hold, or is **undecided**: it turns on a judgment nobody has made, a
fact the parties dispute, rules that conflict with neither prevailing, or law not yet encoded, such
as the tax tables for another year, a kind of payment no rule lists, or a place of work nobody
recorded. The engine does not
guess. It carries the open issue to what depends on it, and drops it where it cannot matter.

Arithmetic is exact, and amounts carry their units. A `unit` is declared, with the decimal
places of its least part and, if it has one, the sign written before it:

```bracton
unit EUR "Euro" minor 2 written €
unit cafe_points "Corner Café points" minor 0
unit hour "an hour of work"
```

`$` is the US dollar, built in; `rules/currencies.brac` declares the rest of ISO 4217. Amounts are
written `€1,470.50`, `800 JPY` or `500 cafe_points`. Units multiply and divide: `$30 / 1 hour * 46
hour` is `$1,380.00`. Adding dollars to yen, or dollars times dollars, is an error, which leaves
what rests on it undecided. Nothing converts one unit into another except a rule: an exchange rate
is a fact someone attests or a table someone publishes, and the proof says which.

A payment discharges an obligation only in the unit owed, unless the creditor `accepts` another,
at a rate, and may: `settlement/power-to-accept` is an ordinary conclusion that other rules take
away. The Fair Labor Standards Act takes it away for wages (29 CFR 531.27, 531.34): scrip does not
pay them.

Names are any Unicode identifier. In a rule a bare name is a variable and `:name` a symbol; in a
ledger, where nothing is a variable, a bare name is a symbol. Case means nothing. A variable
written only once is refused, names that mix scripts or look like other names are warned of, and
characters that reorder displayed text are refused.

For a fact, an unstated key is open. A rule that needs it, even through `not`,
can be undecided. A declaration may supply a value (`otherwise no`, `otherwise 12`)
or mark a register as complete (`otherwise absent`). A negative attestation such as
`event not exempt(ana) on 2026-01-02 attested by ana` records who answered and when.
For a boolean it means `exempt(ana) = no`. For a valued fact it denies an entry.
An open argument such as `item(ana, _)` in a negative event closes the list while
keeping its stated members. Proofs distinguish these answers from defaults.

When migrating an existing rule, check what the omission means. Put a negative
answer that belongs to one case in that case’s ledger. Put a presumption that
applies to all cases in the declaration. Use `otherwise absent` only if the
record itself is taken as complete. The interview can collect entries for such
a record. A ground value default is used immediately and can be overridden by
stating a fact on its declaration.

A table may say where its law stops (`otherwise unencoded`: no row is a gap, not silence), give a
default for unmatched rows (`otherwise $0`), have
rows for any value of an argument (`row 2026 _ 2.25`), and put a column of choices in its pattern
line (`share(one of (1, 2, 3), from Year) = Share`) so each row fills one value cell per choice. A
column may hold ranges (`rate(from Day) = R`, `row ..2024-06-30 0.2%`), and a column of dates may
be read for a month, a quarter or a year: where the rate changes within it, that is a gap that
names the day. A fact, term, or table may say what it is when nothing says otherwise (`otherwise 12`,
`otherwise $0`, or `otherwise yes` on a yes/no or presence-only predicate), applying to rule lookups,
top-level goals, `expect`, and terms whose concluding rules are all taken out by `disapplies` (or
`disapplies all for ...`). Premises and expressions take `sum`, `min`, `max`,
`count` and `latest … by` of what matches — or `sum`/`min`/`max`/`count of (e1, e2, ...)` over an
explicit list of optional expressions, skipping any that have no value — and
`marginal of rate(Over) by Over at X` applies each
rate to its slice of `X`, as tax brackets do. A judgment may be answered with an amount, not only yes
or no: "the fair value of board and lodging". A term declared `over` an argument may rest on itself
at earlier values of it, as a balance does from year to year. Months and quarters are values
(`2026-11`, `2026-Q3`), with functions for the dates they start and end.

Declarations may say what each argument is:

```bracton
fact hours(Employer: party, Worker: party, Week: date) = H: number
fact w4(Employer: party, Worker: party, From: date) = Status: one of (:single, :joint, :head)
term rate(Shop: party, Courier: party) = Price: USD
```

The types are `party`, `symbol`, `date`, `number`, `text`, `yes_or_no`, `amount` (in any unit), a
unit or rate (`USD`, `USD/hour`), and `one of (...)`. An argument that names who may attest or
answer is a party without saying so. Every value written down is checked when the files are read,
and every value a rule gives a term when it is derived. Every fact and judgment in `rules/` is
typed, but for the periods of `paid`, `released` and `owes`, which may be anything.

What is asked of a person can say, in words, what each part means, and how to ask for it:

```bracton
types Source: symbol "who paid it: an employer, a bank, a tenant, a fund; any name that tells it apart",
    Kind: one of (:compensation "compensation for services (wages, salary, fees, ...)", :interest, ...)

fact income_item(Taxpayer, Year, Kind, Source) = Amount "an item of income the taxpayer received ..."
    asks each "In {Year}, what income did {Taxpayer} receive? Each item: its kind, who paid it, and how much."
    attested by Taxpayer
```

Words in quotes after a choice say what it means, and after an argument's type what the argument
is; neither changes what the type admits. `asks` is the question, with each `{Argument}` filled in
from what is known, a choice as what it means, and `{Argument's}` as whose (your, for you); the
gloss stays the rules' own description. Where answering none means something, `or` says what:
`asks "When did {Taxpayer's} {Year} taxable year end?" or "December 31, {Year}"`, and the interview
offers it as the answer. A stub may say `asks "..."` after its gloss.

`asks each` makes a fact a list, asked for once: each argument that is one of a list of values (the
kind of income) is left for the answer to choose, however many of its values the rules read, and the
items are asked for one after another until there are no more. Section 61(a)'s rules read
`income_item` once for each kind; without `each`, that is thirteen questions, one for each kind, and
with it, one question, the kind chosen with each item. What the rules read is unchanged. A fact that
asks each needs an argument that is one of a list.

## Links to the law

A rule cites a place in a document, and nothing about where the document is published: what a
document is, how its places are written, its editions and where each publishes a place are written
once, in `documents/` (twelve so far: the Code's titles 26 and 29, their regulations, public laws as
the Code's notes set them out, Publication 15-T, the RCW and WAC, Oregon's statutes, and Seattle's
code, rules and Director's Rules). Each rules file says which documents its labels are places in,
and the place it is about: `document RCW 82.04`, or `document SMC 14.22` and `document SHRR`. So
`207(a)(1)` goes to the U.S. Code at Cornell's LII, `778.113(b)` to the eCFR, `14.22.035.A` to the
Seattle ordinance as passed (the Municipal Code itself is published only where sections have no
stable address), `PL114-113 205(c)` to the notes of the section the file is about at govinfo. A
rule whose label says too little has a `source` of its own, a place in a document such as `source
USC26@2018 45E(b)(1)` or `source RCW@2023 84.36.381(5)(a)` for law as it stood. Every rule in
`rules/` is linked, but for `settlement`, which is common sense. `explain --links` prints them, and `cargo run --release -p
tools --bin urls -- rules` prints every rule's and cite's address, to compare before and after a
change to the documents.

A rule can go further and quote the words it encodes: `cites "6.2 percent of the wages"`, or
`cites 3102(f)(1) "in excess of $200,000"` for words in another place, `cites USC26 166 "bad
debts"` for words in another document, `cites USC26@2014 45P(b)(3)(A)` in another edition. A
table's row can end with `cites 3121(a)(2)(B)`. The address of a cite opens the published page at
those words. So far `rules/fica.brac`, `rules/fit.brac`, `rules/title26/` and `rules/wa/` cite.
A fact, term, stub, judgment, or choice in `one of (...)` cites as well, naming the place
(`cites USC26 2053(a)(4)`), and a fact `defined in` law not encoded yet names its places the same
way: `defined in 101(d), CFR26 1.101-4`. Washington's rules cite the sections of the Internal Revenue
Code their words rest on, 44 of them, as `cites USC26 166` beside `cites 82.04.4284(1) "bad debts,
as that term is used in 26 U.S.C. Sec. 166"`. A gloss says what a thing is, and its `cites` lines
say where: the 680 citations that ended glosses in parentheses are 880 `cites` lines now, a list of
siblings or a range written a place at a time, and `bracton check` lists a gloss that still ends
with one.

`documents/USC26/2024/` and `documents/RCW/2026/` keep the text of each section the rules cite,
a paragraph at a time, each with the subdivision it is in: written from the printed code by
`cargo run --release -p site-build -- --index`, and compared with it by `--index --check`.
Sections the printed chapters do not hold, such as those Washington's rules and the facts'
`defined in` lines name, are read from govinfo's page for the section; and the notes under a
section whose public laws the rules cite are kept, each with the laws it names. `bracton check
rules` sets every cite beside that text: of 5,260 (rules', declarations' and `defined in`), 5,086
are found where they cite, the 355 of public laws among them, 7 elsewhere in the section, 146 not
in the text kept (most quote tables it does not keep), and 21 cite what no text is kept of (other
editions, WAC, CFR, Seattle, and sections named without words). It fails only on a subdivision or
a note the text does not have, or on words quoted from a section it does not keep; none does. It found two things: section 25C(f)(3) still points at 48(a)(4)(C), which the
Inflation Reduction Act struck, so the fact it defines is now `defined in USC26@2014 48(a)(4)(C)`;
and seven files' public laws are set out under section 38 or 62, not their own, which they now say
with `document PL 38` (the site read this from `encoded.json` before). In an editor, a cite shows
the text on hover.

## Title 26, from the start

`rules/title26/` encodes the Internal Revenue Code in the order it is printed, a few pages at a
time, with every rule citing the words it encodes. `site/builder` checks each cite against the
printed page (`cargo run --release -p site-build -- --check FILE` checks one file). So far, of the 2024 edition:
parts I to III of the income tax and much of part IV, the credits (pages 24 to 323, with the
sections listed at the end of this part still to do); and, ahead of the order, sections 61 to 63,
which define the gross income and adjusted gross income the credits are measured by and the taxable
income section 1 taxes (pages 443 to 457); of part II, sections 85 and 86, what gross income includes
of unemployment compensation and social security benefits (pages 507 to 512); and the start of part III, sections 101 to 111, the first of what section 61 takes out of gross income (pages 516 to 561).

| | |
|---|---|
| `sec1.brac`, `sec1_notes.brac` | Section 1: the rate tables, their inflation adjustment, a child's unearned income, capital gains, 2018 to 2025; and the provisions printed as notes under it. |
| `sec2.brac`, `sec3.brac` | Surviving spouse, head of household, nonresident aliens; the Secretary's tax tables. |
| `sec11.brac`, `sec15.brac` | The tax on corporations (21 percent, and the graduated rates of 1993 to 2017); a fiscal year that takes in a change of rate. |
| `sec21.brac` to `sec26.brac` | Subpart A, the nonrefundable personal credits: dependent care, the elderly and disabled, adoption, the child tax credit, mortgage credit certificates, education, the saver's credit, energy home improvements, residential clean energy, used clean vehicles; and section 26's limit on them all, the regular tax liability taking in the increases in tax of sections 30D(g)(10), 36B(f)(2) and 111(b)(1) and leaving out those (b)(2) lists. |
| `sec27.brac`, `sec30C.brac`, `sec30D.brac` | Subpart B: foreign taxes, refueling property, clean vehicles. |
| `sec31.brac` to `sec36B.brac` | Subpart C, the refundable credits: withholding (from the payroll rules of `rules/fit.brac`), the earned income credit, tax withheld at source, fuel, the health coverage tax credit, the first-time homebuyer credit, the premium tax credit. |
| `sec38.brac`, `sec39.brac` | Subpart D: the general business credit and its limit, and the carrying of unused credit back a year and forward twenty, kept year by year. |
| `sec40.brac` to `sec45AA.brac` | The business credits of sections 40, 40A, 40B, 41, 43, 45 (for electricity), 44, 45A, 45B, 45C, 45D, 45E, 45F, 45G, 45H, 45I, 45J, 45L, 45N, 45O, 45P, 45Q, 45R, 45S, 45T, 45U, 45V, 45W, 45X, 45Y, 45Z and 45AA. |
| `sec61.brac` | Section 61: gross income, as the items the taxpayer received, each of the kinds (a) names or of any other, less what the rest of the subtitle excludes of it (sections 101 to 111 as they work it out, any other section as stated) and what sections 911, 931 and 933 exclude; the gross income derived from a business, as its receipts less the cost of goods sold; gains from dealings in property, as what was realized over the basis; what part II includes by a computation of its own, section by section (sections 85 and 86 as they work it out, any other section as stated), any section 106(e)(3) recapture, and any section 108(i) deferred inclusion; and alimony, which the paragraph struck out in 2017 named, under an instrument executed before 2019 and not modified to take up the repeal. |
| `sec85.brac` | Section 85: unemployment compensation, from 1987, all of it; in 2020, but for up to $10,200 for each spouse where adjusted gross income, with all of it and after section 86, is under $150,000; in 2009, from the notes, but for up to $2,400 for each. |
| `sec86.brac` | Section 86: the part of social security and tier 1 railroad retirement benefits gross income includes, from 1987: the benefits less those repaid; modified adjusted gross income, without this section, section 85(c), the exclusions of sections 135, 137, 911, 931 and 933 and the deduction of section 221, with interest exempt from tax; half of the excess over the base amount, or from 1994 over the adjusted base amount 85 percent of it, up to half or 85 percent of the benefits; the base amounts of a joint return and of one married, filing separately and not apart all year. Left open: a lump sum the taxpayer elects (e) to limit, and the base amount where section 7703(b) may treat the taxpayer as not married. |
| `sec101.brac` | Section 101: what is paid under a life insurance contract by reason of the insured's death, less the interest (c) includes, or prorated where the insurer holds it to pay later (d); the limits after a transfer for value, with its exceptions and the reportable policy sale of 2018 on, and on an employer-owned contract issued after August 17, 2006, with the notice and consent and the insured's heirs; a flexible premium contract of before 1985; accelerated death benefits to an insured who is terminally or chronically ill, and a sale to a viatical settlement provider, but not where the insurable interest is by reason of business; a public safety officer's survivor annuity; an employer's death benefits on account of a terrorist victim or an astronaut. |
| `sec102.brac` | Section 102: the value of property acquired by gift, bequest, devise or inheritance; not the income from it, a gift of income from property (and what is paid at intervals out of income, or included under subchapter J), or, from 1987, what an employer transfers to an employee. |
| `sec103.brac` | Section 103: interest on an obligation of a State, the District of Columbia, a possession or a political subdivision of one, issued after August 15, 1986; not on a private activity bond that is not a qualified bond, an arbitrage bond, or one that fails section 149, which the taxpayer or the Secretary states. |
| `sec104.brac` | Section 104: compensation for personal injuries or sickness, less amounts attributable to prior-year section 213 medical deductions: workmen's compensation; compensatory damages for personal physical injuries or physical sickness (from 1997, with emotional distress limited to medical care under 213(d)(1)(A) or (B), and wrongful death punitive damages under pre-September 13, 1995 State law until ceased); accident or health insurance (and, from 1997, arrangements having that effect), less employer-funded, employer-paid and deductible self-employed plan portions; active-service disability pensions and Foreign Service disability annuities, subject from 1976 to subsection (b)'s grandfathering, combat-related injury and VA disability compensation floor; disability income from a terroristic or military action; and public safety officer line-of-duty death benefits. |
| `sec105.brac` | Section 105: employer-funded and employer-paid amounts received by an employee (excluding self-employed individuals from 1963) through accident or health insurance, an employer accident or health plan, or a State or District of Columbia sickness and disability fund: medical care reimbursements for the taxpayer, spouse, dependent, 152(e) child (from 1985) or child under age 27 (after March 30, 2010), applying section 106(f) and (g), less prior-year section 213 deductions and less subsection (h)'s excess reimbursements for highly compensated individuals under a discriminatory self-insured medical reimbursement plan (from 1980, testing the 70-percent and 70/80-percent eligibility rules after (3)(B) exclusions and computing (h)(7)(A) discriminatory benefits and the (h)(7)(B) coverage fraction); permanent loss or disfigurement payments unrelated to absence from work; Railroad Unemployment Insurance Act sick pay (from 1984, excluded only for on-the-job injury); and subsection (j)'s preservation of subsection (b) for qualified taxpayers under governmental medical trusts. |
| `sec106.brac` | Section 106: employer-provided coverage of an employee under an accident or health plan; employer contributions to an Archer MSA up to the section 220(b)(1) limit (from 1997) and to a health savings account up to the section 223(b) limit (from 2004), with return-reporting totals; inclusion of qualified long-term care coverage provided through a flexible spending arrangement (defined by the 500-percent reimbursement-to-value test) or similar arrangement for contracts issued after 1996; qualified HSA distributions from health FSAs and HRAs (December 20, 2006 through 2011) with testing-period recapture into gross income and 10-percent additional tax (subject to death and disability exceptions); menstrual care products as medical care after 2019 (replacing former (f)'s 2011–2019 disallowance of non-prescribed drugs other than insulin); and QSEHRA disallowance for months without minimum essential coverage from 2017. |
| `sec107.brac` | Section 107: in the case of a minister of the gospel, the rental value of a home furnished as part of compensation, or a rental allowance paid as part of compensation up to the amount used to rent or provide a home and — from 2002, and for pre-2002 years where the taxpayer filed after April 16, 2002 or limited the exclusion on an earlier return (Pub. L. 107-181, section 2(b)) — not exceeding the fair rental value of the home (including furnishings and appurtenances such as a garage) plus the cost of utilities. |
| `sec108.brac` | Section 108: income from discharge of indebtedness, after 1980: title 11 bankruptcy, insolvency (up to liabilities over asset FMV), qualified farm indebtedness (after April 9, 1986, with 3-year 50-percent farming gross receipts test and post-insolvency adjusted-attribute plus qualified-property limit), qualified real property business indebtedness of a non-C-corporation (after 1992, with per-debt net-FMV and overall depreciable-real-basis limits and refinancing cap), and qualified principal residence indebtedness (2007–2025 or pre-2026 written arrangement, with $750,000/$375,000 cap after 2020 and $2,000,000/$1,000,000 cap before 2021, (h)(4) non-QPRI ordering, and residence basis reduction), in the priority order of (a)(2); the 7-step tax attribute reduction waterfall of (b) (and optional (b)(5) depreciable basis reduction first, at 33-1/3 cents per dollar for credits from 1987 and 50 cents in 1982–1986, including S corporation 1366(d)(1) losses under (d)(7)(B) and estate-level reduction under (d)(8)); entity rules for partnerships and S corporations; lost deductions ((e)(2)), solvent purchase-money price adjustments ((e)(5)), and COD/recapture computations under (e)(3), (6), (7), (8) and (10); student loans ((f)(1)–(3)), NHSC and State health care loan repayment programs ((f)(4)), and 2021–2025 postsecondary/private student loan discharges ((f)(5)); Pub. L. 107-134 Sept. 11 and anthrax death discharges; and 2009–2010 business debt reacquisition deferral, 2014–2018 ratable inclusion, acceleration, and OID deferral under (i). |
| `sec109.brac` | Section 109: income (other than rent) derived by a lessor of real property on the termination of a lease, representing the value of the property attributable to buildings erected or other improvements made by the lessee. |
| `sec110.brac` | Section 110: qualified lessee construction allowances received in cash or as a rent reduction under a short-term lease (15 years or less) of retail space entered into after August 5, 1997, up to the amount expended to construct or improve qualified long-term real property that reverts to the lessor at lease termination, together with consistent treatment as nonresidential real property of the lessor ((b)) and information reporting obligations ((d)). |
| `sec111.brac` | Section 111: recovery of tax benefit items after December 31, 1983, in taxable years ending after that date: exclusion from gross income of recovered prior-year deductions to the extent they did not reduce chapter 1 tax ((a)); increase in chapter 1 tax (taken into section 26 regular tax liability) for downward price or similar adjustments to prior-year credits other than the section 46 investment tax credit and foreign tax credit, less any non-tax-benefit portion ((b)); treatment of unexpired carryover increases as reducing tax ((c)); and special rules for the accumulated earnings tax (section 531) and personal holding company tax (section 541) ((d)). |
| `sec62.brac` | Section 62: adjusted gross income, from 1987, as gross income less the deductions (a) lists, each as the section that allows it does (that of paragraph (17), section 221's, kept apart from the others, which section 221 figures it on), and the paragraphs struck out since, from the notes, in the years they applied (alimony under an instrument executed before 2019, tuition to 2020, charitable gifts in 2020); a qualified performing artist, from what each employer paid; a reimbursement arrangement, as (c) limits one; an eligible educator, and the limit (d)(3) adjusts for inflation; attorney fees on claims of unlawful discrimination and whistleblower awards, up to what they bring into gross income; and adjusted gross income with what sections 911, 931 and 933 exclude added back. |
| `sec63.brac` | Section 63: taxable income, for an individual who itemizes or does not, and for corporations, estates and trusts; the standard deduction of 2018 to 2024, with the limit for a dependent and the additional amounts for the aged and the blind, adjusted for inflation where the price indexes are on record; the election to itemize. |
| `sec162.brac` | Section 162(a), as far as section 62 reads it: an educator's expenses for the classroom and for professional development, paid or incurred in the year, as the ordinary and necessary expenses of the work (62(a)(2)(D)); and jury pay an employee remits to the employer in exchange for pay for the time on the jury (62(a)(13)), which former section 220 allowed from 1987 to 1990 where the employer required it. |
| `sec199A.brac` | Section 199A: the deduction for qualified business income, for an individual from 2018 to 2025. Qualified business income from each trade or business's items, less the kinds the section leaves out; a net loss carried to the next year; which trades or businesses are qualified, a specified service one only under the threshold amount plus $50,000 ($100,000 on a joint return), and then in part; the limit by W-2 wages and qualified property, set aside under the threshold amount and phased in above it; the threshold amount, adjusted for inflation; qualified REIT dividends and publicly traded partnership income; a cooperative's patron, reduced as (b)(7) says and with the deduction its notice passes on; and the lesser of the combined amount and 20 percent of taxable income over net capital gain. |
| `sec217.brac` | Section 217: moving expenses, from 1994. Household goods and travel (including lodging, not meals), for the taxpayer and household members sharing both residences; the 50-mile distance test and the 39-week employee or 78-week self-employed time test, with the exceptions for death, disability, involuntary separation or employer transfer, early election and recapture; active-duty Armed Forces permanent-change-of-station moves (free of the distance, time and 2018–2025 suspension rules, less tax-free reimbursements, and taking in separate family moves); foreign storage; retirees and survivors returning from abroad; and the 2018–2025 suspension. |
| `sec221.brac` | Section 221: interest on education loans, from 2002. The interest paid in the year on each qualified education loan, but for one owed to a related person or under a qualified employer plan, less what another provision allows a deduction for or section 127 excludes as paid by an employer, and less the distributions of section 529(c)(9); no more than $2,500; reduced in the ratio of modified adjusted gross income (without this section, section 85(c) and the exclusions of sections 911, 931 and 933, after section 86) over $50,000 ($100,000 on a joint return) to $15,000 ($30,000), those amounts adjusted for inflation from 2018 where the price indexes are on record; none to one claimed as another's dependent, or to one married who does not file jointly. Left open: 1998 to 2001, under the 60-month limit; the amounts of 2003 to 2017; a performing artist on the return; and one section 7703(b) may treat as not married. |
| `sec152.brac` | Section 152, and 151(c) and (d): who is a dependent of whom. A qualifying child, from the relationship, the nights the child shared the taxpayer's home, age, self-support and a joint return, with the tie-breakers of (c)(4) where two or more may claim the child and the release of (e) to a noncustodial parent; a qualifying relative, from the relationship or a household shared all year, the support provided or a multiple support agreement, and gross income under the exemption amount; the exceptions of (b); and whom the taxpayer is entitled to a deduction for, and whether it is allowable to another taxpayer. |
| `sec408p.brac` | Section 408(p)(2)(C)(i): an eligible employer, which sections 45E and 45T ask: no more than 100 employees with $5,000 of compensation the year before, and, for one that maintained a simple retirement account plan, the two years after the last it was one, unless an acquisition or the like ended it. |
| `sec6413.brac` | Section 6413(c)(1): the special refund of social security tax to an employee whom more than one employer paid, in all, more than the contribution and benefit base; from the payroll `rules/fica.brac` works out and the Forms W-2 of employers outside the ledger. Section 31 credits it, and section 24 takes it out of the taxes it counts. |
| `sec441.brac` | Sections 441 and 443(a): the taxable year, as the calendar year or the fiscal year the books are kept on, or a short period where the taxpayer came into existence, died or ceased to be, or changed its accounting period with approval; its first and last days, and whether it covers less than 12 months. |
| `sec7703.brac` | Section 7703: who is married, at the close of the year or a spouse's death, and not legally separated; and who, married but living apart with a child, is treated as not married. |
| `sec7701.brac` | Section 7701(a)(1): a person is an individual, a trust, an estate or a corporation, and not two of them. A ledger that says a taxpayer is two leaves both undecided, and its tax. |
| `sec7701b.brac` | Section 7701(b): who is a resident alien and who a nonresident alien, for a calendar year. A lawful permanent resident, from the days the status was accorded and ended; the substantial presence test, from the days present each year, less those as an exempt individual (a diplomat, a teacher or trainee, a student, within the limits of (b)(5)(E) on the years before) or as a commuter, in transit, as crew or kept by illness; the exception for a closer connection to a foreign country; the first-year election, from the runs of days present; and the first and last years of residency, in which one is a nonresident alien for part of the year. |
| `reg301_7701_4.brac` | What a trust is (Treas. Reg. 301.7701-4, which the Code relies on but does not set out): an ordinary, investment, liquidating or environmental remediation trust, from what the trust instrument shows and judgments of its purpose. |
| `elsewhere.brac` | Words several sections share that sections not yet encoded define (the GDP and GNP price deflators, the reference prices of oil and electricity), the terms `credit` and `business_credit` each credit concludes, the inflation adjustment factors of sections 43 and 45 from any base year, and who is a student (section 152(f)(2)); and two records several sections read: the amounts excluded under sections 911, 931 and 933, and the spouses a joint return names. |

Each file's header says what it decides (which years, for whom), what it reads into the text, what
it leaves an open issue, and what it does not encode.

A fact should be something a record shows: a spec sheet, a lab report, a payroll, a certificate.
Where the statute classifies by measures, the rules do the classifying (section 45X's components and
critical minerals, from area, purity, energy density, capacity, voltage and phase). Where it turns
on judgment ("substantially all", "technological in nature"), it is a `judgment` the taxpayer
answers and the Secretary may challenge, and what rests on it stays undecided until it is answered
(sections 41 and 45A). A certification or determination is attested by whoever makes it, not by the
taxpayer. Kinds that exclude each other are declared `exclusive` (section 7701(a)(1)): a taxpayer
said to be both an individual and a corporation is neither, until the record is put right, and the
interview does not ask an individual whether it is also a trust. A word whose law is not encoded yet,
such as what sections 112 to 140 exclude from gross income, what a section of part II other than 85 and 86 includes, or a deduction section 62 lists that another section
allows (section 219's, for retirement savings), is a `stub`, not a fact: a ledger or case assumes its
value, every proof that rests on it says so, and the site draws it as an error. A fact that the law
works out, but that is taken as stated until that law is encoded (a net short-term capital loss, which
section 1222(6) defines), says where that law is: `defined in 1222(6)`. An age is worked out from the day of birth
(`born`), a short taxable year or one that includes a date from the year's first and last days, a
modified adjusted gross income from adjusted gross income and the amounts sections 911, 931 and 933
exclude, a small business (sections 41, 45E, 45H) from its receipts, employees and refinery runs,
and a small facility or light vehicle (45, 45Y, 45W) from its output or weight rating. Where a
section asks whether something "meets the requirements" of a provision that can be worked out, the
rules work it out: the age requirements of section 152(c)(3) that 1(g) asks of a child, from the day
of birth and the months of full-time study that make a student (152(f)(2), which 25B asks too); a
new clean vehicle (30D(d)), and the requirements of it that 25E asks of a used one, from the
vehicle's wheels, weight rating, battery and maker, and the seller's report; and an eligible
employer for paid family leave (45S(c)), from the weeks, hours and rate its written policy provides.
Older files still take more as stated than this; each header says what. Most dollar amounts after 2017 are increased
by the cost-of-living adjustment of section 1(f)(3), so a year is decided where the price indexes
are on record. `cases/title26/price_indexes.brac` records them as the Bureau of Labor Statistics
published them: the chained index on each day 1(f)(6)(A) takes it as of, the day the initial August
value is published, revisions included. From it `cases/title26/rev-proc-2023-34.brac` reproduces the
2024 brackets, standard deduction, saver's credit and earned income credit amounts of Rev. Proc.
2023-34; with the values as since revised, the single filer's 10 percent bracket would end at
$11,575 and not $11,600. The tests reproduce other years' IRS figures (Rev. Proc. 2018-57 for
section 1, Rev. Proc. 2021-45 for section 32) from index numbers chosen to give them. Section 3's
Tax Table for 2024 is `cases/title26/tax_tables.brac`, read from the IRS's PDF.

`cases/title26/directfile/` holds all 161 test scenarios of IRS Direct File, translated by
`tools/directfile/`, with what Direct File's own fact graph works out for them expected: gross
income, adjusted gross income, the standard deduction, taxable income, the tax, what sections 85
and 86 include of unemployment compensation and social security benefits (Direct File rounds the
part of the benefits to whole dollars, and the section does not: what rests on it is expected to
within $0.50), the filing status, the earned income credit, and who in the household is a qualifying child and a dependent (section
152 works it out from the relationships, ages, abodes and support stated). 156 agree; the five that
do not are filers Direct File treats as another's dependent on their word alone, which section 152
cannot find from what Direct File asks (`tests/directfile.rs`). Where Direct File follows the Service's
reading of the law, the Service's reading is encoded: an age is reckoned as the Service reckons it
where it says so (sec1.brac's `age_as_reckoned`); section 32's credit comes from the table of 32(f)
(`cases/title26/eic_tables.brac`, from the same PDF as the Tax Table, by `tools/i1040tt.rs`); and
the filing status is the one the return claims among those that apply (`files_as_single` in
sec2.brac, `files_as_married_separately` in sec7703.brac).

Not yet encoded in part IV:
sections 30B, 37 (a cross reference), 42, 45K, and the refined and Indian coal of 45(e)(8). Credits that rest on price
indexes or reference prices the Secretary publishes (sections 43, 45, 45I, 45J, 45Q, 45U, 45V, 45Y, 45Z) are decided
where those are on record (`elsewhere.brac`).

The site (<https://bractonlang.org>) opens on this repository's README, and lays the edition
under `irs/`: every page of Title 26 with the Bracton beside it. A cite of what the page prints
lights the words or the paragraph it names, and lays its block beside them, a declaration's as a
rule's; a cite of another document or edition, or of a section the edition does not print, opens
the published page in a new tab. `site/builder` writes both into
`site/build`, the README read from its Markdown at each build; a link from before the edition moved
(`#example/...`, `#trace/...`, a page or a line) is passed on to it. The edition works out any term
the rules conclude, the tax section 1 imposes or any other, by asking.
`src/interview.rs` walks down the rules from the goal, as `tax_imposed(you, 2024)`, and asks for each
fact a rule still needs and the person it is about would attest, leaving an argument the rules do not
settle (which household, which child) to the answer; a premise known to fail ends its rule, so only
live rules ask. Each answer lets the walk go further, until nothing is left to ask and the goal is
decided as far as the rules are written. What a rule takes every one of, as `sum of` does, is asked
for again with the answers so far, until the person says there is no more: wages from one employer
are not all of the wages. Only what is counted is asked for again; a rule that needs one household
asks for one. Each question is worded as its `asks` says, with the gloss beside it; a name is typed
as the person likes (`Acme Corp.` is `acme_corp`), and those given already are offered again.
`src/form.rs` keeps the answers as a ledger, and the interpreter runs in the page compiled to
WebAssembly (`site/engine/`, loaded by `site/engine.js` as the page opens, a bar over the plane
showing how much of it has come), on the same rules, which the build packs into
`engine.json`, with what the year's tax rests on that was published: the price indexes the year's
adjustments read (only those, so the interpreter does not work out every other year's too) and the
2024 Tax Table, added to the ledger it loads but not to the one it shows. Direct File's scenarios are examples: `tools/directfile/presets.rs` writes
each case's answers, works the tax out with whatever else is asked left blank (none of it is needed:
the tax could come to something without each), and keeps the scenario where the tax comes out as
Direct File's (`site/presets.json`).

A term is worked out from where it is written, by filling it in: a tap on a parameter of a term's
declaration, or of the conclusion of a rule, opens a field over it, the line written again as slots
(`age_at_close([Person], [Year])`); with the last filled in, the term is a goal of the ledger chosen,
beside any others, worked out on the same answers, or, with none chosen, of a new ledger. A
term's declaration is filled in with each goal and what it comes to, `age_at_close([brandon],
[2024]) = [42]` (`?` while something is still asked), and an ✕ takes a goal out, beside another. A
slot left empty, `?`, is for the answers to name. And each rule on the way is written out with what
its variables are bound to, as far as the walk has come: `born([brandon]) = [1982-08-27]`, `[42] =
year([2024-12-31]) - year([1982-08-27])`; `form::ask` gives them as `bound`, from each application
of a rule the goal rests on and from where the walk stopped in it to ask. A ledger is laid on
the plane, in a column to the right of the pages, level with the goal: a sheet that keeps the
answers given toward it, as the ledger they make, in Bracton, and says what the goal comes to, or that
it is incomplete while something is still to be asked. The ledger chosen (a click on it, which
does not move the plane; a second click puts it away, as Escape does) is the one whose way the plane
shows: the goal starred, each rule on the way down from it tinted, and each fact it asks marked.
Each block on the way has a dot on its right where it rests on others, and one on its left where
others rest on it (a fact's mark, the goal's star, is its dot there). A click on a block selects it,
and only its threads are drawn, from the dot on the right of what rests on something to the dot on
the left of what it rests on: teal out to what it rests on, purple in from what rests on it (the
goal's, to its ledger too); a click anywhere else puts them away.
A click on a dot lists the blocks on that side, the block itself under them, and a click in the list
goes to one, selected. Facts are stated on their declarations. While a ledger is chosen, a
tap on a parameter of any fact's declaration (`Taxpayer`, `Year`) or on its value (`Amount`) opens a
field over it, the line written again as slots to fill in; Enter fills one and goes on to the next,
and with the last the fact is stated and in the ledger, whether anything asked for it or not (the
file that declares it is used, so that it counts), or `cancel` leaves it. A fact the goal still asks
for is marked: a solid mark where the goal needs it, since left blank the goal could come to nothing
however the rest is answered (a birthday, for an age), and a ring where it may be left blank (whether
the year is a fiscal one, which is taken to be the calendar year if not; or the individual, the
corporation, the estate and the trust tax is imposed on, since any one of them will do). Its line is
filled in already with what the rules know, `income_item([you], [2024], [interest], [Source]) =
[Amount]`, each of those to be changed, and its gloss and what it asks left
to be read under it. `yes` states one with nothing left open. `no`, `none` and
`no more` record negative answers. Where it asks for more and only
one argument is open, as the months of `full_time_student` are, each answer is written in that slot,
`[3] ✕ [4] ✕ [another Month]`, with how many are given beside `no more`; a Month may be answered by
its name, March or mar. The lines its rows take are made room for, the description and the blocks
under it moved down, as far as the sheet has room. The page stores all answers in
`facts`. For example, `{"pred":"item","args":["you",null],"negative":true}` closes
the list of your items. The downloaded ledger includes these answers.
A fact answered is ticked, its
declaration filled in with each answer in pills and an answer no as `not`, with `_` where it was
left open; a pill tapped asks it again, the field open on it and what was said kept in the rest, and
an ✕ takes it back. A tap on a mark brings its block into view. Each answer goes on to the next
question, and when none the goal needs is left the ledger says what the goal comes to, with what is
still open taken as blank (an age, once the birthday is given); a ledger chosen with nothing
left to ask is gone to. The only card is for what the interpreter says that is not a question. A
ledger's bin deletes it, and its answers, folded under the ledger, lead by their names to the
declaration of the fact each states, and are each taken back by an ✕. Ledgers are kept in the browser (`localStorage`), and
laid on the plane again on the next visit. *Show example ledger*, in the bar, lays one for the tax
for any of Direct File's scenarios, with all its answers: its address is `#example/` and the
scenario's name (`#form/` and the name, the address the questionnaire there once had, is taken for it). `form::ask` takes the goal as `"goal": {"pred": ..., "args": [...]}`,
uses the file that declares it if section 1 does not, gives each question its `chain`, and gives
the goal where it is written (`goal_at`: its declaration, or the rule that concludes it); an answer
about a fact the rules it loads do not declare has the file that declares it used as well. A ledger's address is
`#trace/` and its goal, `#trace/earned_income_32(you,2024)`: a link to it chooses the ledger kept
for that goal, or starts one, and a reload or Back comes back to it.

*Show TODO*, in the bar, tints on the sheets what is left to do: each stub, each rule whose law is
`unencoded`, and each fact `defined in` a place not encoded yet; on the whole title, each sheet with
one is red. The count beside it is of all three, and hovering on it says how many of each.

The bar across the top of the site searches the words of every page and the Bracton beside them
(`/` or Ctrl+F). The build reads the text of each page from the PDF into `t00.txt` and on, which the
page fetches the first time something is searched for (`site/find.js`). Pages with hits are tinted
on the plane while small; once one is near enough to read, pdf.js finds where on it each hit is
printed. Enter goes from one hit to the next, and a section number, `§ 32`, goes to its heading.

## The interface

`bracton serve LEDGER` serves a page on this machine, built from the declarations alone:
what is owed and the proof of it, as a tree, each rule linked to the text it encodes; the open questions, who must answer each and what
each answer would change; a form for each fact, its fields chosen by the types and its attesters by
who may attest it; and the ledger. What the forms record is appended to the ledger as ordinary
entries, and kept only if the program still loads without a new warning. It listens on 127.0.0.1
only, and every request must carry a token the page was given.

## What is where

| | |
|---|---|
| `src/lang.rs` | Syntax, parser, and what is refused before anything runs |
| `src/engine.rs` | Derivation |
| `src/proof.rs`, `src/check.rs` | Showing, checking and comparing proofs |
| `src/cli.rs`, `src/main.rs` | The views |
| `src/types.rs` | Types on declarations |
| `src/serve.rs`, `src/ui.html` | The interface in the browser |
| `src/lsp.rs` | The language server, for editors |
| `src/where_.rs` | A place in a file, and a message about it |
| `src/project.rs`, `src/fs.rs` | `bracton.toml`, and the files that names after `use` mean |
| `src/cite.rs` | the documents in `documents/`, how each writes its places, and where each edition publishes them, and each cite set beside the text kept of its place |
| `src/interview.rs`, `src/form.rs` | Working a term out by asking, and the answers as a ledger |
| `site/engine/`, `site/builder/` | The interpreter for the browser, and the build of the site |
| `editors/` | The VS Code extension and the TextMate grammar |
| `src/values.rs`, `src/num.rs`, `src/date.rs`, `src/names.rs` | Values and units; names and the Unicode data behind their warnings |
| `rules/` | Discharge; currencies; federal overtime; Washington's minimum wage, overtime, and paid leave and WA Cares premiums; the exemption's salary tests; Social Security and Medicare; federal and Oregon income tax withholding; deposit; Seattle's payroll expense, social housing and B&O taxes; Seattle's minimum wage, sick time, scheduling and app-work laws |
| `cases/` | Worked examples from 29 CFR part 778 and IRS Publication 15-T, Oregon's and Seattle's examples, IRS Direct File's scenarios, and the published tables and price indexes as CSV |
| `examples/points/` | A made-up rewards programme: points earned, spent at a cent each, lapsing after a year, oldest first |
| `tools/` | Copies published tables out of their PDFs; writes Seattle's examples and Direct File's scenarios as cases; writes `currencies.brac` and the Unicode tables from their publishers' files |

## Where the rules come from

| File | Source | Read in full? |
|---|---|---|
| `seattle_schedule` | Ordinances 125135 and 125499; SHRR 120 | The sections used. The adopted draft, checked against the signed scan for 14.22.035 to .050 |
| `seattle_sick_time` | Ordinance 125499; SHRR 70 | The sections used, 14.16.010 to .025 against the signed scan; the rest from the draft |
| `seattle_wage` | Ordinances 124490 and 124960; SHRR 90 | The sections used, from the signed scans. Rates are from announcements |
| `seattle_app_work` | Ordinance 126595; SHRR 240 | The sections used. Rates are from the City's memo and page |
| `seattle_pay`, `_payroll`, `_housing` | SMC 5.38 (Ordinances 126108, 126309), 5.37 (Initiative 137); Director's Rules 5-980, 5-981 | The ordinances. Rates from 2024 and the healthcare deduction after 2023 are the City's table: the legislation of November 2023 was not found |
| `seattle_bo` | SMC 5.45.050, 5.45.100.W, 5.55.040 (Ordinances 127259, 127267); RCW 82.32.045; Director's Rule 5-013 | The sections used |
| `fit` | 26 U.S.C. 3401, 3402 (2024 edition); 26 CFR 31.3402 (eCFR); IRS Publication 15-T (2026) | 3401(a) and 3402 in outline; the regulations on certificates, exemption and supplemental wages. The amounts are the publication's tables, which 3402(a)(1) leaves to the Secretary |
| `oregon` | ORS 316.162 to 316.197, 316.085; 150-206-436 (2026) | The sections used. The amounts are the Department's, as ORS 316.172 leaves them. Its administrative rules were not to be had |
| `flsa` | 29 U.S.C. 206, 207, 213 (2024 edition); 29 CFR part 778 (eCFR, 30 November 2026); 29 CFR 531.27, 531.34 (eCFR, 1 November 2026) | 207 to (n) and the sections of 778 used; 206 and 213 in the parts used. Long paragraphs of 778 were cut short. 531.27 and .34 in full; the facilities and tips of 3(m) are not encoded |
| `cfr541` | 29 CFR part 541 (the same date) | The general rules, and subpart G but for 541.603 and .606 |
| `fica` | 26 U.S.C. 3101, 3102, 3111, 3121 (2024 edition); 26 CFR 31.3121(a)(1)-1 | 3101, 3121(a) in the parts used, 3102, and 3111(a) and (b). The wage base is announced |
| `withholding` | 26 CFR 31.6302-1 (the same date) | (a) to (f). Not its examples. The 2026 holidays are from memory |
| `wa_wage` | RCW 49.46.020; WAC 296-126-021 (2 December 2026) | Both. Rates from 2021 are L&I's announcements |
| `wa_overtime` | RCW 49.46.130, 49.46.010(4)(c); WAC 296-128-510, -535, -540, -545 | The sections used, and 510 to 545 for the capacities. The regular rate is taken to be the federal one |
| `wa_pfml` | RCW 50A.05.010, 50A.10.030; WAC 192-510, 192-540 | 50A.10.030 and the definitions used; of the rules, 192-510-025, -031, -040, -050, -060, -065 and 192-540-050, and the headings of the rest. Rates and shares are ESD's announcements for 2024 to 2027 |
| `wa_cares` | RCW 50B.04.010, .055, .080, .085, .090; WAC 192-905, 192-910 | The statutes; of the rules, 192-905-008 and 192-910-010 and -015, and the headings of the rest. The rate for 2026 is ESD's |
| `settlement` | Common sense | No |
| `currencies` | ISO 4217 list one, published by SIX on 17 September 2026 | All of it. € £ ₹ are assigned as signs here; the list has none |

No code as now in force was read: the publisher of the Seattle Municipal Code refuses automated
access, so these are ordinances as passed, and an amendment nobody found would be missed.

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
  difference of $263 a year, or about $22 a month. The formula's own example has it. Checked cell by
  cell below $50,000, Oregon's tables for 2020 to 2022 all include it, those for 2023 and 2026 all
  leave it out, and those for 2024 and 2025 leave it out only in the lowest tax row, but for one
  daily amount each at its edge. (192 of 2025's amounts fit neither way.) Without it, 3,891 agree. Three smaller departures, found from the
  differences, bring it to 3,980: a federal base of $1,240 for married employees where the federal
  table has $2,480; the last row figured at its bottom; and 50 cents rounded down. Of the last 16,
  three are the cent that federal tax is rounded to, and 13 in the daily table, where the formula is
  a dollar low, are unexplained.
  The adjustments were fitted afterwards, so they describe the tables and prove nothing. The rules
  still follow the formula.
- The formula also contradicts itself, with figures left over from 2025. The readings taken are at
  the head of `rules/oregon.brac`. Nothing tests the phase-outs or the 9.9 percent row but hand
  calculation, since the tables stop near $51,000.
- **Seattle is the test of classification**, not of arithmetic. Director's Rules 5-980, 5-981 and
  5-013 have 70 worked examples. The rules were written with those cut out, frozen, and then run:
  56 of 69 came out (one cannot be expressed). Of the 13, four were a misreading of the contractor
  exemption; three rest on things only an example says (leave shortens the year; hours go by the
  quarter); two were a year whose thresholds were missing, and came out undecided; one was operative
  text lost in cutting the examples out; and three were a share the City rounds. 68 of 69 agree now.
  In the last, the City figures tax on 40 percent for 770 hours of 1,920, where another example of
  the same rule uses 46.875 percent.
- The translation of each example into facts was made by the writer of the rules, after reading its
  answer. That is the weak point of this test, and the vocabulary was the writer's too.
- The examples missed an error: the healthcare deduction's range was not adjusted for inflation
  before 2024, which one of the City's forms says.
- **Seattle's labor standards are the fairest test.** The rules were written from ordinances and
  administrative rules, and frozen. Another agent, which had the vocabulary and the City's three
  Q&As but not the rules, wrote 201 cases. 191 came out. Five of the ten were misreadings of the
  law (coverage, cancelled offers, how long coverage lasts); two were a year with no wage, which
  gave nothing where it should have been undecided; and in three the guidance and the ordinance part.
  With those seven put right, 196 agree and five differ on purpose. The agent's notes on slips and
  on what it could not express are in `cases/seattle-labor/`.
- A first version, written from fact sheets and a chart where the ordinances were not to hand, got
  190. The score hides the difference: reading the ordinances mended three of its errors, and made
  two cases differ that had agreed with it because it too had followed the guidance. Four of its
  errors the cases do not reach: pay for cancelled shifts and for shifts moved with lost hours, no
  double pay for short rest, and hours offered under the access rule.
- None of those cases tests the minimum wage, which has only hand calculation.
- **The ordinances behind Seattle's taxes** were read after the rules had been written from the
  Director's Rules and tested on their examples. They would have prevented the misreading of the
  contractor exemption (5.38.040.A.3 exempts the contractor, not those who hire it). They also part
  from the Rules in three places, each now in the rules: the taxpayer chooses where the standard
  deduction goes (5.45.100.W), where the Rule allocates it; "all allowable deductions" in the
  threshold may include the standard deduction, which is now a question for the Hearing Examiner;
  and an annual return is due April 15 by RCW 82.32.045(3), where the City says April 30. A fourth,
  on temporary workers from an agency (5.38.050.D against example 32), is left open.
- The five cases in `cases/` from 29 CFR part 778 were known when the rules were written.
- **The federal rules were rewritten** from the statutes and regulations, having first been written
  from excerpts and memory. The first version had hourly workers outside 213(a)(1) altogether, which
  forgets computer employees by the hour, outside sales, teachers, lawyers and doctors; added only
  half pay for a salaried worker's hours past what the salary is for; and credited any contract
  premium toward overtime. Its tests passed.
- Another agent wrote 204 cases from the examples in 29 CFR 778 and 541, the Treasury regulations and
  IRS Publications 15 and 15-A, without seeing the rules. 185 came out. Thirteen of the others are
  old examples with pay under $7.25, which the agent had named beforehand as ones the rule in
  778.107 would upset; with that floor off, twelve agree and one differs in a rounded rate. Three said
  $0 where the case has nothing, and three were what follows the one-day deposit rule, which was not
  encoded. With those put right, 191 agree.
- **Washington's payroll law** was written from RCW 49.46, 50A and 50B and their WAC chapters, then
  frozen, and an agent that had not seen it wrote 38 cases from the same texts and the agencies'
  figures. 28 came out. The others found five things wrong: WA Cares opt-ins start the quarter after,
  the rules asked every worker whether they were an owner or an outside salesperson, the retail
  commission exemption was missing, a threshold was rounded that the rule does not round, and an
  employer may rely on the department's count. Put right, 34 agree; the four left are in
  `cases/wa/blind/ODDITIES.md`.
- Random programs check the central promise: what is called decided comes out the same however the
  open questions are answered.
- `audit` rechecks each step of a proof without using the search that found it. It shares the
  arithmetic, and it trusts the engine's tables to be complete when a step says something is
  *absent*.

The rules are a reading by a language model, from section texts that were looked up on 1 December
2026 and from memory where the files say so. No lawyer has read them.

## What it does not do

- **Recursion only over time, and only of one thing.** A term may rest on itself at earlier
  values of an argument it is declared `over`: Seattle's sick time carries a year's balance to the
  next. Two things resting on each other are refused, even over time. A points balance that refuses
  an overdraft needs that, since whether a redemption was within the balance turns on the balance,
  which turns on earlier redemptions; `examples/points/` counts every redemption as honoured. Some
  tax law is circular at a single time, on purpose: not that either.
- **No income tax return.** Withholding is federal and Oregon, for 2026 only. Oregon's transit tax, paid leave
  and workers' benefit contributions are not encoded, nor work partly outside the state.
- **One method.** An employer may choose between the percentage and wage bracket methods, which
  differ by a dollar or so. Only the first is encoded. In Oregon the choice is worth $263 a year.
- **What should be withheld is taken as what was.** A short deduction is not a fact the rules see.
- **Judgments are yes or no.** "A reasonable amount" needs a judgment that answers with a number.
- **Names are trusted.** Attestations are not signed. Anyone who writes `for court` is the court.
- **A debtor can attest its own payment.** `audit` marks it as one-sided; nothing prevents it.
- **A challenge does not suspend an answer.** The obligation stands and is marked contested.
- **Contracts do not bind later parties**, name classes of people, or benefit third parties.
- **Slow.** 11,000 employees take twenty seconds.
- **Seattle:** annual figures but for the housing tax; no estimated installments, apportionment by
  agreement, or multiple activities credit.
- **Only recorded rows are enumerated.** An open key does not introduce a new name,
  and a default does not add a row to a sum.

## Where it differs from the document

The document's example pays 40 hours at $30 and 6 at $45. Here it is 46 hours at $30 under clause 2,
and a premium of 6 hours at $15 under 207(a)(1). The total is the same; this split is the one that
still works when there is a bonus or piece rates.

The example turns on one judgment, whether ana is exempt. Under the regulations it is several. Paid
by the hour, ana fails the salary test, which closes the executive, administrative, professional and
highly compensated exemptions. It leaves four: outside sales, teaching, law or medicine, and, at
$27.63 an hour or more, computer work. The engine asks those four and not the others. Someone paid
$20 an hour is not asked about computers. (An earlier version of this file said that nobody need ask.
That was wrong.)

## Projects

`bracton.toml` marks the root of a project, and says its name, a description and the version of
the language its files are written in; all three are required. A file uses another by its name
from that root: `use rules.fica` is `rules/fica.brac`, from any file in the project, and nothing is
searched for. A file outside a project is used by its path in quotes. The documents its files
cite are in `documents/` beside it, one TOML file each (see Links to the law).

## Editors

`bracton lsp` is a language server, for any editor that speaks the Language Server
Protocol. For each open file it reads the program that file and all it uses make, with the
editor's unsaved text in place of what is saved, and gives:

- what is refused, and the warnings, where they are; for a case, each expectation not met;
- on hover, what a predicate is declared as, and a rule's gloss and where its text is published;
- where a predicate is declared or concluded, and where a rule named by `overrides` is;
- each rule's label as a link to the law it encodes;
- the file's outline, and the names that can be written.

The parser stops at the first thing it refuses, so one error is shown at a time. A change is
checked against the open files that read the changed one, once the editor has no more to send.

`editors/vscode` is a VS Code extension that colours `.brac` files, and code fenced as `bracton` in
Markdown, and runs the language server. Its grammar, `syntaxes/bracton.tmLanguage.json`, is a
TextMate grammar that other editors can use as it is. To build and install it:

```sh
cd editors/vscode
npm install
npx @vscode/vsce package
code --install-extension bracton-0.3.0.vsix
```

The extension starts the server as `bracton lsp` in the workspace folder; install the command first
(`cargo install --path .` here, or `cargo install --git https://github.com/bmander/bracton`), or
set `bracton.server.command`.

GitHub does not know Bracton, so it shows `.brac` files and `bracton` code blocks uncoloured.

## License

MIT; see [LICENSE](../LICENSE). The files in `src/unicode/` are derived from Unicode data files,
copyright Unicode, Inc., and are used under the [Unicode License v3](https://www.unicode.org/license.txt).
