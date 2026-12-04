"""Bracton cases from IRS Direct File's test scenarios, with what Direct File computes as the outcome.

    python3 -I tools/directfile/translate.py SCENARIOS COMPUTED cases/title26/directfile

SCENARIOS is direct-file/backend/src/test/resources/scenarios of github.com/IRS-Public/direct-file:
each file the facts a filer wrote, as Direct File's fact graph keeps them. COMPUTED holds, for each,
what the fact graph derives from them, as Runner.scala here writes it. A case is written for each
scenario this translates; the others are listed, with what stands in the way.

What a scenario says goes into the case as events: the filing status, each filer's day of birth
and blindness, the items of income, the members of the household and what section 152 asks of
each. What Direct File works out under law that is not encoded here goes in as assumptions, at
Direct File's figure: what part II includes of social security and unemployment benefits, the
deductions of sections 221 and 223. What Bracton works out is expected at Direct File's figure:
gross income, adjusted gross income, the standard deduction, taxable income and the tax; who is a
qualifying child and a dependent; the head of a household, the surviving spouse, the earned income
credit.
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
           "use rules.title26.sec152",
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
        out += citizenship(name, lambda k: item(facts, f"/filers/#{fid}/{k}"))
        if item(facts, f"/filers/#{fid}/isBlind"):
            out.append(f"# Direct File asks only whether {name} is blind; section 63(f)(4) asks the acuity, here the")
            out.append("# most that is blind")
            out.append(f"event visual_acuity({t}, {name}, {YEAR}) = 200 on {ON} attested by {t}")
    if computed.get("/treatFilersAsDependents") == "true":
        if joint:
            raise NotYet("a joint return whose filers Direct File treats as dependents")
        out.append("# Direct File treats the filer as another's dependent, on the filer's word that another may claim")
        out.append("# the filer (treatFilersAsDependents: the claimer must file, or files for more than a refund).")
        out.append("# Who the other is, and what section 152 asks of the two, it does not ask, so that is not stated,")
        out.append("# and section 152 finds no one: see KNOWN_DIFFERENCES in tests/test_directfile.py")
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

    out += income(t, computed)
    out += ["", "# what Direct File works out under law not encoded here",
            f"assume deduction_199A({t}, {YEAR}) = $0"]
    for section, path in (("sec85", "/unemploymentCompensation"), ("sec86", "/taxableSocialSecurityBenefits")):
        amount = computed.get(path, "0.00")
        if amount != "0.00":
            out.append(f'assume included_by_part_ii({t}, {YEAR}, {section}) = {money(amount)} because "Direct File\'s {path[1:]}"')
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
    for pred, path in (("gross_income", "/totalIncome"), ("adjusted_gross_income", "/agi"), ("standard_deduction", "/standardOrItemizedDeductions"),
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
    out += household_expected(t, facts, computed)
    return "\n".join(out) + "\n"


def income(t, computed) -> list[str]:
    """The items of income, as Direct File totals them on line 9 of Form 1040."""
    out = ["", "# the items of income (Direct File's lines 1z, 2b, 5b and 8)"]
    for kind, source, path in (("compensation", "employers", "/employerIncomeSubtotal"),
                               ("interest", "payers", "/interestIncome"),
                               ("pensions", "payers", "/taxablePensionsAndAnnuities"),
                               ("other", "alaska_permanent_fund", "/alaskaPfdIncome")):
        amount = computed.get(path, "0.00")
        if kind == "pensions" and amount != "0.00":
            out.append("# the taxable part of pensions and annuities; what section 72 excludes is left out")
        if amount != "0.00":
            out.append(f"event income_item({t}, {YEAR}, {kind}, {source}) = {money(amount)} on {ON} attested by {t}")
    if len(out) == 2:                   # none: one item of nothing, so that it is nothing
        out.append(f"event income_item({t}, {YEAR}, compensation, employers) = $0 on {ON} attested by {t}")
    return out


def citizenship(name, at) -> list[str]:
    """An alien, and one resident here, as section 7701(b) asks; a citizen is not stated."""
    if at("isUsCitizenFullYear") is not False:
        return []
    resident = at("writableUsResident")
    if resident is None:
        resident = at("writableIsNoncitizenResidentFullYear")
    out = [f"event alien({name}, {YEAR}) on {ON} attested by {name}"]
    if resident is None and at("writableCitizenAtEndOfTaxYear"):
        # a citizen by the close of the year; Direct File serves only citizens and those resident all of it
        resident = True
    if resident:
        out.append(f"# Direct File asks only whether {name} was a citizen or resident all the year: here, present")
        out.append("# every day")
        out.append(f"event days_present({name}, {YEAR}) = 366 on {ON} attested by {name}")
    elif resident is None:
        raise NotYet(f"an alien, {name}, not said to be resident or not")
    return out


def member(computed, mid, name) -> bool:
    return computed.get(f"/familyAndHousehold/#{mid}/{name}") == "true"


KIN = {"biologicalChild": "son_or_daughter", "adoptedChild": "adopted_child", "stepChild": "stepchild",
       "fosterChild": "foster_child", "grandChildOrOtherDescendantOfChild": "descendant_of_child",
       "sibling": "brother_or_sister", "childOfSibling": "child_of_brother_or_sister",
       "parent": "father_or_mother", "grandParent": "ancestor_of_parent", "siblingInLaw": "in_law"}
KIN_OF = {"childOrDescendants": "childRelationship", "siblingOrDescendants": "siblingRelationship",
          "parentOrAncestors": "parentalRelationship", "inlaws": "inlawRelationship"}


def household(t, status, facts, computed) -> list[str]:
    """The members of the household, and what section 152 asks of each, as far as Direct File asks
    it. They are taken to live in one household, the filer's."""
    members = items(facts, "/familyAndHousehold")
    if not members:
        return []
    out = ["", "# the members of the household, and what section 152 asks of each; they live in the filer's one",
           "# household"]
    upkeep = False
    for n, mid in enumerate(members, 1):
        p = f"p{n}"
        at = lambda k: item(facts, f"/familyAndHousehold/#{mid}/{k}")
        value = lambda k: (at(k) or {}).get("value", [None])[0]
        relation, lived = value("relationshipCategory"), value("residencyDuration")
        if relation == "parentOrAncestors" and status == "headOfHousehold" \
                and member(computed, mid, "isSelectedHohQP") and lived not in ("allYear", "sixToElevenMonths"):
            raise NotYet("the head of a household for a parent's own household (section 2(b)(1)(B))")
        if at("married"):
            raise NotYet("a married member of the household (section 2(b)(1)(A)(i)(I), 152(b)(2))")
        kin = None
        if relation in KIN_OF:
            kin = KIN.get(value(KIN_OF[relation]))
            if kin is None:
                raise NotYet(f"the relationship {relation}, {value(KIN_OF[relation])}")
        elif relation != "notRelated":
            raise NotYet(f"the relationship {relation}")
        out.append(f"# {p}: {kin or 'not related'}")
        born = at("dateOfBirth")
        if born:
            out.append(f"event born({p}) = {born['date']} on {ON} attested by {p}")
        if kin:
            out.append(f"event relationship_152({t}, {p}) = :{kin} on {ON} attested by {t}")
        if lived == "allYear":
            out.append(f"event abode_for_year({t}, home, {p}, {YEAR}) on {ON} attested by {t}")
        elif lived == "sixToElevenMonths":
            out.append(f"event abode_over_half({t}, home, {p}, {YEAR}) on {ON} attested by {t}")
        out += citizenship(p, at)
        out += released(t, p, at, value, lived)
        if at("fullTimeStudent"):
            out.append(f"# Direct File asks only whether {p} was a full-time student for five months: here January to")
            out.append("# April and September")
            out += [f"event full_time_student({t}, {p}, {YEAR}, {m}) on {ON} attested by {t}" for m in (1, 2, 3, 4, 9)]
        if at("permanentTotalDisability"):
            out.append(f"event disabled_22e3({p}, {YEAR}) on {ON} attested by {p}")
        if at("ownSupport"):
            out.append(f"event provides_own_support({p}, {YEAR}) on {ON} attested by {p}")
        if at("writableQrSupportTest"):
            out.append(f"# Direct File asks only whether the filer provided more than half of {p}'s support: here $501")
            out.append("# of $1,000")
            out.append(f"event support_total({t}, {p}, {YEAR}) = $1,000 on {ON} attested by {t}")
            out.append(f"event support_furnished({t}, {p}, {YEAR}) = $501 on {ON} attested by {t}")
        if at("grossIncomeTest") is False:
            out.append(f"# Direct File asks only whether {p}'s gross income was less than $5,050: here that much")
            out.append(f"event income_item({p}, {YEAR}, other, sources) = $5,050 on {ON} attested by {p}")
        upkeep |= bool(at("tpPaidMostOfHomeUpkeep"))
        if member(computed, mid, "eitcQualifyingChild"):
            out.append(f"event qualifying_child_32({t}, {p}, {YEAR}) on {ON} attested by {t}")
            if member(computed, mid, "ssnValidForEITCCalculation"):
                out.append(f"event listed_on_return_32({t}, {p}, {YEAR}) on {ON} attested by {t}")
    out.append(f"event own_home({t}, home, {YEAR}) on {ON} attested by {t}")
    if upkeep:
        out.append("# Direct File asks only whether the filer paid most of the cost of keeping up the home")
        out.append(f"event furnished_over_half({t}, home, {YEAR}) on {ON} attested by {t}")
    return out


def released(t, p, at, value, lived) -> list[str]:
    """A child of parents apart whose claim one of them released to the other (section 152(e)), as
    Direct File asks it: which of the two had the child more nights, and which released the claim."""
    which = value("whichParentNotClaiming")
    if which not in ("iDid", "theyDid") or not at("hasOtherBiologicalOrAdoptiveParent"):
        return []
    if not at("parentalSupport") or value("parentalSituation") not in ("divorcedOrSeparated", "writableLivedApartLastSixMonths"):
        return []                       # (e) does not apply: whoever did not claim the child has no say
    other = f"{p}_other_parent"
    more = value("nightsWithTpVsOtherParent") == "more"
    mine = (366 if lived == "allYear" else 214) if more else 100
    released_by, attached_by = (t, other) if which == "iDid" else (other, t)
    return [f"# {p}'s parents live apart and provide over half of {p}'s support; Direct File asks only which of",
            f"# them had {p} more nights: here {mine} of 366, and the other parent the rest. One releases the",
            "# claim to the other (Form 8332), who attaches it",
            f"event relationship_152({other}, {p}) = :son_or_daughter on {ON} attested by {other}",
            f"event nights_with({t}, {p}, {YEAR}) = {mine} on {ON} attested by {t}",
            f"event nights_with({other}, {p}, {YEAR}) = {366 - mine} on {ON} attested by {other}",
            f"event parents_apart_152e({t}, {p}, {YEAR}) on {ON} attested by {t}",
            f"event releases_claim_152e({released_by}, {p}, {YEAR}) on {ON} attested by {released_by}",
            f"event attaches_release_152e({attached_by}, {p}, {YEAR}) on {ON} attested by {attached_by}"]


def household_expected(t, facts, computed) -> list[str]:
    """What Direct File makes of each member under section 152, and Bracton should; but not whether
    a member without a TIN is a dependent, which Direct File asks of the exemption (section 151(e))
    and section 152 does not, nor of a child whose parents release the claim to a taxpayer who is not
    a parent, which is not translated."""
    out = []
    for n, mid in enumerate(items(facts, "/familyAndHousehold"), 1):
        at = lambda k: item(facts, f"/familyAndHousehold/#{mid}/{k}")
        for pred, name in (("qualifying_child", "qualifyingChild"), ("dependent", "eligibleDependent")):
            if pred == "dependent" and ((at("tinType") or {}).get("value") == ["none"]
                                        or at("nonParentalSomeParentNotClaiming")):
                continue
            if f"/familyAndHousehold/#{mid}/{name}" in computed:
                no = "" if member(computed, mid, name) else "no "
                out.append(f"expect {no}{pred}({t}, p{n}, {YEAR})")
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
        raise NotYet("a filer who is another's qualifying child, for the earned income credit")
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
