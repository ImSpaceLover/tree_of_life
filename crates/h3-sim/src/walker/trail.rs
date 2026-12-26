//! The way a long body came. Its segments follow the head along it, so they pass where
//! the head passed: round a twig, down into a pit and out again.

use super::*;
use std::collections::VecDeque;

/// How far apart (m) the way is remembered.
const CRUMB: f64 = 0.1;
/// How many crumbs a tick looks whether the ground is still under them, while it is.
const CHECKS: usize = 6;
/// How fast they go to the ground: this share of the way a tick, but at least and at most
/// so much (m). About as fast as the head does, or the body tears.
const SINK: (f64, f64, f64) = (0.18, 0.01, 0.2);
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
    /// Some of it was off the ground when last looked at.
    astir: bool,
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
    /// to what is there now. All of it moves together, or it would get jagged, and the body
    /// that hangs on it by distance would twitch.
    pub(super) fn settle(&mut self, q: &(impl TerrainQuery + ?Sized)) {
        let all = self.crumbs.len();
        let looks = if self.astir { all } else { CHECKS.min(all) };
        self.astir = false;
        for _ in 0..looks {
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
            self.astir = true;
            let (share, least, most) = SINK;
            let by = off.abs().min((share * off.abs()).clamp(least, most));
            let ahead = f.dir_to_h([0.0, 0.0, -1.0]);
            let mut f = LocalFrame::upright(f.anchor.pos(), &f.dir_to_h(up), &ahead, f.r_meters);
            f.step([0.0, -by.copysign(off), 0.0]);
            self.crumbs[i].at = f;
        }
        if self.astir {
            self.even_out();
        }
    }

    /// Crumbs that moved are strewn anew: one more where two got far apart, as over a hole
    /// whose walls drew them to both sides, and one less where they crowd.
    fn even_out(&mut self) {
        let old = std::mem::take(&mut self.crumbs);
        let last = old.len().saturating_sub(1);
        for (i, mut c) in old.into_iter().enumerate() {
            if let Some(newer) = self.crumbs.back().map(|n| n.at) {
                c.gap = apart(&newer, &c.at);
                if c.gap < 0.3 * CRUMB && i < last {
                    continue;
                }
                if c.gap > 2.0 * CRUMB {
                    c.gap *= 0.5;
                    let half = newer.anchor.between(&c.at.anchor, 0.5);
                    self.crumbs.push_back(Crumb {
                        at: LocalFrame::new(half, newer.r_meters),
                        gap: c.gap,
                    });
                }
            }
            self.crumbs.push_back(c);
        }
    }

    /// The way got shorter than the `length` metres of the body, which happens where it
    /// sinks towards a branch: it goes on over the ground behind.
    pub(super) fn reach(&mut self, q: &(impl TerrainQuery + ?Sized), length: f64) {
        let mut far: f64 = self.crumbs.iter().map(|c| c.gap).sum();
        while far < length {
            let Some(last) = self.crumbs.back().map(|c| c.at) else {
                return;
            };
            let mut f = last;
            f.step([0.0, 0.0, CRUMB]);
            let at = on_ground(q, &f).unwrap_or(f);
            // where there is no way on, it still has to end
            let gap = apart(&last, &at).max(0.1 * CRUMB);
            self.crumbs.push_back(Crumb { at, gap });
            far += gap;
        }
    }

    /// Whether all of it lay on the ground when last looked at.
    #[cfg(test)]
    pub(super) fn is_still(&self) -> bool {
        !self.astir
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
