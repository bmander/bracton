# Bracton

<https://bmander.github.io/bracton>

A language for who owes whom what: records and rules go in; what each party owes, with the proof, comes out.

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

Rust, stable; nothing else. More: [overview](docs/overview.md), [design](who-owes-whom.md). [MIT](LICENSE).
