//! IRS Direct File's test scenarios, translated by tools/directfile/translate.rs, against what
//! Direct File's own fact graph works out for them.

mod common;
mod support;

use common::*;
use std::collections::BTreeSet;
use support::*;

// Direct File treats a filer as another's dependent on the filer's word that another may claim the
// filer. Section 152 asks who the other is, and what each is to the other, which Direct File does
// not ask; with nothing to go on it finds no one, and the filer has the whole standard deduction
// (and, where section 152(b)(1) would leave the filer no dependents, has them). With the ages and
// incomes stated, most of these filers could be no one's dependent: no qualifying child at their
// age, nor a qualifying relative with their gross income.
const KNOWN_DIFFERENCES: [&str; 5] = ["hoh-20k", "HOH-32k-EITC", "ny-rejected-0126", "single-10k-eitc-qcs-without-ssn",
                                      "single-can-be-claimed-no-job-est-payments-pay-later-didnt-file-last-year"];

#[test]
fn all() {
    let paths = brac_files(&root().join("cases").join("title26").join("directfile"));
    assert_eq!(paths.len(), 161);
    let wrong = failing(&paths);
    let unexpected: Vec<_> = wrong.iter().filter(|(stem, _)| !KNOWN_DIFFERENCES.contains(&stem.as_str())).collect();
    assert_eq!(wrong.keys().cloned().collect::<BTreeSet<_>>(), names(&KNOWN_DIFFERENCES), "{:?}", unexpected);
}
