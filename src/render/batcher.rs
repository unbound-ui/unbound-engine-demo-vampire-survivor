use crate::contracts::{
    EnemyKind, GamePhase, ParticleSnapshot, ProjectileSnapshot, RenderEntityKind,
    RenderEntitySnapshot, RenderSceneSnapshot, TelegraphRingSnapshot, Vec3, WeaponKind,
};
use unbound_3d_core::{Aabb, CameraState, LightingConfig, MeshData, PbrVertex, Submesh};
use unbound_3d_host::Viewport3DHostController;

use unbound_engine::render::SceneRenderer;
use unbound_engine::render::geometry::{
    append_aligned_prism, append_cylinder, append_octahedron, append_oriented_box, append_pyramid,
    append_ring,
};
use unbound_engine::render::{FollowCameraConfig, FollowCameraRig};

use crate::render::materials::{
    HIT_FLASH_MATERIAL_THRESHOLD, MaterialPalette, MaterialSlot, apply_hit_flash_tint,
    is_enemy_projectile, linear_to_srgb, sanitize_linear_color, survivor_lighting_config,
};
use crate::render::models::{
    MeshSink, append_arena_geometry, append_boss_model, append_elite_ornaments,
    append_pickup_model, append_player_model, is_elite_radius,
};

#[derive(Debug, Clone)]
pub struct BatchScratchBuffers {
    vertices: [Vec<PbrVertex>; MaterialSlot::COUNT],
    indices: [Vec<u32>; MaterialSlot::COUNT],
}

impl Default for BatchScratchBuffers {
    fn default() -> Self {
        Self::new()
    }
}

impl BatchScratchBuffers {
    #[must_use]
    pub fn new() -> Self {
        Self {
            vertices: std::array::from_fn(|_| Vec::new()),
            indices: std::array::from_fn(|_| Vec::new()),
        }
    }

    pub fn clear(&mut self) {
        for verts in &mut self.vertices {
            verts.clear();
        }
        for idx in &mut self.indices {
            idx.clear();
        }
    }

    pub fn reserve_for_scene(&mut self, scene: &RenderSceneSnapshot) {
        let entity_count = scene.entities.len();
        let proj_count = scene.projectiles.len();
        let particle_count = scene.particles.len();
        let telegraph_count = scene.telegraphs.len();

        self.reserve_slot(MaterialSlot::ArenaFloor, 256, 384);
        self.reserve_slot(MaterialSlot::ArenaAccent, 1024, 1536);
        self.reserve_slot(
            MaterialSlot::OpaqueUnit,
            entity_count * 24,
            entity_count * 36,
        );
        self.reserve_slot(
            MaterialSlot::ArmoredUnit,
            entity_count * 12,
            entity_count * 18,
        );
        self.reserve_slot(MaterialSlot::HitFlash, entity_count * 4, entity_count * 6);
        self.reserve_slot(MaterialSlot::AllyEnergyFx, proj_count * 24, proj_count * 36);
        self.reserve_slot(MaterialSlot::AllyImpactFx, proj_count * 16, proj_count * 24);
        self.reserve_slot(
            MaterialSlot::EnemyDangerFx,
            proj_count * 12,
            proj_count * 18,
        );
        self.reserve_slot(
            MaterialSlot::PickupGlow,
            entity_count * 12,
            entity_count * 18,
        );
        self.reserve_slot(
            MaterialSlot::TelegraphRing,
            telegraph_count * 192,
            telegraph_count * 288,
        );
        self.reserve_slot(
            MaterialSlot::DeathDebris,
            particle_count * 24,
            particle_count * 36,
        );
    }

    #[must_use]
    pub fn total_vertices(&self) -> usize {
        self.vertices.iter().map(Vec::len).sum()
    }

    #[must_use]
    pub fn total_indices(&self) -> usize {
        self.indices.iter().map(Vec::len).sum()
    }

    #[must_use]
    pub fn total_capacity(&self) -> (usize, usize) {
        let v_cap = self.vertices.iter().map(Vec::capacity).sum();
        let i_cap = self.indices.iter().map(Vec::capacity).sum();
        (v_cap, i_cap)
    }

    fn reserve_slot(&mut self, slot: MaterialSlot, verts: usize, idx: usize) {
        let i = slot.index();
        if self.vertices[i].capacity() < verts {
            self.vertices[i].reserve(verts - self.vertices[i].len());
        }
        if self.indices[i].capacity() < idx {
            self.indices[i].reserve(idx - self.indices[i].len());
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchStats {
    pub vertex_count: usize,
    pub index_count: usize,
    pub submesh_count: usize,
    pub entity_count: usize,
    pub projectile_count: usize,
    pub particle_count: usize,
    pub telegraph_count: usize,
    pub hit_flash_entities: usize,
    pub enemy_projectile_count: usize,
}

#[derive(Debug)]
pub struct ProceduralSceneBatcher {
    camera_rig: FollowCameraRig,
    lighting: LightingConfig,
    scratch: BatchScratchBuffers,
    last_stats: BatchStats,
}

impl Default for ProceduralSceneBatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ProceduralSceneBatcher {
    #[must_use]
    pub fn new() -> Self {
        Self::with_camera_config(FollowCameraConfig::default())
    }

    #[must_use]
    pub fn with_camera_config(config: FollowCameraConfig) -> Self {
        Self {
            camera_rig: FollowCameraRig::with_config(config),
            lighting: survivor_lighting_config(),
            scratch: BatchScratchBuffers::new(),
            last_stats: BatchStats::default(),
        }
    }

    #[must_use]
    pub const fn camera_rig(&self) -> &FollowCameraRig {
        &self.camera_rig
    }

    pub fn camera_rig_mut(&mut self) -> &mut FollowCameraRig {
        &mut self.camera_rig
    }

    #[must_use]
    pub const fn last_stats(&self) -> BatchStats {
        self.last_stats
    }

    #[must_use]
    pub fn scratch_capacity(&self) -> (usize, usize) {
        self.scratch.total_capacity()
    }

    pub fn set_lighting(&mut self, lighting: LightingConfig) {
        self.lighting = lighting;
    }

    pub fn sync_to_host(&self, host: &Viewport3DHostController, scene: &RenderSceneSnapshot) {
        host.set_camera(Some(self.camera_state()));
        host.set_lighting(self.lighting_config());
        host.set_mesh(self.build_mesh_data(scene));
    }

    pub fn sync_to_host_buffered(
        &mut self,
        host: &Viewport3DHostController,
        scene: &RenderSceneSnapshot,
    ) -> BatchStats {
        let mut mesh = MeshData::new(
            Vec::new(),
            Vec::new(),
            Vec::new(),
            MaterialPalette::build_materials(),
        );
        let stats = self.build_mesh_into(scene, &mut mesh);
        host.set_camera(Some(self.camera_state()));
        host.set_lighting(self.lighting_config());
        host.set_mesh(mesh);
        stats
    }

    pub fn build_mesh_into(
        &mut self,
        scene: &RenderSceneSnapshot,
        out: &mut MeshData,
    ) -> BatchStats {
        self.scratch.clear();
        self.scratch.reserve_for_scene(scene);
        let stats = Self::populate_buckets(&mut self.scratch, scene);
        self.last_stats = stats;

        let total_verts = self.scratch.total_vertices();
        let total_idx = self.scratch.total_indices();

        out.vertices.clear();
        out.indices.clear();
        out.submeshes.clear();
        if out.vertices.capacity() < total_verts {
            out.vertices.reserve(total_verts);
        }
        if out.indices.capacity() < total_idx {
            out.indices.reserve(total_idx);
        }
        if out.materials.len() != MaterialSlot::COUNT {
            out.materials = MaterialPalette::build_materials();
        }

        for slot in MaterialSlot::ALL {
            let i = slot.index();
            let bucket_verts = &self.scratch.vertices[i];
            let bucket_idx = &self.scratch.indices[i];
            if bucket_idx.is_empty() {
                continue;
            }
            let vertex_base = out.vertices.len() as u32;
            let index_offset = out.indices.len() as u32;
            out.vertices.extend_from_slice(bucket_verts);
            out.indices
                .extend(bucket_idx.iter().map(|idx| idx + vertex_base));
            out.submeshes
                .push(Submesh::new(index_offset, bucket_idx.len() as u32, i));
        }

        out.bounds = Aabb::from_vertices(&out.vertices);
        BatchStats {
            vertex_count: out.vertices.len(),
            index_count: out.indices.len(),
            submesh_count: out.submeshes.len(),
            ..stats
        }
    }

    fn populate_buckets(
        scratch: &mut BatchScratchBuffers,
        scene: &RenderSceneSnapshot,
    ) -> BatchStats {
        let mut stats = BatchStats::default();

        let [
            floor_v,
            accent_v,
            body_v,
            armor_v,
            flash_v,
            ally_e_v,
            ally_i_v,
            danger_v,
            glow_v,
            ring_v,
            debris_v,
        ] = &mut scratch.vertices;
        let [
            floor_i,
            accent_i,
            body_i,
            armor_i,
            flash_i,
            ally_e_i,
            ally_i_i,
            danger_i,
            glow_i,
            ring_i,
            debris_i,
        ] = &mut scratch.indices;

        let half_arena = if scene.arena_half_extent.is_finite() {
            scene.arena_half_extent.max(8.0)
        } else {
            8.0
        };
        append_arena_geometry(floor_v, floor_i, accent_v, accent_i, half_arena);

        for entity in &scene.entities {
            if !is_finite_vec3(entity.position) {
                continue;
            }
            stats.entity_count += 1;
            let flash = if entity.hit_flash.is_finite() {
                entity.hit_flash.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let use_flash_slot = flash >= HIT_FLASH_MATERIAL_THRESHOLD;
            if use_flash_slot {
                stats.hit_flash_entities += 1;
            }
            let linear_tint = apply_hit_flash_tint(entity.tint, flash);
            let srgb_color = linear_to_srgb(linear_tint);

            let body_sink = if use_flash_slot {
                MeshSink::new(&mut *flash_v, &mut *flash_i)
            } else {
                MeshSink::new(&mut *body_v, &mut *body_i)
            };
            let mut sinks = EntitySinks {
                body: body_sink,
                armor: MeshSink::new(&mut *armor_v, &mut *armor_i),
                accent: MeshSink::new(&mut *accent_v, &mut *accent_i),
                ally_fx: MeshSink::new(&mut *ally_e_v, &mut *ally_e_i),
                danger: MeshSink::new(&mut *danger_v, &mut *danger_i),
                glow: MeshSink::new(&mut *glow_v, &mut *glow_i),
            };
            Self::emit_entity(entity, srgb_color, &mut sinks);
        }

        for proj in &scene.projectiles {
            if !is_finite_vec3(proj.position) {
                continue;
            }
            stats.projectile_count += 1;
            if is_enemy_projectile(proj.color) {
                stats.enemy_projectile_count += 1;
                Self::emit_enemy_projectile(proj, danger_v, danger_i);
            } else {
                Self::emit_ally_projectile(proj, ally_e_v, ally_e_i, ally_i_v, ally_i_i);
            }
        }

        for particle in &scene.particles {
            if !is_finite_vec3(particle.position)
                || !particle.life_ratio.is_finite()
                || !particle.size.is_finite()
                || particle.life_ratio <= 0.0
                || particle.size <= 0.0
            {
                continue;
            }
            stats.particle_count += 1;
            Self::emit_particle(particle, debris_v, debris_i);
        }

        for ring in &scene.telegraphs {
            if !is_finite_vec3(ring.center) {
                continue;
            }
            stats.telegraph_count += 1;
            let linear = sanitize_linear_color(ring.color);
            if is_enemy_projectile(linear) {
                Self::emit_telegraph(ring, ring_v, ring_i);
            } else if linear[0] > linear[2] * 1.35 {
                Self::emit_telegraph(ring, ally_i_v, ally_i_i);
            } else {
                Self::emit_telegraph(ring, ally_e_v, ally_e_i);
            }
        }

        stats.vertex_count = scratch.total_vertices();
        stats.index_count = scratch.total_indices();
        stats.submesh_count = scratch.indices.iter().filter(|b| !b.is_empty()).count();
        stats
    }

    fn emit_entity(
        entity: &RenderEntitySnapshot,
        srgb_color: [f32; 3],
        sinks: &mut EntitySinks<'_>,
    ) {
        let r = if entity.radius.is_finite() {
            entity.radius.max(0.1)
        } else {
            0.3
        };
        let pos = entity.position;
        let yaw = core_yaw_to_render_yaw(entity.yaw_rad);

        match entity.kind {
            RenderEntityKind::Player => {
                append_player_model(
                    &mut sinks.body,
                    &mut sinks.armor,
                    &mut sinks.ally_fx,
                    pos,
                    yaw,
                    r,
                    srgb_color,
                );
            }
            RenderEntityKind::Enemy(kind) => match kind {
                EnemyKind::Swarmer => {
                    append_oriented_box(
                        sinks.body.vertices,
                        sinks.body.indices,
                        [pos.x, pos.y + r * 0.65, pos.z],
                        [r * 0.85, r * 0.52, r * 0.78],
                        yaw,
                        srgb_color,
                    );
                    if is_elite_radius(r, 0.68) {
                        append_elite_ornaments(
                            sinks.armor.vertices,
                            sinks.armor.indices,
                            sinks.accent.vertices,
                            sinks.accent.indices,
                            pos,
                            yaw,
                            r,
                        );
                    }
                }
                EnemyKind::Sprinter => {
                    append_aligned_prism(
                        sinks.body.vertices,
                        sinks.body.indices,
                        [pos.x, pos.y + r * 0.75, pos.z],
                        [yaw.sin(), 0.12, yaw.cos()],
                        r * 0.55,
                        r * 1.15,
                        srgb_color,
                    );
                    append_pyramid(
                        sinks.body.vertices,
                        sinks.body.indices,
                        [pos.x, pos.y + r * 1.1, pos.z],
                        r * 0.42,
                        r * 0.95,
                        yaw,
                        srgb_color,
                    );
                    if is_elite_radius(r, 0.72) {
                        append_elite_ornaments(
                            sinks.armor.vertices,
                            sinks.armor.indices,
                            sinks.accent.vertices,
                            sinks.accent.indices,
                            pos,
                            yaw,
                            r,
                        );
                    }
                }
                EnemyKind::Brute => {
                    append_oriented_box(
                        sinks.body.vertices,
                        sinks.body.indices,
                        [pos.x, pos.y + r * 1.15, pos.z],
                        [r * 1.05, r * 1.05, r * 0.88],
                        yaw,
                        srgb_color,
                    );
                    append_oriented_box(
                        sinks.armor.vertices,
                        sinks.armor.indices,
                        [pos.x, pos.y + r * 1.65, pos.z],
                        [r * 1.18, r * 0.34, r * 0.72],
                        yaw,
                        [0.64, 0.68, 0.75],
                    );
                    if is_elite_radius(r, 0.95) {
                        append_elite_ornaments(
                            sinks.armor.vertices,
                            sinks.armor.indices,
                            sinks.accent.vertices,
                            sinks.accent.indices,
                            pos,
                            yaw,
                            r,
                        );
                    }
                }
                EnemyKind::Spitter => {
                    append_cylinder(
                        sinks.body.vertices,
                        sinks.body.indices,
                        [pos.x, pos.y, pos.z],
                        r * 0.56,
                        r * 2.25,
                        8,
                        srgb_color,
                    );
                    append_octahedron(
                        sinks.danger.vertices,
                        sinks.danger.indices,
                        [pos.x, pos.y + r * 2.95, pos.z],
                        r * 0.38,
                        1.25,
                        yaw,
                        [1.0, 0.85, 0.88],
                    );
                    if is_elite_radius(r, 0.72) {
                        append_elite_ornaments(
                            sinks.armor.vertices,
                            sinks.armor.indices,
                            sinks.accent.vertices,
                            sinks.accent.indices,
                            pos,
                            yaw,
                            r,
                        );
                    }
                }
                EnemyKind::Boss => {
                    append_boss_model(
                        &mut sinks.body,
                        &mut sinks.armor,
                        &mut sinks.danger,
                        pos,
                        yaw,
                        r,
                        srgb_color,
                    );
                }
            },
            RenderEntityKind::XpGem => {
                append_octahedron(
                    sinks.glow.vertices,
                    sinks.glow.indices,
                    [pos.x, pos.y + r * 1.35, pos.z],
                    r * 0.9,
                    1.55,
                    yaw,
                    srgb_color,
                );
            }
            RenderEntityKind::PickupHeal => {
                append_pickup_model(
                    &mut sinks.glow,
                    &mut sinks.armor,
                    pos,
                    yaw,
                    r,
                    sanitize_linear_color(entity.tint),
                    srgb_color,
                );
            }
            RenderEntityKind::Prop => {
                append_cylinder(
                    sinks.armor.vertices,
                    sinks.armor.indices,
                    [pos.x, pos.y, pos.z],
                    r * 0.85,
                    r * 2.8,
                    8,
                    srgb_color,
                );
                append_pyramid(
                    sinks.armor.vertices,
                    sinks.armor.indices,
                    [pos.x, pos.y + r * 2.8, pos.z],
                    r * 0.65,
                    r * 0.95,
                    yaw,
                    srgb_color,
                );
            }
        }
    }

    fn emit_enemy_projectile(
        proj: &ProjectileSnapshot,
        danger_v: &mut Vec<PbrVertex>,
        danger_i: &mut Vec<u32>,
    ) {
        let r = if proj.radius.is_finite() {
            proj.radius.max(0.1)
        } else {
            0.14
        };
        let color = linear_to_srgb(sanitize_linear_color(proj.color));
        append_octahedron(
            danger_v,
            danger_i,
            proj.position.to_array(),
            r * 1.15,
            1.15,
            0.0,
            color,
        );
    }

    fn emit_ally_projectile(
        proj: &ProjectileSnapshot,
        ally_e_v: &mut Vec<PbrVertex>,
        ally_e_i: &mut Vec<u32>,
        ally_i_v: &mut Vec<PbrVertex>,
        ally_i_i: &mut Vec<u32>,
    ) {
        let r = if proj.radius.is_finite() {
            proj.radius.max(0.08)
        } else {
            0.12
        };
        let pos = proj.position.to_array();
        let dir = proj.direction.to_array();
        let color = linear_to_srgb(sanitize_linear_color(proj.color));

        match proj.weapon {
            WeaponKind::ArcBolt => {
                append_aligned_prism(ally_e_v, ally_e_i, pos, dir, r * 0.65, r * 2.2, color);
            }
            WeaponKind::OrbitBlade => {
                append_aligned_prism(ally_i_v, ally_i_i, pos, dir, r * 0.9, r * 1.5, color);
                append_octahedron(ally_i_v, ally_i_i, pos, r * 0.95, 0.5, 0.0, color);
            }
            WeaponKind::PulseNova => {
                append_ring(ally_i_v, ally_i_i, pos, r * 0.72, r * 1.05, 14, color);
            }
            WeaponKind::PiercingLance => {
                append_aligned_prism(ally_e_v, ally_e_i, pos, dir, r * 0.45, r * 4.2, color);
            }
            WeaponKind::MeteorOrb => {
                append_octahedron(ally_i_v, ally_i_i, pos, r * 1.25, 1.0, 0.0, color);
                append_ring(
                    ally_i_v,
                    ally_i_i,
                    [pos[0], (pos[1] - r * 0.4).max(0.04), pos[2]],
                    r * 0.9,
                    r * 1.35,
                    12,
                    color,
                );
            }
        }
    }

    fn emit_particle(
        particle: &ParticleSnapshot,
        debris_v: &mut Vec<PbrVertex>,
        debris_i: &mut Vec<u32>,
    ) {
        let life = particle.life_ratio.clamp(0.0, 1.0);
        let s = (particle.size * life).max(0.03);
        let color = linear_to_srgb(sanitize_linear_color(particle.color));
        append_octahedron(
            debris_v,
            debris_i,
            particle.position.to_array(),
            s,
            1.2,
            life * std::f32::consts::PI,
            color,
        );
    }

    fn emit_telegraph(
        ring: &TelegraphRingSnapshot,
        ring_v: &mut Vec<PbrVertex>,
        ring_i: &mut Vec<u32>,
    ) {
        let r = if ring.radius.is_finite() {
            ring.radius.max(0.2)
        } else {
            0.5
        };
        let progress = if ring.progress.is_finite() {
            ring.progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let y = ring.center.y + 0.02;
        let center = [ring.center.x, y, ring.center.z];
        let color = linear_to_srgb(sanitize_linear_color(ring.color));

        let outer_thickness = (r * 0.09).clamp(0.06, 0.22);
        append_ring(
            ring_v,
            ring_i,
            center,
            (r - outer_thickness).max(0.05),
            r,
            24,
            color,
        );

        if progress > 0.02 {
            let inner_outer = (r * progress).max(0.08);
            let inner_inner = (inner_outer - outer_thickness * 1.4).max(0.0);
            append_ring(
                ring_v,
                ring_i,
                [center[0], y + 0.005, center[2]],
                inner_inner,
                inner_outer,
                20,
                color,
            );
        }
    }
}

impl SceneRenderer<RenderSceneSnapshot> for ProceduralSceneBatcher {
    fn prepare_frame(&mut self, scene: &RenderSceneSnapshot, delta_seconds: f32) {
        if scene.phase == GamePhase::Playing {
            self.camera_rig.update(scene.camera_target, delta_seconds);
        } else {
            self.camera_rig.clear_shake();
            let mut calm_target = scene.camera_target;
            calm_target.shake_intensity = 0.0;
            self.camera_rig.update(calm_target, delta_seconds);
        }
    }

    fn build_mesh_data(&self, scene: &RenderSceneSnapshot) -> MeshData {
        let mut scratch = BatchScratchBuffers::new();
        scratch.reserve_for_scene(scene);
        Self::populate_buckets(&mut scratch, scene);

        let mut vertices = Vec::with_capacity(scratch.total_vertices());
        let mut indices = Vec::with_capacity(scratch.total_indices());
        let mut submeshes = Vec::with_capacity(MaterialSlot::COUNT);
        let materials = MaterialPalette::build_materials();

        for slot in MaterialSlot::ALL {
            let i = slot.index();
            let bucket_verts = &scratch.vertices[i];
            let bucket_idx = &scratch.indices[i];
            if bucket_idx.is_empty() {
                continue;
            }
            let vertex_base = vertices.len() as u32;
            let index_offset = indices.len() as u32;
            vertices.extend_from_slice(bucket_verts);
            indices.extend(bucket_idx.iter().map(|idx| idx + vertex_base));
            submeshes.push(Submesh::new(index_offset, bucket_idx.len() as u32, i));
        }

        MeshData::new(vertices, indices, submeshes, materials)
    }

    fn camera_state(&self) -> CameraState {
        self.camera_rig.camera_state()
    }

    fn lighting_config(&self) -> LightingConfig {
        self.lighting
    }
}

struct EntitySinks<'a> {
    body: MeshSink<'a>,
    armor: MeshSink<'a>,
    accent: MeshSink<'a>,
    ally_fx: MeshSink<'a>,
    danger: MeshSink<'a>,
    glow: MeshSink<'a>,
}

fn is_finite_vec3(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

#[must_use]
pub fn core_yaw_to_render_yaw(core_yaw_rad: f32) -> f32 {
    if core_yaw_rad.is_finite() {
        std::f32::consts::FRAC_PI_2 - core_yaw_rad
    } else {
        std::f32::consts::FRAC_PI_2
    }
}
