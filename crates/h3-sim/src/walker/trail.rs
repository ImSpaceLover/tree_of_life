//! The way a long body came. Its segments follow the head along it, so they pass where
//! the head passed: round a twig, down into a pit and out again.

use super::*;
use std::collections::VecDeque;

/// How far apart (m) the way is remembered.
const CRUMB: f64 = 0.1;
/// How many crumbs a tick looks whether the ground is still under them.
const CHECKS: usize = 6;
/// Off the ground by less than this (m) is on it.
const ON: f64 = 0.04;

#[derive(Clone, Debug)]
struct Crumb {
    at: LocalFrame,
    /// To the next newer one (m).
    gap: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Trail {
    /// Newest first.
    crumbs: VecDeque<Crumb>,
    checked: usize,
}

fn apart(a: &LocalFrame, b: &LocalFrame) -> f64 {
    a.anchor.pos().dist(&b.anchor.pos()) * a.r_meters
}

impl Trail {
    /// As if it had come to `head` straight from behind.
    pub(super) fn straight(
        q: &(impl TerrainQuery + ?Sized),
        head: &LocalFrame,
        length: f64,
    ) -> Trail {
        let mut f = *head;
        let n = (length / CRUMB).ceil() as usize + 2;
        let way = (0..n).map(|_| {
            f.step([0.0, 0.0, CRUMB]);
            f = on_ground(q, &f).unwrap_or(f);
            f
        });
        Trail::through(head, way)
    }

    /// Through these places, the nearest to `head` first.
    pub(super) fn through(head: &LocalFrame, way: impl Iterator<Item = LocalFrame>) -> Trail {
        let mut t = Trail::default();
        let mut last = *head;
        for at in way {
            let gap = apart(&last, &at);
            t.crumbs.push_back(Crumb { at, gap });
            last = at;
        }
        t
    }

    pub(super) fn set_scale(&mut self, r_meters: f64) {
        for c in &mut self.crumbs {
            c.gap *= r_meters / c.at.r_meters;
            c.at.r_meters = r_meters;
        }
    }

    /// The head is at `head` now. What is more than `length` metres behind is forgotten.
    pub(super) fn follow(&mut self, head: &LocalFrame, length: f64) {
        let Some(first) = self.crumbs.front_mut() else {
            return;
        };
        first.gap = apart(head, &first.at);
        if first.gap >= CRUMB {
            self.crumbs.push_front(Crumb {
                at: *head,
                gap: 0.0,
            });
        }
        let mut far = 0.0;
        let enough = self.crumbs.iter().position(|c| {
            far += c.gap;
            far > length + CRUMB
        });
        if let Some(n) = enough {
            self.crumbs.truncate(n + 1);
        }
    }

    /// Ground dug away from under it, or filled in: that part of the way sinks or rises
    /// to what is there now.
    pub(super) fn settle(&mut self, q: &(impl TerrainQuery + ?Sized)) {
        for _ in 0..CHECKS.min(self.crumbs.len()) {
            self.checked = (self.checked + 1) % self.crumbs.len();
            let i = self.checked;
            let f = self.crumbs[i].at;
            let Some(off) = q.sample(&f.anchor.pos()).map(|d| d * f.r_meters) else {
                continue;
            };
            if off.abs() < ON {
                continue;
            }
            let Some(up) = up_at(q, &f) else { continue };
            let by = off.abs().min((0.3 * off.abs()).clamp(0.06, 0.5));
            let ahead = f.dir_to_h([0.0, 0.0, -1.0]);
            let mut f = LocalFrame::upright(f.anchor.pos(), &f.dir_to_h(up), &ahead, f.r_meters);
            f.step([0.0, -by.copysign(off), 0.0]);
            self.crumbs[i].at = f;
            if i > 0 {
                self.crumbs[i].gap = apart(&self.crumbs[i - 1].at, &f);
            }
            if let Some(older) = self.crumbs.get_mut(i + 1) {
                older.gap = apart(&f, &older.at);
            }
        }
    }

    /// The places 1, 2, ... `n` times `every` metres behind the first of `ahead`, which
    /// leads to the newest crumb.
    pub(super) fn behind(&self, ahead: &[LocalFrame], every: f64, n: usize) -> Vec<LocalFrame> {
        let mut out = Vec::with_capacity(n);
        let mut last = ahead[0];
        let mut far = 0.0;
        // known gaps are between crumbs only
        let lead = ahead[1..].iter().map(|f| (f, None));
        let mut first = true;
        let crumbs = self.crumbs.iter().map(|c| {
            let gap = (!std::mem::take(&mut first)).then_some(c.gap);
            (&c.at, gap)
        });
        for (f, gap) in lead.chain(crumbs) {
            let gap = gap.unwrap_or_else(|| apart(&last, f));
            while out.len() < n && far + gap >= every * (out.len() + 1) as f64 {
                let k = (every * (out.len() + 1) as f64 - far) / gap;
                out.push(LocalFrame::new(
                    last.anchor.between(&f.anchor, k),
                    f.r_meters,
                ));
            }
            if out.len() == n {
                return out;
            }
            far += gap;
            last = *f;
        }
        while out.len() < n {
            let mut f = last;
            f.step([0.0, 0.0, every * (out.len() + 1) as f64 - far]);
            out.push(f);
        }
        out
    }
}
