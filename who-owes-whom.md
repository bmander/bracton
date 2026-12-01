# Who owes whom what

A formal system that takes the records of what happened and the rules that apply, and works out
what each party owes, with the reasoning that says so.

Proposed by Claude, as a first example. The claims the account scores are in
[`who-owes-whom.toml`](who-owes-whom.toml). Every share and the cost there are guesses.

## The work it is aimed at

A large part of paid work makes nothing. It keeps track of obligations: what was delivered, what
was agreed, which rule applies, what is therefore owed, whether it was paid. Bookkeeping, billing,
payroll, claims, tax returns, benefit applications and most of compliance are this.

As the account stood on 1 December 2026, the proposal claims parts of 22 work activities:

| | |
|---|---|
| Hours a year | 11.1 billion |
| Of them paid | 9.7 billion, 5.3% of all paid hours behind needs |
| Of them unpaid, at home | 1.4 billion: households keeping their own accounts |
| Full-time jobs in the paid hours | 4.7 million |

The largest claims:

| Work activity | Share claimed | Hours a year |
|---|---|---|
| Maintain sales or financial records | all | 2.2 billion |
| Execute financial transactions | all | 1.7 billion |
| Maintain operational records | half | 1.2 billion |
| Determine values or prices of goods or services | half | 0.9 billion |
| Monitor financial data or activities | all | 0.6 billion |
| Perform administrative or clerical activities | half | 0.6 billion |
| Reconcile financial data | all | 0.5 billion |
| Collect fares or payments | half | 0.5 billion |

The hours are net of the part the account already counts as open to existing software, which is
half of several of these activities.

## The system

Three parts.

**Facts.** A ledger of events: hours worked, goods delivered, treatments given, payments made.
Each event has a type, a date, the parties to it, and the party who attests that it happened.

**Rules.** Contracts, tax law, benefit rules, price schedules and billing codes, all written in one
formal language. A contract is a private set of rules and a statute is a public one. The language
has to carry what legal text carries:

- a general rule with exceptions, and exceptions to those;
- definitions that other rules lean on;
- the dates between which a rule is in force;
- who may create, change or release an obligation.

**Derivation.** An engine that applies the rules to the facts and gives the obligations that
follow. An obligation names a debtor, a creditor, what is owed, how much, and by when. Each comes
with a proof: the clauses and the facts it rests on, in order.

The state of the system is the set of obligations outstanding. Everything now prepared by hand is
a view of it:

| Document | What it is in the system |
|---|---|
| Invoice | A claim that an obligation exists, with its proof |
| Payment | An event that discharges an obligation |
| Tax return | The obligations of one party to one creditor for one period |
| Benefit decision | An obligation of the state, derived from a person's facts |
| Reconciliation | Two parties comparing their derivations |
| Audit | Checking that the facts are attested and the proofs hold |

When two parties disagree, the proofs differ at some step, and that step is either a fact or the
reading of a clause. The dispute is about that step and nothing else.

## A small example

The notation is made up for illustration.

```
facts
  contract(ana, acme, 2026-01-05):  wage = $30 an hour, paid weekly
  worked(ana, acme, week of 2026-11-02):  46 hours
                                          attested by acme's time clock, and by ana

rules
  contract clause 2          an hour worked is owed at the wage
  29 U.S.C. 207(a)(1)        hours over 40 in a workweek are owed at 1.5 times the regular rate
  29 U.S.C. 213              unless the employee is exempt

derived
  acme owes ana $1,470 for the week of 2026-11-02, due on the regular payday
    40 hours at $30          clause 2
     6 hours at $45          207(a)(1)
    exempt?  no              a judgment: answered by acme's payroll officer on 2026-01-05,
                             open to challenge by ana
```

The last line is the important one. Whether a worker is exempt cannot be computed from the text.
The system does not pretend to. It stops, asks a named person, and records the answer as a fact
with an author, so that a different answer gives a different, equally explicit, result.

## How it would be checked

Against settled cases: audited accounts, adjudicated claims, assessed returns, decided disputes.
For each one the system is given the facts and the rules in force, and its answer is compared with
the one that stood. A case it gets wrong points to a rule written wrongly or a judgment it did not
ask for.

The same cases are the tests for every rule added later.

## What exists already

The parts exist. They have not been joined across domains.

- **Statutes as code.** France computes its income tax from rules written in a formal language,
  M, in use since 1990; Mlang is an open compiler for it. Catala (2021) is a language built for
  statutes on prioritized default logic, the logic of a rule with exceptions, and has been used on
  sections of the U.S. tax code and the whole of the French family benefits. OpenFisca and
  PolicyEngine encode tax and benefit rules for several countries. The British Nationality Act
  was written as a logic program in 1986.
- **A tax return as a graph of facts.** The U.S. Internal Revenue Service built Direct File on a
  "Fact Graph" that reasons about a partly completed return, and published the code in 2025.
- **Contracts as code.** Peyton Jones, Eber and Seward (2000) gave a small set of combinators from
  which financial contracts can be built and valued. The derivatives industry maintains a shared
  formal model of its contracts.
- **Accounting as events.** McCarthy's resources-events-agents model (1982) keeps the economic
  events themselves and derives the ledgers from them, which is the facts layer here.

## What is hard

- **Words that cannot be computed.** "Reasonable", "ordinary and necessary", "medically
  necessary". The system is formal up to these judgments and not through them.
- **Facts.** Much of the labour is in establishing what happened, not in calculating from it. A
  derivation is only as good as its attested events.
- **Authority.** An encoding of a statute is someone's reading of it until a legislature or a
  court adopts it.
- **Volume.** Federal and state tax law, thousands of benefit schemes, and private contracts
  without number.
- **Incentives.** Some parties earn their living from the friction, and some rules are
  complicated on purpose.
- **Adoption.** An obligation has two sides. The system is worth little to one party until the
  other uses it too.

## Where language models fit

Reading and reckoning are different jobs.

- **Models read.** They draft formal rules from legal text, and extract events from invoices,
  timesheets and records. People check the drafts against the settled cases.
- **The engine reckons.** Its derivations are the same every time and can be audited step by
  step, which a model's answers cannot.

This is why the cost may be far below what writing the rules by hand would take.

## A first step

One domain with public rules and public settled cases: payroll and income tax for one U.S. state.
The rules are published, the federal part has an open reference in the Fact Graph, and tax court
decisions and worked examples from the revenue services are the test cases.

Medical billing is larger and more painful, but its rules are private contracts between insurers
and providers, so it comes later.

## What it would cost

Ten million hours, about five thousand person-years. This is a guess at the order of magnitude:
the size of a large body of rules written out formally.

## What the account says

If it works, and at that cost:

| | Years of healthy life a year |
|---|---|
| The hours given back, the jobs kept | 545,000 |
| The same, the jobs lost | −716,000 |
| For each thousand hours of cost, the jobs kept | 54 |

Almost all of the hours are paid work. So what the proposal is worth turns on what the people in
those 4.7 million jobs do next, more than for any other proposal in the account.

The account does not count what cheaper reckoning would make possible: arrangements that are not
worth their paperwork today, such as small producers selling under rules they cannot now afford
to comply with.

## Sources

- Denis Merigoux, Nicolas Chataing and Jonathan Protzenko, [Catala: a programming language for the law](https://arxiv.org/abs/2103.03198), Proceedings of the ACM on Programming Languages (ICFP), 2021.
- Denis Merigoux, Raphaël Monat and Jonathan Protzenko, [A modern compiler for the French tax code](https://arxiv.org/abs/2011.07966), 2021; the compiler is at [MLanguage/mlang](https://github.com/MLanguage/mlang).
- U.S. Internal Revenue Service, [Direct File](https://github.com/IRS-Public/direct-file), source code, 2025.
- Simon Peyton Jones, Jean-Marc Eber and Julian Seward, [Composing contracts: an adventure in financial engineering](https://www.microsoft.com/en-us/research/publication/composing-contracts-an-adventure-in-financial-engineering/), ICFP, 2000.
- William E. McCarthy, The REA accounting model: a generalized framework for accounting systems in a shared data environment, The Accounting Review 57(3), 1982.
- M. J. Sergot, F. Sadri, R. A. Kowalski, F. Kriwaczek, P. Hammond and H. T. Cory, The British Nationality Act as a logic program, Communications of the ACM 29(5), 1986.
- Fair Labor Standards Act, 29 U.S.C. 207(a)(1) and 213.

The first four were checked against their pages on 1 December 2026. The last three, with
OpenFisca, PolicyEngine and the derivatives industry's shared model, are cited from memory.
