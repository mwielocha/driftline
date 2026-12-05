//! The jump, seen from the ship: before it, space round the ship falls in
//! on itself as the drive bends it. Stars slide in towards the middle of
//! the view, stretched round a growing ring of light, a black horizon
//! opens at the centre, and everything is drawn into that point until it
//! whites out. The ship jumps behind the flash, and in the new system the
//! same happens backwards: space unfolds out of the point.
//!
//! The effect is a full-screen shader (assets/shaders/jump_lens.wgsl)
//! after the scene is drawn: a gravitational lens at the middle of the
//! screen.

use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::prelude::*;
use bevy::render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType};
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;

/// real seconds of the fall before the jump, and of the unfolding after
pub const COLLAPSE_SECS: f32 = 4.0;
pub const EMERGE_SECS: f32 = 3.0;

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
    Emerge,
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
    seq.t += time.delta_secs();
    // how far in the fall is: 0 nothing, 1 the jump
    let s = match seq.stage {
        Stage::Idle => 0.0,
        // speeding up into the jump...
        Stage::Collapse(_) => (seq.t / COLLAPSE_SECS).min(1.0).powf(2.2),
        // ...and slowing down out of it
        Stage::Emerge => {
            if seq.t >= EMERGE_SECS {
                seq.stage = Stage::Idle;
                0.0
            } else {
                (1.0 - seq.t / EMERGE_SECS).powf(2.2)
            }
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
