# Notes on the blind Washington cases

These cases were worked out by hand from the texts of RCW 49.46, 50A and 50B, WAC 192-510, 192-540,
192-905, 192-910, 296-126-021 and 296-128-510 to -545, and from the figures the agencies announced
(ESD premium rates, SSA's wage base, L&I's minimum wage). The Washington rules were not read. Each
case says in its comments what the law says, what we computed and what we assumed. This file
collects the points where the text is unclear or where we had to assume something.

Figures used: PFML total rate 0.92% (2025), 1.13% (2026), 1.2% (2027); employee shares 71.52%,
71.43%, 70.7%; Social Security base $176,100 (2025), $184,500 (2026); WA Cares 0.58%; minimum wage
$16.66 (2025), $17.13 (2026), $17.73 (2027). Paydays are the workweek's Monday + 11 (a Friday).
Premiums are rounded to the cent per paycheck, halves up.

## Paid family and medical leave

1. **The employee's share: 71.43% or 71.433%?** RCW 50A.10.030(3)(a)-(b) lets the employer deduct up
   to the whole medical premium, and for family leave up to "the full amount of the premium required
   for family leave plus 45 percent of the full amount of the premium required for medical leave",
   less the medical premium: in all, the family premium plus 45% of the medical. With ESD's 2026
   split (48.06% family, 51.94% medical), that is 48.06% + 0.45 x 51.94% = 71.433%. ESD announces
   71.43%. At ordinary wages the two give the same cent; at $100,000 a week they differ by 3 cents
   ($807.16 against $807.19). We chose wages where they agree, and left the employee's share out of
   the cap case (`pfml-cap`). For 2025 and 2027 we used ESD's percentages, having no family/medical
   split for them.

2. **Rounding order.** "To the cent per paycheck" leaves open whether the employee's share is taken
   from the rounded total or from the unrounded premium, and whether the employer's share is the
   total less the employee's or rounded on its own. In every case expecting a share, all the orders
   give the same cent.

3. **An employer that pays part of the employee's share** (`pfml-covers`, RCW 50A.10.030(3)(c)).
   The text does not say whether the part covered is applied before or after the share is rounded
   (both give $6.05 here), nor how the covered part is booked: as more employer tax, or as a
   deduction not taken. We expected only the deduction ($6.05) and the total owed to ESD ($11.30),
   not `employer_tax`. WAC 192-510-065(2): a deduction not taken in a pay period is treated as an
   election to pay it, and cannot be recovered later; not tested.

4. **Small employers.** RCW 50A.10.030(5)(a) says employers with "fewer than 50 employees" are
   "not required to pay the employer portion". We read that the employee still pays the most allowed
   and that ESD is owed only that (`pfml-small-employer`), and that exactly 50 is not fewer than 50
   (`pfml-size-50`). Whether the total premium (`pfml_premium`) is still reported as the full 1.13% for
   a small employer is not expected either way.

5. **Which quarter, and which year, a week falls in.** Premium wages are "the remuneration paid"
   (RCW 50A.05.010(29)(a)); quarterly reports are of "wages paid during that quarter" (WAC
   192-540-030(2)(d)); payments include "the premiums owed on all wages subject to premiums during
   that calendar quarter" (WAC 192-510-060(1)). We assumed the payday decides, so the week of
   2026-03-23 (paid 2026-04-03) is in the second quarter (`pfml-quarter`), and the week of
   2025-12-22 (paid 2026-01-02) takes the 2026 rate and counts toward the 2026 cap
   (`pfml-year-boundary`). An encoding that goes by the workweek would differ in both.

6. **A due day on a weekend.** WAC 192-510-060(1) makes payments due on the last day of the month
   after the quarter; (2) says that when that day is a Saturday, Sunday or holiday, "the premium
   payment must be postmarked by the next business day". The sentence sits in a subsection about
   mail, but WAC 192-540-050 moves the report's due day in the same words without that context. We
   assumed the due day moves: the third quarter of 2026 is due Monday 2026-11-02, not Saturday
   2026-10-31 (`pfml-quarter-weekend`). The same question will arise for the fourth quarter of 2026
   (January 31, 2027 is a Sunday). Legal holidays are not tested.

7. **One obligation to ESD.** The vocabulary has one kind, `premiums`, owed to `esd`, named by the
   due day. We assumed PFML and WA Cares premiums for the same quarter add into that one obligation
   (`esd-quarter-both`, `cares-exemption-shown`, `cares-visa-opts-in`); ESD does collect them on one
   report. Most other cases use a worker with a temporary-worker visa so that only PFML is in the
   total.

8. **The cap** is per employer and per calendar year (by payday, as in 5). Wages paid by a
   predecessor (`predecessor_wages`) are not tested; Title 50A says nothing about them in the texts
   given, unlike 26 U.S.C. 3121(a)(1).

9. **Localization.** Without `works_in_washington` we expected no PFML or WA Cares premium at all
   (`pfml-not-localized`). RCW 50A.05.010(8)(a) also reaches work not localized anywhere but based or
   directed from Washington, and the conditional waiver (WAC 192-510-080) for short Washington
   stints; neither is tested.

## What counts as wages (RCW 50A.05.010(22), WAC 192-510-025)

10. **Meals and lodging** (`pfml-meals`). WAC 192-510-025(1)(f) lists as wages the "cash value of
    meals and lodging when given as compensation". The federal kind `meals_or_lodging` is meals and
    lodging for the employer's convenience on its premises (26 U.S.C. 119), excluded from FICA. The
    Washington text has no such exclusion, and RCW 50A.05.010(22)(a) counts "the cash value of all
    compensation paid in any medium other than cash". We assumed such meals are still wages for PFML
    and WA Cares. One could argue that meals for the employer's convenience are not "given as
    compensation"; the text does not settle it.

11. **Retirement plan** (`pfml-retirement-plan`). WAC 192-510-025(2)(c) excludes payments "under a
    plan or system established by an employer ... on account of: (i) Retirement", in the words of
    FUTA's 26 U.S.C. 3306(b)(2). We read the recorded $100 as the employer's contribution, and
    excluded it. An employee's own elective deferral from pay is compensation paid for services, and
    we would count it; the kind `retirement_plan` does not say which it is.

12. **Medical plan** (`pfml-medical-plan`). Excluded under (2)(c)(iii) as a plan payment "on account
    of ... Medical or hospitalization expenses in connection with sickness or accident disability".
    Whether a section 125 (cafeteria plan) salary reduction for health premiums is likewise excluded
    is not answered by the text; not tested.

13. **Job expenses** (`pfml-job-expense`). (2)(b) excludes payments covering costs of the job,
    "even if the per diem exceeds the actual cost incurred". Excluded.

14. **Bonuses** (`pfml-bonus`). Remuneration "including commissions and bonuses"; a discretionary
    bonus, outside the federal regular rate, is still PFML and WA Cares wages.

15. **Tips** are not remuneration (RCW 50A.05.010(22)(d)(i)); not tested, for want of a kind for
    them in the vocabulary.

## WA Cares

16. **The rate for 2026.** RCW 50B.04.080(1): from January 1, 2026 the pension funding council sets
    the rate "no greater than .58 percent". ESD's page still says 0.58%; we used it.

17. **No cap.** RCW 50B.04.010(16): "All wages are subject to a premium assessment and not limited"
    (`pfml-cap` expects $580 in a week past the PFML cap).

18. **An exemption shown to the employer** (`cares-exemption-shown`). The employer may not deduct
    "after being notified"; deductions before notice stay with ESD. We assumed the payday decides
    (a deduction is made when the wages are paid). The approval itself takes effect "the first day
    of the quarter immediately following the approval" (RCW 50B.04.085(4), WAC 192-905-010(3)); the
    vocabulary records only the day the employee showed it, so we assumed the approval was already in
    effect. Where nothing may be deducted we wrote `expect no withheld(...)`; an encoding that
    derives $0 instead would differ on form, not substance, so the ESD total is expected as well.

19. **Temporary-worker visas** (`cares-visa`, `cares-visa-opts-in`, `cares-visa-new-hire`). WAC
    192-905-008: outside the program unless the employee asks in writing; then premiums start "(a)
    At employment commencement for new employees; or (b) The quarter immediately following
    notification." The text does not define a new employee. We treated a worker who asks on the
    first day of work as new and one who asks weeks later as not; the only record of when work began
    is the date of the `employs` event, which may not be what an encoding reads. "The quarter
    immediately following notification" was taken as wages paid in that quarter (as in 5).

## Minimum wage

20. **Age.** RCW 49.46.020 sets the rate for employees "who [have] reached the age of eighteen".
    Nothing records age; we assumed adults.

21. **Pay period or workweek.** The cases use the pay period the vocabulary names (`wa_hours`,
    `wages_for` by period). WAC 296-126-021 measures commission and piece-rate pay against the
    minimum "in each work-week period", so a two-week period in which one week is short and the next
    is long may comply over the period and not week by week. `mw-commission` uses weekly periods to
    avoid the question; `mw-below` and `mw-above` use two-week periods of an even rate.

22. **A period that crosses January 1** takes which year's rate? Not tested; the text sets a rate
    "beginning January 1", which suggests the hours before and after should be priced separately.

## Overtime beyond the federal law

23. **The regular rate of a salaried, non-exempt employee.** WAC 296-128-550 is not among the texts.
    We used 29 CFR 778.113's rule, the salary divided by the hours it is meant to pay for: $1,000 for
    40 hours is $25, so 10 more hours are owed $375 (`ot-salaried-below-wa`); $1,000 for a fixed 50
    is $20, so only the half-time, $100, is owed (`ot-salaried-below-wa-fixed-50`). L&I is understood
    not to allow the fluctuating workweek; not tested.

24. **What `earned(..., wa_overtime)` holds.** We assumed it is what Washington adds beyond what is
    otherwise paid, the premium where straight time is already paid. We expected it only where that
    is unambiguous (straight time already paid for every hour), and otherwise expected the week's
    total `owes(firm, worker, wages, week)`, assuming Washington's overtime is part of that same
    obligation.

25. **Capacities without a salary test.** Washington's outside salesperson (WAC 296-128-540),
    teacher (530(2)), lawyer or doctor (530(3)) and 20% owner-executive (510(2)) need no salary.
    A worker below the salary threshold could still be exempt in one of these, so a faithful encoding
    might ask about them before owing overtime. Our cases answer the federal capacity
    (administrative, computer employee) and expect Washington's overtime outright; if the engine asks
    about these other capacities first, the cases will read undecided.

26. **Names of Washington capacities.** The vocabulary gives the judgment `wa_exempt_capacity(E, W,
    Capacity)` but not the names it takes. We guessed `administrative` (as federally) and
    `computer_professional` (WAC 296-128-535's title). If the rules use other names, the `asks` and
    answered cases will differ on the name only.

27. **The computer professional's hourly figure.** WAC 296-128-535(1)(c)(iii): "not less than 3.5
    times the minimum wage", $59.955 in 2026. The WAC does not round; L&I publishes $59.96. We
    expected $59.955 and tested $45 and $65, well clear of either.

28. **Employer size for the salary threshold.** WAC 296-128-545 splits 2027 at "fifty or fewer"
    and "more than fifty", counting Washington-based employees, full or part time, "at the time of
    the effective date" (January 1). PFML's size test is "fewer than 50" and its size is ESD's
    September average. So an employer of exactly 50 is small for the threshold
    (`ot-threshold-2027-fifty`, $1,595.70) but large for PFML (`pfml-size-50`).
    545(10) lets an employer "classified as employing fewer than fifty employees under RCW
    50A.10.030(8)(c)" rely on that "for the following calendar year". The cross-reference is stale
    (the size rule is now (7)(c)), and "the following calendar year" could mean the year the PFML
    size is for (ESD sizes on September 30 "for the next calendar year") or the year after that. We
    took the first, and assumed an employer that may rely on it does (`ot-threshold-2027-pfml-size`).

29. **A stale cross-reference in RCW 49.46.130(2)(a).** It exempts those "exempted pursuant to
    *RCW 49.46.010(3)"; the executive, administrative, professional and outside-sales exclusion is
    now 49.46.010(4)(c). Read as (4)(c).

30. **Retail commissions** (`ot-retail-commission`). RCW 49.46.130(3) copies 29 U.S.C. 207(i) but
    against the state minimum: the regular rate must be "in excess of one and one-half times" $17.13,
    i.e. over $25.695. A $25 regular rate passes the federal test ($10.875) and fails Washington's.
    We assumed the regular rate is the week's pay over its hours, commissions included, and that the
    federal rules apply 207(i) on the facts `retail_establishment` and `commission_share`.

31. **The federal salary level in 2027** is assumed to remain $684.
