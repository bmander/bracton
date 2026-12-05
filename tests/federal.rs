//! Federal overtime, exemption, FICA and deposits against cases written from 29 CFR 778 and 541, the
//! Treasury regulations and IRS Publications 15 and 15-A, by somebody who had not seen the rules.

mod common;
mod support;

use bracton::engine::Model;
use bracton::lang::{self, Expr};
use bracton::num::Num;
use bracton::proof::unmet;
use bracton::values::money;
use common::*;
use std::path::PathBuf;
use std::rc::Rc;
use support::*;

fn cases() -> PathBuf {
    root().join("cases").join("federal")
}

// Examples in part 778 whose pay is below today's minimum wage. 778.107 makes the regular rate no less
// than that, so the figures printed cannot now be right.
const BELOW_THE_MINIMUM: [&str; 13] = ["778-206-1", "778-306a", "778-308b", "778-310", "778-311", "778-313",
                                       "778-322", "778-325", "778-325-fixed-50", "778-326", "778-501",
                                       "778-502c2", "778-502c3"];

#[test]
fn all() {
    let paths = brac_files(&cases());
    assert_eq!(paths.len(), 204);
    let wrong = failing(&paths);
    assert_eq!(wrong.keys().cloned().collect::<std::collections::BTreeSet<_>>(), names(&BELOW_THE_MINIMUM),
               "{:?}", wrong);
}

/// The case as it comes out with no federal minimum wage: what is wrong with it.
fn without_floor(path: &PathBuf) -> Vec<String> {
    let mut program = lang::load(path, None).unwrap_or_else(|e| panic!("{}", e));
    for r in program.rules.iter_mut() {
        if &*r.key.pred == "federal_minimum" {
            if let Some(head) = r.head.as_mut() {
                head.value = Expr::Lit(money(Num::zero()));
            }
        }
    }
    let mut model = Model::plain(Rc::new(program));
    let mut wrong: Vec<String> = model.warnings.iter().map(|w| w.to_string()).collect();
    wrong.extend(unmet(&mut model).into_iter().map(|(_, text)| text));
    wrong
}

#[test]
fn those_agree_without_the_floor() {
    let paths: Vec<PathBuf> = BELOW_THE_MINIMUM.iter().map(|n| cases().join(format!("{}.brac", n))).collect();
    let wrong = parallel(&paths, without_floor);
    let differ: Vec<String> = paths.iter().zip(wrong).filter(|(_, w)| !w.is_empty()).map(|(p, _)| stem(p)).collect();
    assert_eq!(differ, ["778-311"]);       // which prints a rate rounded to the cent
}
