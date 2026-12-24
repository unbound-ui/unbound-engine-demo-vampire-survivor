//! Survivor-like 复合 3D 角色、精英饰件、Boss、拾取物与竞技场几何构建。

use unbound_3d_core::PbrVertex;
use unbound_engine::render::geometry::{
    append_cylinder, append_ground_quad, append_octahedron, append_oriented_box, append_pyramid,
    append_ring,
};

use crate::contracts::Vec3;

/// 判断常规敌人是否应按精英怪渲染（叠加金属肩甲与精英光环）。
#[must_use]
pub fn is_elite_radius(radius: f32, threshold: f32) -> bool {
    radius.is_finite() && radius >= threshold
}

/// 构建竞技场战术棋盘地面、中心锚点环与四周边框灯塔柱。
pub fn append_arena_geometry(
    floor_verts: &mut Vec<PbrVertex>,
    floor_idx: &mut Vec<u32>,
    accent_verts: &mut Vec<PbrVertex>,
    accent_idx: &mut Vec<u32>,
    half_extent: f32,
) {
    let half = sanitize_min(half_extent, 8.0);
    let grid = 8usize;
    let tile_size = (half * 2.0) / (grid as f32);
    let tile_half = tile_size * 0.5;

    // 战术棋盘明暗分区（已处于 sRGB 观感区间）。
    let light_tile = [0.92, 0.94, 0.98];
    let dark_tile = [0.68, 0.72, 0.79];

    for gx in 0..grid {
        for gz in 0..grid {
            let cx = -half + ((gx as f32) + 0.5) * tile_size;
            let cz = -half + ((gz as f32) + 0.5) * tile_size;
            let color = if (gx + gz) % 2 == 0 {
                light_tile
            } else {
                dark_tile
            };
            append_ground_quad(
                floor_verts,
                floor_idx,
                [cx, 0.0, cz],
                tile_half,
                tile_half,
                color,
            );
        }
    }

    // 中心视觉定位圆环。
    let accent_color = [0.78, 0.92, 1.0];
    append_ring(
        accent_verts,
        accent_idx,
        [0.0, 0.015, 0.0],
        (half * 0.14).max(1.8),
        (half * 0.165).max(2.15),
        24,
        accent_color,
    );

    // 四周边框护栏带。
    let border_half_w = 0.28;
    let border_half_h = 0.32;
    append_oriented_box(
        accent_verts,
        accent_idx,
        [0.0, border_half_h, -half],
        [half + border_half_w, border_half_h, border_half_w],
        0.0,
        accent_color,
    );
    append_oriented_box(
        accent_verts,
        accent_idx,
        [0.0, border_half_h, half],
        [half + border_half_w, border_half_h, border_half_w],
        0.0,
        accent_color,
    );
    append_oriented_box(
        accent_verts,
        accent_idx,
        [-half, border_half_h, 0.0],
        [border_half_w, border_half_h, half],
        0.0,
        accent_color,
    );
    append_oriented_box(
        accent_verts,
        accent_idx,
        [half, border_half_h, 0.0],
        [border_half_w, border_half_h, half],
        0.0,
        accent_color,
    );

    // 四角与四边中点灯塔锚点柱。
    let beacons = [
        [-half, -half, 2.2],
        [half, -half, 2.2],
        [half, half, 2.2],
        [-half, half, 2.2],
        [0.0, -half, 1.4],
        [0.0, half, 1.4],
        [-half, 0.0, 1.4],
        [half, 0.0, 1.4],
    ];
    for [bx, bz, height] in beacons {
        append_cylinder(
            accent_verts,
            accent_idx,
            [bx, 0.0, bz],
            0.46,
            height,
            8,
            accent_color,
        );
        append_octahedron(
            accent_verts,
            accent_idx,
            [bx, height + 0.55, bz],
            0.34,
            1.4,
            0.0,
            [0.95, 1.0, 1.0],
        );
    }
}

/// 封装单个材质桶的顶点与索引缓冲可变引用，减少复合造型函数参数个数。
pub struct MeshSink<'a> {
    /// 目标顶点缓冲。
    pub vertices: &'a mut Vec<PbrVertex>,
    /// 目标索引缓冲。
    pub indices: &'a mut Vec<u32>,
}

impl<'a> MeshSink<'a> {
    /// 从顶点与索引缓冲可变引用构造 [`MeshSink`]。
    #[must_use]
    pub const fn new(vertices: &'a mut Vec<PbrVertex>, indices: &'a mut Vec<u32>) -> Self {
        Self { vertices, indices }
    }
}

/// 生成玩家复合角色（躯干、肩甲与前向发光面罩/能量核）。
pub fn append_player_model(
    body: &mut MeshSink<'_>,
    armor: &mut MeshSink<'_>,
    fx: &mut MeshSink<'_>,
    pos: Vec3,
    yaw_rad: f32,
    radius: f32,
    color: [f32; 3],
) {
    let r = sanitize_min(radius, 0.25);
    let h = r * 1.45;
    let (sin_y, cos_y) = sanitize_angle(yaw_rad).sin_cos();

    // 躯干主体。
    append_oriented_box(
        body.vertices,
        body.indices,
        [pos.x, pos.y + h, pos.z],
        [r * 0.72, h * 0.85, r * 0.55],
        yaw_rad,
        color,
    );
    // 头部。
    append_oriented_box(
        body.vertices,
        body.indices,
        [pos.x, pos.y + h * 2.05, pos.z],
        [r * 0.44, r * 0.42, r * 0.44],
        yaw_rad,
        color,
    );
    // 金属双肩甲。
    for side in [-1.0_f32, 1.0_f32] {
        let sh = rotate_y([side * r * 0.92, h * 1.42, 0.0], sin_y, cos_y);
        append_oriented_box(
            armor.vertices,
            armor.indices,
            [pos.x + sh[0], pos.y + sh[1], pos.z + sh[2]],
            [r * 0.34, r * 0.32, r * 0.46],
            yaw_rad,
            [0.82, 0.90, 0.98],
        );
    }
    // 前向发光面罩，清晰传达角色朝向。
    let visor = rotate_y([0.0, h * 2.06, r * 0.42], sin_y, cos_y);
    append_oriented_box(
        fx.vertices,
        fx.indices,
        [pos.x + visor[0], pos.y + visor[1], pos.z + visor[2]],
        [r * 0.36, r * 0.14, r * 0.14],
        yaw_rad,
        [0.88, 1.0, 1.0],
    );
    // 胸前能量核。
    let core = rotate_y([0.0, h * 1.15, r * 0.56], sin_y, cos_y);
    append_octahedron(
        fx.vertices,
        fx.indices,
        [pos.x + core[0], pos.y + core[1], pos.z + core[2]],
        r * 0.24,
        1.25,
        yaw_rad,
        [0.85, 0.98, 1.0],
    );
}

/// 生成精英怪叠加标识（金属肩甲与底部精英光环）。
pub fn append_elite_ornaments(
    armor_verts: &mut Vec<PbrVertex>,
    armor_idx: &mut Vec<u32>,
    accent_verts: &mut Vec<PbrVertex>,
    accent_idx: &mut Vec<u32>,
    pos: Vec3,
    yaw_rad: f32,
    radius: f32,
) {
    let r = sanitize_min(radius, 0.4);
    let (sin_y, cos_y) = sanitize_angle(yaw_rad).sin_cos();
    for side in [-1.0_f32, 1.0_f32] {
        let p = rotate_y([side * r * 0.98, r * 1.55, 0.0], sin_y, cos_y);
        append_oriented_box(
            armor_verts,
            armor_idx,
            [pos.x + p[0], pos.y + p[1], pos.z + p[2]],
            [r * 0.30, r * 0.34, r * 0.42],
            yaw_rad,
            [0.95, 0.80, 0.38],
        );
    }
    append_ring(
        accent_verts,
        accent_idx,
        [pos.x, pos.y + 0.04, pos.z],
        r * 1.08,
        r * 1.28,
        12,
        [1.0, 0.84, 0.36],
    );
}

/// 生成终局 Boss 多层装甲巨像造型（底座、胸甲、王冠尖刺与猩红核心）。
pub fn append_boss_model(
    body: &mut MeshSink<'_>,
    armor: &mut MeshSink<'_>,
    danger: &mut MeshSink<'_>,
    pos: Vec3,
    yaw_rad: f32,
    radius: f32,
    color: [f32; 3],
) {
    let r = sanitize_min(radius, 0.9);
    let (sin_y, cos_y) = sanitize_angle(yaw_rad).sin_cos();

    // 下盘重装底柱。
    append_cylinder(
        armor.vertices,
        armor.indices,
        [pos.x, pos.y, pos.z],
        r * 0.92,
        r * 1.1,
        10,
        [0.42, 0.36, 0.44],
    );
    // 巨像主体躯干。
    append_oriented_box(
        body.vertices,
        body.indices,
        [pos.x, pos.y + r * 1.95, pos.z],
        [r * 0.96, r * 1.05, r * 0.78],
        yaw_rad,
        color,
    );
    // 宽厚双肩塔甲。
    for side in [-1.0_f32, 1.0_f32] {
        let p = rotate_y([side * r * 1.22, r * 2.55, 0.0], sin_y, cos_y);
        append_oriented_box(
            armor.vertices,
            armor.indices,
            [pos.x + p[0], pos.y + p[1], pos.z + p[2]],
            [r * 0.42, r * 0.52, r * 0.62],
            yaw_rad,
            [0.72, 0.58, 0.66],
        );
    }
    // 王冠尖刺（中心高尖 + 四周副刺）。
    append_pyramid(
        armor.vertices,
        armor.indices,
        [pos.x, pos.y + r * 3.0, pos.z],
        r * 0.58,
        r * 1.15,
        yaw_rad,
        [0.95, 0.78, 0.32],
    );
    for angle_deg in [0.0_f32, 90.0, 180.0, 270.0] {
        let a = angle_deg.to_radians();
        let crown_off = rotate_y(
            [a.cos() * r * 0.62, r * 2.95, a.sin() * r * 0.62],
            sin_y,
            cos_y,
        );
        append_pyramid(
            armor.vertices,
            armor.indices,
            [
                pos.x + crown_off[0],
                pos.y + crown_off[1],
                pos.z + crown_off[2],
            ],
            r * 0.22,
            r * 0.68,
            yaw_rad + a,
            [0.95, 0.72, 0.28],
        );
    }
    // 胸腔猩红能量核。
    let core = rotate_y([0.0, r * 2.05, r * 0.85], sin_y, cos_y);
    append_octahedron(
        danger.vertices,
        danger.indices,
        [pos.x + core[0], pos.y + core[1], pos.z + core[2]],
        r * 0.42,
        1.25,
        yaw_rad,
        [1.0, 0.88, 0.90],
    );
}

/// 生成道具造型（按尺寸与色彩自动区分回复十字、金色宝箱与青蓝磁铁）。
pub fn append_pickup_model(
    glow: &mut MeshSink<'_>,
    armor: &mut MeshSink<'_>,
    pos: Vec3,
    yaw_rad: f32,
    radius: f32,
    linear_tint: [f32; 3],
    srgb_color: [f32; 3],
) {
    let r = sanitize_min(radius, 0.16);
    let [lr, lg, lb] = linear_tint;
    let is_chest = r >= 0.42 || (lr > 0.7 && lg > 0.55 && lb < 0.3);
    let is_magnet = !is_chest && lb > 0.65 && lb > lr * 1.4;

    if is_chest {
        // 金色宝箱底座与金属锁扣。
        append_oriented_box(
            armor.vertices,
            armor.indices,
            [pos.x, pos.y + r * 0.65, pos.z],
            [r * 0.95, r * 0.62, r * 0.68],
            yaw_rad,
            [0.96, 0.80, 0.32],
        );
        append_oriented_box(
            glow.vertices,
            glow.indices,
            [pos.x, pos.y + r * 1.32, pos.z],
            [r * 0.86, r * 0.18, r * 0.58],
            yaw_rad,
            [1.0, 0.94, 0.56],
        );
    } else if is_magnet {
        // 青蓝磁铁 U 型轮廓。
        let (sin_y, cos_y) = sanitize_angle(yaw_rad).sin_cos();
        append_oriented_box(
            glow.vertices,
            glow.indices,
            [pos.x, pos.y + r * 0.55, pos.z],
            [r * 0.78, r * 0.24, r * 0.26],
            yaw_rad,
            srgb_color,
        );
        for side in [-1.0_f32, 1.0_f32] {
            let arm = rotate_y([side * r * 0.56, r * 0.95, 0.0], sin_y, cos_y);
            append_oriented_box(
                armor.vertices,
                armor.indices,
                [pos.x + arm[0], pos.y + arm[1], pos.z + arm[2]],
                [r * 0.22, r * 0.56, r * 0.24],
                yaw_rad,
                [0.72, 0.94, 1.0],
            );
        }
    } else {
        // 生命回复悬浮立体十字。
        let cy = pos.y + r * 1.05;
        append_oriented_box(
            glow.vertices,
            glow.indices,
            [pos.x, cy, pos.z],
            [r * 0.82, r * 0.28, r * 0.28],
            yaw_rad,
            srgb_color,
        );
        append_oriented_box(
            glow.vertices,
            glow.indices,
            [pos.x, cy, pos.z],
            [r * 0.28, r * 0.82, r * 0.28],
            yaw_rad,
            srgb_color,
        );
    }
}

fn rotate_y(p: [f32; 3], sin_y: f32, cos_y: f32) -> [f32; 3] {
    [
        p[0] * cos_y + p[2] * sin_y,
        p[1],
        -p[0] * sin_y + p[2] * cos_y,
    ]
}

fn sanitize_angle(angle: f32) -> f32 {
    if angle.is_finite() { angle } else { 0.0 }
}

fn sanitize_min(value: f32, min_val: f32) -> f32 {
    if value.is_finite() {
        value.max(min_val)
    } else {
        min_val
    }
}
