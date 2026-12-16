# Bracton

<https://bractonlang.org>

A formal rule language for obligations.

Title 26 of the U.S. Code, the Internal Revenue Code, is being encoded in it: every page of the 2024
edition, beside its encoding, is at [bractonlang.org/irs](https://bractonlang.org/irs/).
State and county tax codes are also being encoded alongside their official pages, starting with
Washington (Titles 82, 82A, 83, and 84 RCW) at [bractonlang.org/state/wa](https://bractonlang.org/state/wa/)
and King County (Titles 4 and 4A KCC) at [bractonlang.org/county/king](https://bractonlang.org/county/king/).

```bracton
rule 1 "a parcel delivered is paid $5 within a week"
    owes(S, C, :carriage, Day) = $5  due Day + 7
    when
        delivered(S, C, Day)

event delivered(corner_shop, quick_bikes, 2026-03-02) on 2026-03-02 attested by quick_bikes
```

```
corner_shop owes quick_bikes $5.00 for carriage, 2026-03-02, due 2026-03-09
  owes(corner_shop, quick_bikes, carriage, 2026-03-02) = $5.00    delivery/1
      “a parcel delivered is paid $5 within a week”
    delivered(corner_shop, quick_bikes, 2026-03-02)    [attested by quick_bikes, 2026-03-02]
```

That is step 1 of the [primer](primer.md), less its declarations. To run a fuller one:

```sh
cargo run --release -- explain examples/ana/ledger.brac
```

[Language overview](docs/overview.md)
[Project design](who-owes-whom.md)
