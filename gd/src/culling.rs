//! Hides what the camera can't see. Godot's own culling works on Euclidean boxes and
//! knows nothing of H³, so every mesh carries a hyperbolic ball and we decide.

use crate::meshes::Inst;
use crate::HyperWorld;
use godot::classes::rendering_server::ShadowCastingSetting;
use godot::classes::{RenderingServer, ShaderMaterial};
use godot::prelude::*;
use h3core::cull::{Ball, Frustum};
use h3core::lorentz::*;
use h3core::mesh::{MeshData, MAT_GLOW};
use h3core::tiling::{chart_map, Cell};
use std::collections::HashMap;

/// The view is widened by this fraction, for rounding and for what the camera
/// turns between two frames.
const MARGIN: f64 = 0.02;

pub(crate) struct Culling {
    pub(crate) on: bool,
    /// `cull freeze`: keep judging by this camera (its view and cell).
    frozen: Option<(M4, Cell)>,
    /// The frozen verdict, drawn: green balls are kept, red ones culled.
    balls: Option<(Rid, Rid, Gd<ShaderMaterial>, Cell)>,
    pub(crate) meshes: usize,
    pub(crate) meshes_drawn: usize,
    pub(crate) tris_drawn: usize,
    pub(crate) ms: f64,
}

impl Default for Culling {
    fn default() -> Self {
        Culling {
            on: true,
            frozen: None,
            balls: None,
            meshes: 0,
            meshes_drawn: 0,
            tris_drawn: 0,
            ms: 0.0,
        }
    }
}

impl HyperWorld {
    /// The view everything is judged by, and the cell whose chart it is in.
    fn judge(&self) -> Option<(Frustum, Cell)> {
        if !self.culling.on {
            return None;
        }
        let p = self.camera.as_ref()?.get_camera_projection();
        let (tan_x, tan_y) = (1.0 / p.cols[0].x as f64, 1.0 / p.cols[1].y as f64);
        let (view, cell) = self
            .culling
            .frozen
            .unwrap_or((self.world.view(), self.world.render_cell()));
        let far = self.world.params.sight();
        Some((Frustum::new(&view, tan_x, tan_y, MARGIN, far), cell))
    }

    /// Show the meshes and models that may be on screen, hide the rest.
    pub(crate) fn cull(&mut self) {
        let t0 = std::time::Instant::now();
        let judge = self.judge();
        let mut in_cell: HashMap<Cell, Frustum> = HashMap::new();
        let mut sees = |cell: Cell, ball: &Ball| match &judge {
            None => true,
            Some((f, home)) => in_cell
                .entry(cell)
                .or_insert_with(|| f.in_chart(&chart_map(cell, *home)))
                .visible(ball),
        };
        let mut rs = RenderingServer::singleton();
        let (mut meshes, mut drawn, mut tris) = (0, 0, 0);
        for i in self.insts.values_mut() {
            let show = i.wanted && i.parts.iter().any(|b| sees(i.cell, b));
            meshes += i.wanted as usize;
            if show {
                drawn += 1;
                tris += i.tris;
            }
            if show != i.visible {
                rs.instance_set_visible(i.instance, show);
                i.visible = show;
            }
        }
        for m in self.models.all.values_mut() {
            let r = m.frame.r_meters;
            let at = m.frame.anchor.pos();
            // Klein coordinates: `m.reach` metres are atanh(reach / R) away
            let ball = Ball::new(at.p, (m.reach / r).min(0.999).atanh());
            let show = sees(at.cell, &ball);
            if show != m.shown {
                m.root.set_visible(show);
                m.shown = show;
            }
        }
        let c = &mut self.culling;
        (c.meshes, c.meshes_drawn, c.tris_drawn) = (meshes, drawn, tris);
        c.ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Some((_, _, mat, cell)) = &mut c.balls {
            crate::meshes::set_matrix(mat, &self.world.chart_to_player(*cell));
        }
    }

    /// The console's `cull` command.
    pub(crate) fn cull_command(&mut self, args: &[&str]) -> String {
        match args {
            [] => {}
            ["on"] => self.culling.on = true,
            ["off"] => self.culling.on = false,
            ["freeze"] => {
                self.culling.on = true;
                self.culling.frozen = Some((self.world.view(), self.world.render_cell()));
                self.draw_balls();
            }
            ["thaw"] => {
                self.culling.frozen = None;
                self.free_balls();
            }
            _ => return "error: usage: cull [on | off | freeze | thaw]".to_string(),
        }
        self.cull();
        let c = &self.culling;
        format!(
            "culling {}: {} of {} meshes, {:.2}M triangles drawn, {:.2} ms",
            match (c.on, c.frozen.is_some()) {
                (false, _) => "off",
                (_, true) => "frozen",
                _ => "on",
            },
            c.meshes_drawn,
            c.meshes,
            c.tris_drawn as f64 / 1e6,
            c.ms
        )
    }

    pub(crate) fn free_balls(&mut self) {
        if let Some((mesh, inst, _, _)) = self.culling.balls.take() {
            let mut rs = RenderingServer::singleton();
            rs.free_rid(inst);
            rs.free_rid(mesh);
        }
    }

    fn draw_balls(&mut self) {
        self.free_balls();
        let Some((view, home)) = self.judge() else {
            return;
        };
        let mut data = MeshData::default();
        let wanted = |i: &&Inst| i.wanted;
        for i in self.insts.values().filter(wanted) {
            let home = chart_map(i.cell, home);
            for part in &i.parts {
                let ball = Ball::new(home.apply(&part.center), part.radius());
                let color = if view.visible(&ball) {
                    [0.3, 1.0, 0.4]
                } else {
                    [1.0, 0.25, 0.2]
                };
                rings(&mut data, &ball.center, ball.radius(), color);
            }
        }
        let scenario = self.base().get_world_3d().map(|w| w.get_scenario());
        let (Some(scenario), Some(mat)) = (scenario, self.new_material()) else {
            return;
        };
        let mesh = self.make_mesh(&data, true);
        let mut rs = RenderingServer::singleton();
        let inst = rs.instance_create2(mesh, scenario);
        let big = 1.0e7;
        rs.instance_set_custom_aabb(
            inst,
            Aabb::new(Vector3::splat(-big), Vector3::splat(2.0 * big)),
        );
        rs.instance_geometry_set_cast_shadows_setting(inst, ShadowCastingSetting::OFF);
        rs.instance_geometry_set_material_override(inst, mat.get_rid());
        self.culling.balls = Some((mesh, inst, mat, home));
    }
}

/// Three great circles of a ball, as thin triangles for a line mesh.
fn rings(m: &mut MeshData, c: &V4, r: f64, color: [f32; 3]) {
    const N: i32 = 16;
    let axes = complete_basis(c, &[]);
    for k in 0..3 {
        let (a, b) = (axes[k], axes[(k + 1) % 3]);
        let first = m.pos.len() as i32;
        for i in 0..N {
            let t = std::f64::consts::TAU * i as f64 / N as f64;
            let d = add(&scale(&a, t.cos()), &scale(&b, t.sin()));
            let p = exp_map(c, &d, r);
            m.vert(&p, &snorm(&tangent_at(&p, &d)), color, [0.0, 0.0, MAT_GLOW]);
        }
        for i in 0..N {
            let (p, q) = (first + i, first + (i + 1) % N);
            m.idx.extend_from_slice(&[p, q, q]);
        }
    }
}
