//! Ripe fruits are hot: they burn whoever comes near, you and creatures alike. Plants and
//! stations don't mind, and fruits that aren't ripe and flowers are harmless.

use super::creatures::MAX_TURN;
use super::*;
use h3_sim::walker::{Order, Walker};

/// How near (m) to the skin of a fruit it begins to hurt.
pub(super) const HOT_M: f64 = 15.0;
/// How much health a second it takes there, and at a touch.
const HURTS: (f64, f64) = (3.0, 25.0);
/// So far (m) from the middle of your body you touch something.
const TOUCH_M: f64 = 1.0;

impl World {
    /// How much health a second the heat takes from someone at `at`.
    pub(super) fn heat(&self, at: &Position) -> f64 {
        let (c, m) = locate(at.cell, &at.p);
        let Some(f) = self.snap.fields.get(&c) else {
            return 0.0;
        };
        let far = f.to_ripe(&m.apply(&at.p)) * self.params.r_meters - TOUCH_M;
        if far >= HOT_M {
            return 0.0;
        }
        let near = 1.0 - far.max(0.0) / HOT_M;
        HURTS.0 + (HURTS.1 - HURTS.0) * near
    }

    /// One tick of it, for everyone who is awake.
    pub(super) fn tick_heat(&mut self) {
        let mut burnt = vec![];
        let you = self.engine.body;
        // the currents of old trees lead from fruit to fruit: they carry you past unharmed
        let carried = self.survival.as_ref().is_some_and(|s| s.is_carried());
        if !self.is_dead() && !carried {
            burnt.push((you, self.heat(&self.body_pos())));
        }
        self.engine.store.each_active(|e, at| {
            if self.engine.store.kind(e).and_then(Kind::of).is_some() {
                burnt.push((e, self.heat(&at)));
            }
        });
        for (e, heat) in burnt.into_iter().filter(|b| b.1 > 0.0) {
            self.hurt(e, heat * TICK_S);
        }
    }

    /// A creature where it is hot turns around instead of going where it is hotter.
    pub(super) fn shy_of_heat(&self, w: &Walker, kind: &Kind, order: Order) -> Order {
        let at = |ahead: f64| self.heat(&w.frame.to_h([0.0, kind.middle, -ahead]));
        let here = at(0.0);
        if here == 0.0 || order.ahead <= 0.0 || at(1.0) <= here {
            return order;
        }
        let turn = if order.turn < 0.0 {
            -MAX_TURN
        } else {
            MAX_TURN
        };
        Order {
            ahead: 0.0,
            turn,
            ..order
        }
    }
}
