"""Bracton cases from IRS Direct File's test scenarios, with what Direct File computes as the outcome.

    python3 -I tools/directfile/translate.py SCENARIOS COMPUTED cases/title26/directfile

SCENARIOS is direct-file/backend/src/test/resources/scenarios of github.com/IRS-Public/direct-file:
each file the facts a filer wrote, as Direct File's fact graph keeps them. COMPUTED holds, for each,
what the fact graph derives from them, as Runner.scala here writes it. A case is written for each
scenario this translates; the others are listed, with what stands in the way.

What a scenario says goes into the case as events: the filing status, each filer's day of birth,
blindness, whether someone else may claim the filer. What Direct File works out under law that is
not encoded here goes in as assumptions, at Direct File's figure: gross income (its total income,
line 9 of Form 1040), the deductions of sections 221 and 223. What Bracton works out is expected at
Direct File's figure: adjusted gross income, the standard deduction, taxable income and the tax.
"""

from __future__ import annotations

import json
import re
import sys
from decimal import Decimal
from pathlib import Path

YEAR = 2024
ON = "2025-04-15"
SOURCE = "github.com/IRS-Public/direct-file, direct-file/backend/src/test/resources/scenarios"

STATUSES = {"single", "marriedFilingJointly", "marriedFilingSeparately", "headOfHousehold",
            "qualifiedSurvivingSpouse"}
DIED = {"taxYearMinusOne": YEAR - 1, "taxYearMinusTwo": YEAR - 2}


class NotYet(Exception):
    """What the scenario needs that is not translated yet."""


def item(facts, path):
    v = facts.get(path)
    return None if v is None else v["item"]


def items(facts, path) -> list:
    v = item(facts, path)
    return v["items"] if v else []


def enum(facts, path):
    v = item(facts, path)
    return v["value"][0] if v else None


def money(text) -> str:
    """$1,234.50, or $1,234 for whole dollars, from Direct File's "1234.50"."""
    d = Decimal(text)
    sign, d = ("-", -d) if d < 0 else ("", d)
    whole = d == d.to_integral_value()
    return sign + (f"${d:,.0f}" if whole else f"${d:,.2f}")


def case_name(stem: str) -> str:
    name = re.sub(r"[^0-9a-z]+", "_", stem.lower()).strip("_")
    return name if name[0].isalpha() else "s" + name


def translate(stem: str, facts: dict, computed: dict) -> str:
    status = enum(facts, "/filingStatus")
    if status not in STATUSES:
        raise NotYet(f"the filing status {status}")

    filers = items(facts, "/filers")
    primary = next(f for f in filers if item(facts, f"/filers/#{f}/isPrimaryFiler"))
    spouse = next((f for f in filers if f != primary), None)
    joint = status == "marriedFilingJointly"
    t = "couple" if joint else "primary"
    people = [("primary", primary)] + ([("spouse", spouse)] if joint else [])

    out = [f'case {case_name(stem)} "Direct File\'s scenario {stem}"',
           f"# The facts of {stem}.json, as far as they are translated, and what Direct File's fact graph",
           "# works out from them, as tools/directfile/translate.py writes them. The scenario is in",
           f"# {SOURCE}.",
           "# Each value assumed is Direct File's, where the law it rests on is not encoded here.",
           "",
           "use cases.title26.price_indexes",
           "use cases.title26.tax_tables",
           "use cases.title26.eic_tables",
           "use rules.title26.sec1",
           "use rules.title26.sec32",
           "",
           f"# filing status: {status}"]
    if joint:
        out += [f"event individual(couple) on {ON} attested by couple",
                f"event spouse_at_close(couple, {YEAR}) on {ON} attested by couple",
                f"event joint_return(couple, {YEAR}) on {ON} attested by couple"]
        for name, _ in people:
            out.append(f"event spouse_on_return(couple, {name}, {YEAR}) on {ON} attested by couple")
    else:
        out.append(f"event individual(primary) on {ON} attested by primary")
        if status == "marriedFilingSeparately" or enum(facts, "/maritalStatus") == "married":
            out.append(f"event spouse_at_close(primary, {YEAR}) on {ON} attested by primary")
            if item(facts, "/writableLivedApartLastSixMonths"):
                out.append(f"event spouse_away_last_half(primary, home, {YEAR}) on {ON} attested by primary")
        if status == "marriedFilingSeparately":
            out.append(f"event files_as_married_separately(primary, {YEAR}) on {ON} attested by primary")

    for name, fid in people:
        born = item(facts, f"/filers/#{fid}/dateOfBirth")
        if born:
            out.append(f"event born({name}) = {born['date']} on {ON} attested by {name}")
        if item(facts, f"/filers/#{fid}/isBlind"):
            out.append(f"# Direct File asks only whether {name} is blind; section 63(f)(4) asks the acuity, here the")
            out.append("# most that is blind")
            out.append(f"event visual_acuity({t}, {name}, {YEAR}) = 200 on {ON} attested by {t}")
    if computed.get("/treatFilersAsDependents") == "true":
        if joint:
            raise NotYet("a joint return whose filers Direct File treats as dependents")
        out.append("# another taxpayer may claim the filer as a dependent (Direct File's treatFilersAsDependents:")
        out.append("# the claimer must file, or files for more than a refund)")
        out.append(f"assume dependent_of_another(primary, {YEAR})")
        earned = computed.get("/earnedIncomePlusBothTPCombatPay")
        if earned is None:
            raise NotYet("a dependent filer without Direct File's earned income")
        out.append(f"event earned_income(primary, {YEAR}) = {money(earned)} on {ON} attested by primary")

    if status == "qualifiedSurvivingSpouse":
        died = DIED.get(enum(facts, "/yearOfSpouseDeath"))
        if died is None:
            raise NotYet("a surviving spouse whose spouse died in a year Direct File does not name")
        out.append(f"event spouse_died_during(primary, {died}) on {ON} attested by primary")
        if item(facts, "/canFileJointlyYearOfSpouseDeath"):
            out.append(f"event joint_return_possible(primary, {died}) on {ON} attested by primary")
    out += household(t, status, facts, computed)
    if status == "single" and items(facts, "/familyAndHousehold"):
        out.append("# the return is made as single, whatever else the filer might be")
        out.append(f"event files_as_single(primary, {YEAR}) on {ON} attested by primary")

    out += ["", "# what Direct File works out under law not encoded here",
            f'assume gross_income({t}, {YEAR}) = {money(computed["/totalIncome"])} because "Direct File\'s total income, line 9"',
            f"assume deduction_199A({t}, {YEAR}) = $0"]
    loan = computed.get("/studentLoanInterestAdjustmentAmount", "0.00")
    if loan != "0.00":
        out.append(f'assume deduction_221({t}, {YEAR}) = {money(loan)} because "Direct File\'s student loan interest deduction"')
    for name, did, spent in (("primary", "/tpWasK12Educator", "/primaryEducatorExpenses"),
                             ("spouse", "/spouseWasK12Educator", "/secondaryEducatorExpenses")):
        if computed.get(did) == "true" and computed.get(spent, "0.00") != "0.00" and (joint or name == "primary"):
            person = name if joint else t
            out.append(f"# Direct File asks only whether {name} was a K-12 educator, which is 900 hours (section 62(d)(1)(A)),")
            out.append("# and not which of the kinds the expenses were")
            out.append(f"event educator_hours({t}, {person}, {YEAR}) = 900 on {ON} attested by {t}")
            out.append(f'assume educator_expenses({t}, {person}, {YEAR}, classroom) = {money(computed[spent])} because "Direct File\'s educator expenses"')
    hsa = computed.get("/hsaTotalDeductibleAmount", "0.00")
    if hsa != "0.00":
        out.append(f'assume deduction_223({t}, {YEAR}) = {money(hsa)} because "Direct File\'s HSA deduction"')

    eitc = eitc_facts(t, facts, computed)
    out += eitc[0]

    out += ["", "# what Direct File works out, and Bracton should"]
    for pred, path in (("adjusted_gross_income", "/agi"), ("standard_deduction", "/standardOrItemizedDeductions"),
                       ("taxable_income", "/taxableIncome"), ("tax_imposed", "/tentativeTaxFromTaxableIncome")):
        if path not in computed:
            continue
        within = ""
        if pred == "tax_imposed" and Decimal(computed.get("/taxableIncome", "0")) >= 100000:
            # over the Tax Table, the tax is figured to the cent; the return shows it in whole dollars,
            # as section 6102 and the regulations under it allow
            within = " within $0.50"
        out.append(f"expect {pred}({t}, {YEAR}) = {money(computed[path])}{within}")
    if status == "headOfHousehold":
        out.append(f"expect head_of_household({t}, {YEAR})")
    if status == "qualifiedSurvivingSpouse":
        out.append(f"expect surviving_spouse({t}, {YEAR})")
    out += eitc[1]
    return "\n".join(out) + "\n"


def member(computed, mid, name) -> bool:
    return computed.get(f"/familyAndHousehold/#{mid}/{name}") == "true"


def household(t, status, facts, computed) -> list[str]:
    """The members of the household, and what section 152 makes of each, as Direct File works it
    out: section 152 is not encoded here. They are taken to live in one household, the filer's."""
    members = items(facts, "/familyAndHousehold")
    if not members:
        return []
    out = ["", "# the members of the household, and what Direct File makes of each under section 152, which is",
           "# not encoded here; they live in the filer's one household"]
    upkeep = False
    for n, mid in enumerate(members, 1):
        p = f"p{n}"
        at = lambda k: item(facts, f"/familyAndHousehold/#{mid}/{k}")
        relation = (at("relationshipCategory") or {}).get("value", [""])[0]
        lived = (at("residencyDuration") or {}).get("value", [""])[0]
        if relation == "parentOrAncestors" and status == "headOfHousehold" \
                and member(computed, mid, "isSelectedHohQP") and lived not in ("allYear", "sixToElevenMonths"):
            raise NotYet("the head of a household for a parent's own household (section 2(b)(1)(B))")
        if at("married"):
            raise NotYet("a married member of the household (section 2(b)(1)(A)(i)(I), 152(b)(2))")
        out.append(f"# {p}: {relation}")
        born = at("dateOfBirth")
        if born:
            out.append(f"event born({p}) = {born['date']} on {ON} attested by {p}")
        if lived == "allYear":
            out.append(f"event abode_for_year({t}, home, {p}, {YEAR}) on {ON} attested by {t}")
        elif lived == "sixToElevenMonths":
            out.append(f"event abode_over_half({t}, home, {p}, {YEAR}) on {ON} attested by {t}")
        upkeep |= bool(at("tpPaidMostOfHomeUpkeep"))
        kin = (at("childRelationship") or {}).get("value", [""])[0]
        if relation == "childOrDescendants" and kin in ("biologicalChild", "adoptedChild", "stepChild", "fosterChild"):
            out.append(f"event child_152f1({t}, {p}) on {ON} attested by {t}")
        if member(computed, mid, "qualifyingChild"):
            out.append(f"event qualifying_child({t}, {p}, {YEAR}) on {ON} attested by {t}")
        if member(computed, mid, "eligibleDependent"):
            out.append(f"event dependent({t}, {p}, {YEAR}) on {ON} attested by {t}")
            out.append(f"event deduction_151({t}, {p}, {YEAR}) on {ON} attested by {t}")
        if member(computed, mid, "qssQualifyingPerson"):
            out.append(f"event child_dependent({t}, {p}, {YEAR}) on {ON} attested by {t}")
        if member(computed, mid, "eitcQualifyingChild"):
            out.append(f"event qualifying_child_32({t}, {p}, {YEAR}) on {ON} attested by {t}")
            if member(computed, mid, "ssnValidForEITCCalculation"):
                out.append(f"event listed_on_return_32({t}, {p}, {YEAR}) on {ON} attested by {t}")
    out.append(f"event own_home({t}, home, {YEAR}) on {ON} attested by {t}")
    if upkeep:
        out.append("# Direct File asks only whether the filer paid most of the cost of keeping up the home")
        out.append(f"event furnished_over_half({t}, home, {YEAR}) on {ON} attested by {t}")
    return out


def eitc_facts(t, facts, computed) -> tuple[list[str], list[str]]:
    """What section 32 asks, and what Direct File works out for it: (events, expectations)."""
    if computed.get("/earnedIncomeCredit") is None:
        return [], []
    if any(item(facts, k) for k in ("/combatPayElection", "/eitcHadImproperClaims", "/receivedImproperClaims")) \
            or any(k.endswith("/writableCombatPay") for k in facts):
        return ["", "# The earned income credit is not expected: combat pay, which Direct File elects to count as",
                "# earned income where that gives more, or a credit disallowed before, is not translated yet."], []
    out = ["", "# what section 32 asks",
           "# Direct File serves only those who lived all the year in a state it serves",
           f"event abode_in_us_over_half({t}, {YEAR}) on {ON} attested by {t}"]
    if computed.get("/filersHaveValidSSNsForEitc") == "true":
        out.append(f"event tins_on_return_32({t}, {YEAR}) on {ON} attested by {t}")
    if computed.get("/failsEitcQcTest") == "true":
        out.append(f"event qualifying_child_of_another({t}, {YEAR}) on {ON} attested by {t}")
    if enum(facts, "/filingStatus") == "marriedFilingSeparately" and computed.get("/specialRuleForSeparatedSpouses") == "true":
        out.append("# married, filing separately, and living apart from the spouse (Direct File's special rule for")
        out.append("# separated spouses), with a qualifying child for more than half the year")
        out.append(f"event with_qualifying_child_over_half({t}, {YEAR}) on {ON} attested by {t}")
        if computed.get("/livedApartLastSixMonths") == "true":
            out.append(f"event apart_last_six_months({t}, {YEAR}) on {ON} attested by {t}")
    wages = computed.get("/wages", "0.00")
    if wages != "0.00":
        out.append(f"event wages_includible({t}, {YEAR}) = {money(wages)} on {ON} attested by {t}")
    for kind, path in ((":interest_dividends", "/interestIncome"), (":exempt_interest", "/taxExemptInterest")):
        amount = computed.get(path, "0.00")
        if amount != "0.00":
            out.append(f"event disqualified_item({t}, {YEAR}, {kind[1:]}) = {money(amount)} on {ON} attested by {t}")
    credit = computed["/earnedIncomeCredit"]
    if computed.get("/eitcQualified") == "true":
        return out, [f"expect credit({t}, {YEAR}, sec32) = {money(credit)}"]
    # Direct File does not qualify the filer. Where only the income is too much, or there is none,
    # the filer is eligible and the credit comes to nothing; otherwise there is none to come to.
    with_child = computed.get("/hasMoreThanZeroEitcQualifyingChildren") == "true"
    claimable = computed.get("/treatFilersAsDependents") == "true"
    eligible = ((with_child or (computed.get("/filersAgeTestForEitcWithNoQC") == "true" and not claimable))
                and computed.get("/filersHaveValidSSNsForEitc") == "true"
                and computed.get("/failsEitcQcTest") != "true"
                and computed.get("/belowEitcInvestmentIncomeLimit") == "true"
                and (enum(facts, "/filingStatus") != "marriedFilingSeparately"
                     or computed.get("/specialRuleForSeparatedSpouses") == "true"))
    return out, [f"expect credit({t}, {YEAR}, sec32) = $0" if eligible else f"expect no credit({t}, {YEAR}, sec32)"]


def main(scenarios: Path, computed_dir: Path, dest: Path):
    dest.mkdir(parents=True, exist_ok=True)
    written, skipped = [], []
    for path in sorted(scenarios.glob("*.json")):
        stem = path.stem
        facts = json.loads(path.read_text())["facts"]
        computed = json.loads((computed_dir / path.name).read_text())["facts"]
        try:
            text = translate(stem, facts, computed)
        except NotYet as e:
            skipped.append((stem, str(e)))
            continue
        (dest / (re.sub(r"\s+", "-", stem) + ".brac")).write_text(text)
        written.append(stem)
    print(f"{len(written)} written, {len(skipped)} not yet")
    for stem, why in skipped:
        print(f"  {stem}: {why}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]))
