//! The splinter wand: a rare find with a single spell.

use super::tests::{alone, branch, state};
use super::wand::{Spell, Wand};
use super::web::{self, Button, Knot, No};
use super::*;

const ID: &str = "splinter_wand";

/// You with nothing but one splinter wand, in the second place of the hotbar.
fn with_splinter() -> World {
    let mut w = branch();
    alone(&mut w);
    let kind = w.good_kind(ID);
    w.replace_stack(30, h3_game::items::Stack::of(kind, 1));
    w.with_survival(|s, w| s.number_wands(w));
    w.select_place(1);
    w
}
fn held(w: &World) -> &Wand {
    super::tests::wand(w)
}

#[test]
fn it_has_two_cells_and_construct() {
    let w = with_splinter();
    let kind = web::kind(ID).expect("a kind of wand");
    let web = &held(&w).web;
    assert_eq!(kind.open.len(), 2);
    let knots: Vec<_> = web.cells.iter().flatten().map(|p| p.knot).collect();
    assert_eq!(knots.len(), 2);
    assert!(knots.contains(&Knot::Cast(Button::Left)));
    let line = web::trace(web, kind, Button::Left);
    assert_eq!(line.lines[0].knot, Knot::Spell(Spell::Construct));
    assert_eq!(line.mana, 15.);
}

#[test]
fn its_spell_can_be_another() {
    let kind = web::kind(ID).unwrap();
    let mut web = held(&with_splinter()).web.clone();
    let cell = kind.open.iter().copied();
    let mut cell =
        cell.filter(|&i| web.cells[i as usize].unwrap().knot != Knot::Cast(Button::Left));
    let cell = cell.next().unwrap();
    assert_eq!(web.take(cell), Ok(Knot::Spell(Spell::Construct)));
    let bolt = Knot::Spell(Spell::Bolt);
    assert_eq!(web.put(kind, cell, bolt), Ok(None));
    assert_eq!(web::trace(&web, kind, Button::Left).lines[0].knot, bolt);
    for i in (0..29).filter(|i| !kind.open.contains(i)) {
        assert_eq!(web.put(kind, i, bolt), Err(No::Closed));
    }
}

#[test]
fn it_holds_little_mana() {
    let mut w = with_splinter();
    let kind = web::kind(ID).unwrap();
    assert_eq!(held(&w).mana, 30.);
    let own = w.held().unwrap().own;
    w.survival
        .as_mut()
        .unwrap()
        .wands
        .get_mut(&own)
        .unwrap()
        .mana = 0.;
    for _ in 0..60 {
        w.with_survival(|s, w| s.refill(w, false));
    }
    assert!((held(&w).mana - 1.).abs() < 1e-6, "{}", held(&w).mana);
    for _ in 0..3600 {
        w.with_survival(|s, w| s.refill(w, false));
    }
    assert_eq!(held(&w).mana, 30.);
    // a charm adds as large a part to every wand
    let s = w.survival.as_mut().unwrap();
    s.boons.mana = 1.;
    assert_eq!(s.most_mana(web::kind("twig_wand").unwrap()), 140.);
    assert_eq!(s.most_mana(kind), 42.);
}

#[test]
fn its_construct_completes_the_planned_span() {
    let mut w = with_splinter();
    w.give(w.good_kind("piece_wood"), 4);
    w.player.grounded = true;
    assert!(w.plan_span(false));
    w.with_survival(|s, w| s.tick_pulses(w, true, false));
    let b = w.bridges.last().expect("a branch");
    let long = b.from.dist(&b.to) * w.params.r_meters;
    assert!((long - 8.).abs() < 0.1, "{long}");
}

#[test]
fn each_takes_a_pocket() {
    let mut w = with_splinter();
    assert_eq!(w.give(w.good_kind(ID), 2), 0);
    w.with_survival(|s, w| s.number_wands(w));
    let all = (0..33).filter_map(|i| w.stack_at(i));
    let kind = w.good_kind(ID);
    let mut own: Vec<_> = all
        .filter(|x| x.kind == kind)
        .map(|x| (x.own, x.n))
        .collect();
    own.sort();
    own.dedup();
    assert_eq!(own.len(), 3, "{own:?}");
    assert!(own.iter().all(|x| x.0 != 0 && x.1 == 1));
}

#[test]
fn a_splinter_hides_one_now_and_then() {
    let mut w = branch();
    alone(&mut w);
    let (spot, index) = {
        let all = state(&w).growths.standing();
        let mut all = all.filter(|(_, _, g)| g.what == growths::SPLINTER);
        let (spot, _, g) = all.next().expect("a splinter at your feet");
        (*spot, g.index)
    };
    // the first is guaranteed
    let mut cuts = 0;
    while w.have(ID) == 0 {
        let wood = w.have("piece_heartwood");
        w.engine.now += 1;
        assert!(w.with_survival(|s, w| s.cut(w, spot, index, true)));
        w.survival.as_mut().unwrap().growths.cut.clear();
        assert_eq!(
            w.have(ID) + w.have("piece_heartwood"),
            wood + 1,
            "one or the other"
        );
        cuts += 1;
        assert_eq!(cuts, 1);
    }
    let rate = |w: &mut World| {
        let mut n = 0;
        for _ in 0..4000 {
            w.engine.now += 1;
            n += w.with_survival(|s, w| s.finds_wand(w, spot, index)) as u32;
        }
        f64::from(n) / 4000.
    };
    let start = w.engine.now;
    let later = rate(&mut w);
    assert!((0.135..0.165).contains(&later), "{later}");
    // Losing the last wand must leave every subsequent roll unchanged.
    for i in 0..33 {
        if w.stack_at(i).is_some_and(|x| x.kind == w.good_kind(ID)) {
            let (bag, slot) = goods::slot_of(i).unwrap();
            let bag = w.items.containers.get_mut(bag).unwrap();
            bag.take_from(slot as usize, 1);
        }
    }
    assert_eq!(w.have(ID), 0);
    w.engine.now = start;
    let saved = w.save();
    assert_eq!(rate(&mut w), later);
    w.load(&saved).unwrap();
    // Compare the same sequence of ticks even when the clock rounds on reload.
    w.engine.now = start;
    assert_eq!(rate(&mut w), later);
}

#[test]
fn it_is_saved() {
    let mut w = with_splinter();
    let own = w.held().unwrap().own;
    let wand = w.survival.as_mut().unwrap().wands.get_mut(&own).unwrap();
    wand.web.take(0).unwrap();
    wand.mana = 7.;
    let web = wand.web.clone();
    let saved = w.save();
    w.load(&saved).unwrap();
    assert_eq!(held(&w).web, web);
    assert_eq!(held(&w).mana, 7.);
}

#[test]
fn construct_can_be_made_without_a_splinter_wand() {
    let mut w = branch();
    alone(&mut w);
    let (_, _, at) = super::tests::nearest(&w, "twig");
    super::tests::go_to(&mut w, &at);
    for (id, count) in [
        ("piece_wood", 4),
        ("fibre", 3),
        ("piece_resin", 2),
        ("piece_heartwood", 2),
        ("seed", 1),
        ("sap", 2),
    ] {
        assert_eq!(w.give(w.good_kind(id), count), 0);
    }
    assert_eq!(w.have(ID), 0);
    assert!(!w.craft("graft_construct"));
    assert!(w.craft("grafting"));
    assert!(w.craft("graft_construct"));
    assert_eq!(w.have("graft_construct"), 1);
    for id in ["piece_heartwood", "seed", "sap"] {
        assert_eq!(w.have(id), 0);
    }
}
