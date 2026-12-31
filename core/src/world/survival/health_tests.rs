//! What grows has health, and breaks when it has none left.

use super::growths::Spot;
use super::tests::{alone, branch, clear_but, go_to, look_at, nearest, notice, state};
use super::wand::{From, Source, Spell};
use super::web::{Button, Numbers};
use super::*;

const SEVER: f64 = 25.0;

fn fresh() -> World {
    let mut w = branch();
    alone(&mut w);
    w
}
fn hit(w: &mut World, (spot, i): (Spot, u8), amount: f64) -> bool {
    w.with_survival(|s, w| s.hit(w, spot, i, amount, false))
}
fn stands(w: &World, (spot, i): (Spot, u8)) -> bool {
    !state(w).growths.is_cut(&spot, i)
}
fn lost(w: &World, (spot, i): (Spot, u8)) -> f64 {
    let hurt = state(w).growths.hurt.get(&(spot, i));
    hurt.map_or(0.0, |h| h.left(w.engine.now))
}
/// Where the middle of a growth is.
fn middle(w: &World, (spot, i): (Spot, u8)) -> Position {
    let patch = state(w).growths.get(&spot).unwrap();
    let g = patch.growths.iter().find(|g| g.index == i).unwrap();
    let f = LocalFrame::new(g.frame, w.params.r_meters);
    f.to_h([0., g.prefab().middle * g.size as f64, 0.])
}
fn cast(w: &mut World, spell: Spell, power: f64, from: From) {
    let source = Source {
        wand: 1,
        button: Button::Left,
        cell: 2,
    };
    let by = Numbers {
        power,
        ..Default::default()
    };
    w.with_survival(|s, w| {
        s.cast_spell(w, spell, &by, &from, source, false);
    });
}

#[test]
fn the_harder_it_is_the_more_hits_it_takes() {
    let mut w = fresh();
    for (id, good, hits) in [
        ("moss_tuft", "moss", 1),
        ("mushrooms", "mushroom", 1),
        ("twig", "piece_wood", 2),
        ("shell", "chitin", 3),
        ("sapling", "piece_wood", 4),
        ("amber", "amber", 2),
    ] {
        let (spot, i, _) = nearest(&w, id);
        let had = w.have(good);
        for n in 1..=hits {
            assert!(stands(&w, (spot, i)) && w.have(good) == had, "{id}: {n}");
            assert!(hit(&mut w, (spot, i), SEVER));
        }
        assert!(!stands(&w, (spot, i)) && w.have(good) > had, "{id}");
        assert_eq!(lost(&w, (spot, i)), 0.0);
        let hits = &state(&w).growths.hits;
        assert!(hits.last().unwrap().broke && hits.iter().filter(|h| h.broke).count() > 0);
    }
    // a splinter gives heartwood or a wand, and only at the fifth
    let (spot, i, _) = nearest(&w, "heartwood");
    for n in 1..=5 {
        assert!(stands(&w, (spot, i)), "splinter: {n}");
        assert_eq!(w.have("piece_heartwood") + w.have("splinter_wand"), 0);
        hit(&mut w, (spot, i), SEVER);
    }
    assert_eq!(w.have("piece_heartwood") + w.have("splinter_wand"), 1);
}

#[test]
fn power_counts() {
    for (power, hits) in [(2.0, 1), (1.0, 2), (0.5, 4)] {
        let mut w = fresh();
        let (spot, i, at) = nearest(&w, "twig");
        go_to(&mut w, &at);
        for n in 1..=hits {
            assert!(stands(&w, (spot, i)), "{power}: {n}");
            cast(&mut w, Spell::Sever, power, From::Wand);
            crate::world::creatures::tests::run(&mut w, 8);
        }
        assert!(!stands(&w, (spot, i)), "{power}");
    }
}

#[test]
fn it_heals_when_left_alone() {
    let mut w = fresh();
    let (spot, i, _) = nearest(&w, "heartwood");
    let it = (spot, i);
    hit(&mut w, it, SEVER);
    w.engine.now += 299;
    assert_eq!(lost(&w, it), 25.0);
    w.engine.now += 301;
    assert!((lost(&w, it) - 15.0).abs() < 0.1, "{}", lost(&w, it));
    // another hit goes on from there, and it waits again
    hit(&mut w, it, SEVER);
    w.engine.now += 200;
    assert!((lost(&w, it) - 40.0).abs() < 0.1, "{}", lost(&w, it));
    w.engine.now += 1500;
    w.with_survival(|s, w| s.growths_and_homes(w));
    assert!(state(&w).growths.hurt.is_empty() && state(&w).growths.hits.is_empty());
    assert!(stands(&w, it));
}

#[test]
fn a_full_pouch_spares_it() {
    let mut w = fresh();
    let (spot, i, _) = nearest(&w, "twig");
    let it = (spot, i);
    w.give(w.good_kind("silk"), 5000);
    assert!(hit(&mut w, it, SEVER));
    for _ in 0..3 {
        assert!(!hit(&mut w, it, SEVER));
        assert_eq!(notice(&w), "The pouch is full");
        assert!(stands(&w, it) && lost(&w, it) == 25.0);
    }
}

#[test]
fn wood_takes_longer() {
    let mut w = fresh();
    let (spot, i, at) = nearest(&w, "twig");
    clear_but(&mut w, Some((spot, i)));
    go_to(&mut w, &at);
    // Wood reaches only 2.2 m from the eyes. Step closer than for Sever.
    for _ in 0..12 {
        w.update(
            TICK_S,
            &FrameInput {
                player: Input {
                    forward: 1.,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
    }
    let to = middle(&w, (spot, i));
    look_at(&mut w, &to);
    for n in 1..=4 {
        assert!(stands(&w, (spot, i)), "{n}");
        assert_eq!(lost(&w, (spot, i)), (n - 1) as f64 * 10.);
        w.with_survival(|s, w| s.strike(w));
    }
    assert!(!stands(&w, (spot, i)));
}

#[test]
fn a_bolt_hits_only_the_contacted_stem() {
    let mut w = fresh();
    let (spot, i, at) = nearest(&w, "heartwood");
    let it = (spot, i);
    clear_but(&mut w, Some((spot, i)));
    go_to(&mut w, &at);
    let target = middle(&w, it);
    look_at(&mut w, &target);
    cast(&mut w, Spell::Bolt, 1.0, From::Wand);
    for _ in 0..30 {
        w.tick_fights();
        if !w.fights.landed.is_empty() {
            break;
        }
    }
    // it doesn't fly through
    let landed = w.fights.landed[0].1;
    let off = landed.dist(&target) * w.params.r_meters;
    assert!(off < 0.6, "{off} m from it");
    assert_eq!(lost(&w, it), 40.0);
    // one that starts in it leaves it
    w.fights.landed.clear();
    let up = scale(&Ground(w.field()).gravity(&target), -1.0);
    let from = From::Place {
        at: target,
        way: snorm(&up),
        on: None,
    };
    cast(&mut w, Spell::Bolt, 1.0, from);
    for _ in 0..5 {
        w.tick_fights();
    }
    assert_eq!(lost(&w, it), 40.0);
}

#[test]
fn an_impulse_leaves_growths_unharmed() {
    let mut w = fresh();
    let (spot, i, at) = nearest(&w, "heartwood");
    let from = From::Place {
        at,
        way: snorm(&scale(&Ground(w.field()).gravity(&at), -1.0)),
        on: None,
    };
    cast(&mut w, Spell::Impulse, 2.0, from);
    assert_eq!(lost(&w, (spot, i)), 0.);
    assert!(state(&w).growths.hurt.is_empty());
}
#[test]
fn it_is_forgotten_with_its_patch() {
    let mut w = fresh();
    let (spot, i, _) = nearest(&w, "twig");
    assert!(hit(&mut w, (spot, i), SEVER));
    w.survival.as_mut().unwrap().growths.forget();
    assert!(!hit(&mut w, (spot, i), SEVER));
    w.engine.now += 3000;
    w.with_survival(|s, w| s.growths_and_homes(w));
    assert!(state(&w).growths.hurt.is_empty());
}

#[test]
fn wounds_are_listed_latest_first() {
    let mut w = fresh();
    let (a, i, _) = nearest(&w, "heartwood");
    let (b, j, _) = nearest(&w, "twig");
    assert!(hit(&mut w, (a, i), 30.));
    w.engine.now += 60;
    assert!(hit(&mut w, (b, j), 10.));
    let wounds = state(&w).growths.wounds(w.now());
    assert_eq!(wounds.len(), 2);
    for (wound, spot, index, since) in [(&wounds[0], b, j, 0.), (&wounds[1], a, i, 1.)] {
        assert_eq!((wound.spot, wound.index), (spot, index));
        assert_eq!((wound.share, wound.since), (0.25, since));
    }
    w.engine.now += 600;
    let wounds = state(&w).growths.wounds(w.now());
    assert_eq!(wounds.len(), 1);
    assert_eq!((wounds[0].spot, wounds[0].index), (a, i));
    w.survival.as_mut().unwrap().growths.forget();
    assert!(state(&w).growths.wounds(w.now()).is_empty());
}

#[test]
fn even_an_unhurt_growth_shakes_when_the_pouch_is_full() {
    let mut w = fresh();
    let (spot, i, _) = nearest(&w, "moss_tuft");
    w.give(w.good_kind("silk"), 5000);
    assert!(!hit(&mut w, (spot, i), SEVER));
    assert!(stands(&w, (spot, i)));
    assert_eq!(lost(&w, (spot, i)), 0.);
    let wounds = state(&w).growths.wounds(w.now());
    assert_eq!(wounds.len(), 1);
    assert_eq!((wounds[0].share, wounds[0].since), (0., 0.));
    w.engine.now += 60;
    assert!(state(&w).growths.wounds(w.now()).is_empty());
}

#[test]
fn splinter_sounds_once_per_hit_and_only_breaks_on_the_last() {
    let mut w = fresh();
    // The test world casts Light during setup, before the first hit.
    w.survival
        .as_mut()
        .unwrap()
        .magic
        .sounds
        .drain()
        .for_each(drop);
    let (spot, i, _) = nearest(&w, "heartwood");
    for n in 1..=5 {
        assert!(hit(&mut w, (spot, i), SEVER));
        let queue = &mut w.survival.as_mut().unwrap().magic.sounds;
        let cues: Vec<_> = queue.drain().map(|(cue, _)| cue).collect();
        let kind = if n == 5 { "break" } else { "damage" };
        assert_eq!(cues, [format!("{kind}/heartwood")]);
        assert_eq!(queue.drain().count(), 0);
    }
}

fn audio(w: &mut World) -> Vec<String> {
    w.drain_sounds().map(|(cue, _)| cue).collect()
}

#[test]
fn audio_status_refresh_is_silent() {
    let mut w = fresh();
    audio(&mut w);
    for spell in [Spell::Sail, Spell::Perception] {
        for expected in [1, 0] {
            cast(&mut w, spell, 1., From::Wand);
            let cues = audio(&mut w);
            assert_eq!(
                cues.iter().filter(|s| *s == "effect_apply").count(),
                expected
            );
        }
    }
}

#[test]
fn audio_flight_ends_on_contact_or_miss() {
    for spell in [Spell::Bolt, Spell::Silk] {
        let mut w = fresh();
        audio(&mut w);
        let (spot, i, at) = nearest(&w, "heartwood");
        clear_but(&mut w, Some((spot, i)));
        go_to(&mut w, &at);
        let target = middle(&w, (spot, i));
        look_at(&mut w, &target);
        cast(&mut w, spell, 1., From::Wand);
        assert_eq!(w.flying_spells().next().unwrap().1, spell == Spell::Silk);
        for _ in 0..30 {
            w.tick_fights();
        }
        assert_eq!(w.flying_spells().count(), 0);
        let hit = if spell == Spell::Silk {
            "silk_hit"
        } else {
            "bolt_hit"
        };
        assert_eq!(audio(&mut w).iter().filter(|s| *s == hit).count(), 1);
        let up = scale(&Ground(w.field()).gravity(&target), -1.);
        let from = From::Place {
            at: target,
            way: snorm(&up),
            on: None,
        };
        w.with_survival(|s, w| {
            let by = Numbers {
                reach: 0.001,
                ..Default::default()
            };
            let source = Source {
                wand: 1,
                button: Button::Left,
                cell: 2,
            };
            s.cast_spell(w, spell, &by, &from, source, false);
        });
        w.tick_fights();
        assert_eq!(w.flying_spells().count(), 0);
        assert!(!audio(&mut w).iter().any(|s| s == hit));
    }
}
