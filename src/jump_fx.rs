//! The jump, seen from the ship: before it, space round the ship falls in
//! on itself as the drive bends it. Stars slide in towards the middle of
//! the view, stretched round a growing ring of light, a black horizon
//! opens at the centre, and everything is drawn into that point until it
//! whites out. The ship jumps at the flash, and the view cuts to the new
//! system, the ship facing its star: the star comes rushing in from far
//! off, a point growing to a big disc at the middle of the screen, fast
//! at first and braking, then easing back to the size it is where the
//! ship came out (player.rs draws it further off than it is, closing in).
//!
//! The effect is a full-screen shader (assets/shaders/jump_lens.wgsl)
//! after the scene is drawn: a gravitational lens at the middle of the
//! screen.

use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::prelude::*;
use bevy::render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType};
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;

/// real seconds of the fall before the jump, and of the star's arrival
pub const COLLAPSE_SECS: f32 = 4.0;
pub const ARRIVE_SECS: f32 = 3.4;
/// of the arrival: the rush in, then the hold close by (the rest the
/// star easing back to where it is)
const RUSH_SECS: f32 = 1.6;
const HOLD_SECS: f32 = 0.5;
/// the star starts this many times further off than where it comes in to
const ARRIVE_FROM: f64 = 300.0;
/// how big the star comes in to: its radius this far across the view
/// (in radians), when it is smaller than that where it is
pub const ARRIVE_ANGLE: f64 = 0.08;

/// The lens, on the ship's camera.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType)]
#[extract_app(RenderApp)]
pub struct JumpLens {
    strength: f32,
    zoom: f32,
    flash: f32,
    aspect: f32,
    twist: f32,
}

impl Default for JumpLens {
    fn default() -> Self {
        JumpLens {
            strength: 0.0,
            zoom: 1.0,
            flash: 0.0,
            aspect: 1.6,
            twist: 0.0,
        }
    }
}

impl FullscreenMaterial for JumpLens {
    fn fragment_shader() -> ShaderRef {
        "shaders/jump_lens.wgsl".into()
    }

    // After the bloom (so the lens bends the glows too), before the
    // tonemapping. Left unordered against the bloom, the two took turns
    // from frame to frame and the picture flickered.
    fn schedule_configs(
        system: bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::BoxedSystem>,
    ) -> bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::BoxedSystem> {
        system
            .in_set(bevy::core_pipeline::Core3dSystems::PostProcess)
            .after(bevy::post_process::bloom::bloom)
            .before(bevy::core_pipeline::tonemapping::tonemapping)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Stage {
    #[default]
    Idle,
    /// falling in, to jump to the system when it ends
    Collapse(usize),
    /// in the new system, the star rushing in
    Arrive,
}

/// Where the jump sequence is.
#[derive(Resource, Default)]
pub struct JumpSeq {
    pub stage: Stage,
    /// real seconds into the stage
    pub t: f32,
}

impl JumpSeq {
    pub fn busy(&self) -> bool {
        self.stage != Stage::Idle
    }
    /// While the star arrives: how many times further off than it is to
    /// draw it, `near` the factor that brings it in to a big disc (1 when
    /// it is that big already). Its distance falls geometrically, the rate
    /// easing off, so it comes in at a tremendous speed and brakes, close
    /// and big; holds; then eases back to where it really is.
    pub fn star_distance_factor(&self, near: f64) -> f64 {
        match self.stage {
            Stage::Arrive => {
                let near = near.clamp(1e-6, 1.0);
                if self.t < RUSH_SECS {
                    let u = (self.t / RUSH_SECS).clamp(0.0, 1.0) as f64;
                    let k = 1.0 - (1.0 - u).powi(3);
                    near * ARRIVE_FROM.powf(1.0 - k)
                } else {
                    let span = (ARRIVE_SECS - RUSH_SECS - HOLD_SECS).max(1e-3);
                    let u = ((self.t - RUSH_SECS - HOLD_SECS) / span).clamp(0.0, 1.0) as f64;
                    let k = u * u * (3.0 - 2.0 * u);
                    near.powf(1.0 - k)
                }
            }
            _ => 1.0,
        }
    }

    /// the system to jump to, once the fall is complete
    pub fn ready(&self) -> Option<usize> {
        match self.stage {
            Stage::Collapse(dest) if self.t >= COLLAPSE_SECS => Some(dest),
            _ => None,
        }
    }
}

/// Run the sequence's clock and set the lens.
pub fn animate(
    time: Res<Time>,
    mut seq: ResMut<JumpSeq>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut lens: Single<&mut JumpLens>,
) {
    // (a frame counts for at most a thirtieth of a second: the one that
    // loads the new system takes a while, and would eat the arrival)
    seq.t += time.delta_secs().min(1.0 / 30.0);
    // how far in the fall is: 0 nothing, 1 the jump
    let s = match seq.stage {
        Stage::Idle => 0.0,
        // speeding up into the jump
        Stage::Collapse(_) => (seq.t / COLLAPSE_SECS).min(1.0).powf(2.2),
        // the star arriving (player.rs moves it): no lens
        Stage::Arrive => {
            if seq.t >= ARRIVE_SECS {
                seq.stage = Stage::Idle;
            }
            0.0
        }
    };
    let size = window.size();
    lens.aspect = size.x / size.y.max(1.0);
    // the lens grows first, then everything is drawn in, then the flash
    lens.strength = s.powf(1.2);
    lens.zoom = 1.0 + 9.0 * s.powf(2.5);
    lens.flash = ((s - 0.88) / 0.12).clamp(0.0, 1.0).powi(2);
    // the swirl winds up as space falls in, and unwinds as it opens out
    lens.twist = 9.0 * s.powf(1.6);
}
