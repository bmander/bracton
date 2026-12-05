# Direct File's scenarios as Bracton cases

IRS Direct File (github.com/IRS-Public/direct-file, public domain) keeps 161 test scenarios for tax
year 2024 in `direct-file/backend/src/test/resources/scenarios`: each the facts a filer wrote, as
its fact graph keeps them. The repository has no outcomes for them. `Runner.scala` works them out
with Direct File's own fact graph, and `translate.rs` writes a Bracton case for each scenario it can
translate, with those outcomes as what is expected. The cases are in `cases/title26/directfile/`,
and `tests/directfile.rs` runs them.

To make them again (Java 21 and sbt; sbt from its release on GitHub, not Homebrew):

```sh
git clone --depth 1 https://github.com/IRS-Public/direct-file.git    # e365f9f, 2026-06-11
cd direct-file/direct-file/fact-graph-scala
cp .../tools/directfile/Runner.scala jvm/src/main/scala/
sbt "factGraphJVM/runMain Runner $PWD/../backend/src/main/resources/tax OUT $PWD/../backend/src/test/resources/scenarios"
cd .../formalcontracts
cargo run --release -p tools --bin directfile_translate -- .../backend/src/test/resources/scenarios OUT cases/title26/directfile
```

The site's presets, from the cases, are made with:

```sh
cargo run --release -p tools --bin directfile_presets > site/presets.json
```

`Runner.scala` reads the fact dictionary as `XmlProcessor.java` and `FactGraphLoader.java` in
Direct File's backend do, applies a scenario's facts, and writes every derived fact that comes out
complete. `translate.rs` prints what it did not translate, and why.

What a case takes from Direct File, and why:

- **as stated**: the filing status, as the return claims it (`files_as_single`,
  `files_as_married_separately`); each filer's day of birth, blindness and citizenship; the items
  of income (wages and other compensation, interest, the taxable part of pensions, the Alaska
  dividend); living apart from a spouse; the year a surviving spouse's spouse died; each member of
  the household, the day of birth, what the member is to the filer, how long the member lived with
  the filer, citizenship, study, disability, support and gross income as far as Direct File asks
  them, and a release of the claim to a child of parents apart (section 152(e)); that the filer paid
  most of the cost of keeping up the home; what a K-12 educator paid for the work, which section
  162(a) allows and section 62(a)(2)(D) limits; unemployment compensation, less what was repaid;
  social security benefits, as the net of box 5 that Direct File asks (where that is less than
  nothing, as repaid); tax-exempt interest, as a State's bond, since Direct File does not ask
  whose; for the earned income credit, the wages, interest,
  valid SSNs, a qualifying child for it and whether listed with a valid SSN, and living apart from a
  spouse; the interest paid on student loans, which Direct File asks as one amount, and whether
  they are qualified education loans, which it asks in one question with the rest of what it
  requires. With no business, REIT dividends or partnership income stated, section 199A's deduction
  is worked out as nothing;
- **assumed at Direct File's figure**, where the law is not encoded here: the deduction of
  section 223;
- **expected at Direct File's figure**: gross income, adjusted gross income, the standard
  deduction, taxable income, and the tax, which section 3's Tax Table gives under $100,000 (over it
  the tax is figured to the cent and Direct File shows it in whole dollars, so it is expected within
  $0.50); what sections 85 and 86 include (Direct File rounds the part of social security benefits to
  whole dollars, and section 86 does not, so that, gross income, adjusted gross income and taxable
  income are expected to within $0.50 where there are benefits); the deduction of section 221; the head of a household and the surviving spouse; the earned income credit, which section
  32(f)'s table gives: an amount where Direct File allows one, nothing where only the income is too
  much or too little, and none where the filer is not eligible; and for each member, whether a
  qualifying child, and whether a dependent (but not for a member without a TIN, whom Direct File
  does not count, as section 151(e) asks of the exemption and section 152 does not).

Direct File treats a filer as another's dependent on the filer's word that another may claim the
filer, and does not ask who: so that is not stated, section 152 finds no one, and those five cases
are listed as differences in `tests/directfile.rs`.

Some answers stand in for what Direct File does not ask: a filer it says is blind is stated as of
20/200 acuity, the most that is blind (section 63(f)(4)); a K-12 educator, as of 900 hours (section
62(d)(1)(A)), with the expenses as for the classroom; a filer who lived all the year in a state it
serves, as having a principal place of abode in the United States for more than half of it; a
resident alien, as present every day; a full-time student, as for January to April and September;
support the filer provided more than half of, as $501 of $1,000; a member's gross income not less
than $5,050, as that much; the nights a child of parents apart spent with each, as 366 where the
child lived with the filer all the year and 214 where more than half of it, or 100 where the other
parent had more, and the other parent the rest. The
members of the household live in the filer's one household. Every scenario of e365f9f is
translated. Not yet expected: the credits but the earned income credit; and a parent's own household
for the head of a household (section 2(b)(1)(B)), which no scenario needs, stops the translation. Where they differ on the law, the Service's reading
is taken as authoritative and encoded (as for when one is 65, in sec63.brac); a difference left
standing is listed, with why, in `tests/directfile.rs`.
