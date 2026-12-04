# Direct File's scenarios as Bracton cases

IRS Direct File (github.com/IRS-Public/direct-file, public domain) keeps 161 test scenarios for tax
year 2024 in `direct-file/backend/src/test/resources/scenarios`: each the facts a filer wrote, as
its fact graph keeps them. The repository has no outcomes for them. `Runner.scala` works them out
with Direct File's own fact graph, and `translate.py` writes a Bracton case for each scenario it can
translate, with those outcomes as what is expected. The cases are in `cases/title26/directfile/`,
and `tests/test_directfile.py` runs them.

To make them again (Java 21 and sbt; sbt from its release on GitHub, not Homebrew):

```sh
git clone --depth 1 https://github.com/IRS-Public/direct-file.git    # e365f9f, 2026-06-11
cd direct-file/direct-file/fact-graph-scala
cp .../tools/directfile/Runner.scala jvm/src/main/scala/
sbt "factGraphJVM/runMain Runner $PWD/../backend/src/main/resources/tax OUT $PWD/../backend/src/test/resources/scenarios"
cd .../formalcontracts
python3 -I tools/directfile/translate.py .../backend/src/test/resources/scenarios OUT cases/title26/directfile
```

`Runner.scala` reads the fact dictionary as `XmlProcessor.java` and `FactGraphLoader.java` in
Direct File's backend do, applies a scenario's facts, and writes every derived fact that comes out
complete. `translate.py` prints what it did not translate, and why.

What a case takes from Direct File, and why:

- **as stated**: the filing status, as the return claims it (`files_as_single`,
  `files_as_married_separately`); each filer's day of birth and blindness; whether Direct File
  treats the filer as another's dependent (the claimer must file, or files for more than a refund),
  and the earned income of one it does; living apart from a spouse; the year a surviving spouse's
  spouse died; each member of the household, the day of birth, how long the member lived with the
  filer, and what Direct File makes of the member under section 152, which is not encoded here
  (qualifying child, dependent, a qualifying child for the earned income credit and whether listed
  with a valid SSN); that the filer paid most of the cost of keeping up the home; for the earned
  income credit, the wages, interest, valid SSNs, being someone's qualifying child, and living
  apart from a spouse;
- **assumed at Direct File's figure**, where the law is not encoded here: gross income (its total
  income, line 9), the deductions of sections 221 and 223, educator expenses; section 199A's is
  nothing;
- **expected at Direct File's figure**: adjusted gross income, the standard deduction, taxable
  income, and the tax, which section 3's Tax Table gives under $100,000 (over it the tax is figured
  to the cent and Direct File shows it in whole dollars, so it is expected within $0.50); the head
  of a household and the surviving spouse; and the earned income credit, which section 32(f)'s
  table gives: an amount where Direct File allows one, nothing where only the income is too much
  or too little, and none where the filer is not eligible.

Some answers stand in for what Direct File does not ask: a filer it says is blind is stated as of
20/200 acuity, the most that is blind (section 63(f)(4)); a K-12 educator, as of 900 hours (section
62(d)(1)(A)), with the expenses as for the classroom; a filer who lived all the year in a state it
serves, as having a principal place of abode in the United States for more than half of it. The
members of the household live in the filer's one household. Every scenario of e365f9f is
translated. Not yet expected: the credits but the earned income credit; and a parent's own household
for the head of a household (section 2(b)(1)(B)), which no scenario needs, stops the translation. Where they differ on the law, the Service's reading
is taken as authoritative and encoded (as for when one is 65, in sec63.brac); a difference left
standing is listed, with why, in `tests/test_directfile.py`.
