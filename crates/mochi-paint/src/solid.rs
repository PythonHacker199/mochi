//! Solid things with real light: letters with thickness, a record, landscapes of sound.
//!
//! It uses the graphics device that already draws the windows, so there is no second
//! engine: a scene is drawn into a picture, and Direct2D shows that picture like any
//! other. On a canvas without such a device (for PNG files) it brings its own.
//!
//! Lengths are free, the y axis points up, and z towards the viewer.

use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use mochi_design::Color;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result, s};

use crate::{Canvas, Picture, Rect};

pub type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: V3) -> V3 {
    let length = dot(a, a).sqrt().max(1e-9);
    a.map(|v| v / length)
}

/// Rows of a matrix for points written as rows: `p * M`.
type M4 = [[f32; 4]; 4];

fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// Around x, then y, then z, in radians.
fn turned([x, y, z]: V3) -> M4 {
    let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    let rx = [[1.0, 0.0, 0.0, 0.0], [0.0, cx, sx, 0.0], [0.0, -sx, cx, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let ry = [[cy, 0.0, -sy, 0.0], [0.0, 1.0, 0.0, 0.0], [sy, 0.0, cy, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let rz = [[cz, sz, 0.0, 0.0], [-sz, cz, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    mul(&mul(&rx, &ry), &rz)
}

/// Looks from `eye` at `to`.
fn looking(eye: V3, to: V3) -> M4 {
    let z = unit(sub(to, eye));
    let up = if z[1].abs() > 0.995 { [0.0, 0.0, -1.0] } else { [0.0, 1.0, 0.0] };
    let x = unit(cross(z, up));
    let y = cross(x, z);
    [
        [x[0], y[0], z[0], 0.0],
        [x[1], y[1], z[1], 0.0],
        [x[2], y[2], z[2], 0.0],
        [-dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0],
    ]
}

/// A corner of a triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    pub at: V3,
    pub normal: V3,
    pub uv: [f32; 2],
}

/// Triangles in memory, before they go to the graphics card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub corners: Vec<Corner>,
    pub triangles: Vec<u32>,
}

impl Solid {
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// The smallest and the largest corner of the box around it.
    pub fn bounds(&self) -> (V3, V3) {
        let mut around = ([f32::MAX; 3], [f32::MIN; 3]);
        for corner in &self.corners {
            for axis in 0..3 {
                around.0[axis] = around.0[axis].min(corner.at[axis]);
                around.1[axis] = around.1[axis].max(corner.at[axis]);
            }
        }
        if self.corners.is_empty() { ([0.0; 3], [0.0; 3]) } else { around }
    }

    pub fn shift(&mut self, by: V3) {
        for corner in &mut self.corners {
            corner.at = std::array::from_fn(|i| corner.at[i] + by[i]);
        }
    }

    pub fn add(&mut self, other: &Self) {
        let first = self.corners.len() as u32;
        self.corners.extend(&other.corners);
        self.triangles.extend(other.triangles.iter().map(|i| i + first));
    }

    fn quad(&mut self, corners: [V3; 4], normal: V3, uv: [[f32; 2]; 4]) {
        let first = self.corners.len() as u32;
        for (at, uv) in corners.into_iter().zip(uv) {
            self.corners.push(Corner { at, normal, uv });
        }
        self.triangles.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }

    /// A sheet that faces the viewer, with the whole picture on it.
    pub fn sheet(w: f32, h: f32) -> Self {
        let (x, y) = (w / 2.0, h / 2.0);
        let mut made = Self::default();
        made.quad(
            [[-x, y, 0.0], [x, y, 0.0], [x, -y, 0.0], [-x, -y, 0.0]],
            [0.0, 0.0, 1.0],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        made
    }

    /// A floor.
    pub fn floor(w: f32, d: f32) -> Self {
        let (x, z) = (w / 2.0, d / 2.0);
        let mut made = Self::default();
        made.quad(
            [[-x, 0.0, -z], [x, 0.0, -z], [x, 0.0, z], [-x, 0.0, z]],
            [0.0, 1.0, 0.0],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        made
    }

    /// A box. The front has the whole picture, all other sides only its edge.
    pub fn block(w: f32, h: f32, d: f32) -> Self {
        let (x, y, z) = (w / 2.0, h / 2.0, d / 2.0);
        let mut made = Self::default();
        let edge = [[0.004, 0.004]; 4];
        made.quad(
            [[-x, y, z], [x, y, z], [x, -y, z], [-x, -y, z]],
            [0.0, 0.0, 1.0],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        made.quad([[x, y, -z], [-x, y, -z], [-x, -y, -z], [x, -y, -z]], [0.0, 0.0, -1.0], edge);
        made.quad([[x, y, z], [x, y, -z], [x, -y, -z], [x, -y, z]], [1.0, 0.0, 0.0], edge);
        made.quad([[-x, y, -z], [-x, y, z], [-x, -y, z], [-x, -y, -z]], [-1.0, 0.0, 0.0], edge);
        made.quad([[-x, y, -z], [x, y, -z], [x, y, z], [-x, y, z]], [0.0, 1.0, 0.0], edge);
        made.quad([[-x, -y, z], [x, -y, z], [x, -y, -z], [-x, -y, -z]], [0.0, -1.0, 0.0], edge);
        made
    }

    /// Turns a line of points around the y axis. Points are (distance, height), and `sharp`
    /// says whether neighbours meet in an edge.
    pub fn turned(line: &[(f32, f32)], around: usize, sharp: bool) -> Self {
        let mut made = Self::default();
        let count = line.len();
        let slope = |i: usize| {
            let (a, b) = (line[i], line[i + 1]);
            let (dr, dy) = (b.0 - a.0, b.1 - a.1);
            let length = dr.hypot(dy).max(1e-6);
            // To the right of the way from one point to the next.
            (dy / length, -dr / length)
        };
        for i in 0..count.saturating_sub(1) {
            let own = slope(i);
            let mix = |a: (f32, f32), b: (f32, f32)| {
                let (r, y) = (a.0 + b.0, a.1 + b.1);
                let length = r.hypot(y).max(1e-6);
                (r / length, y / length)
            };
            let from = if sharp || i == 0 { own } else { mix(own, slope(i - 1)) };
            let to = if sharp || i + 2 >= count { own } else { mix(own, slope(i + 1)) };
            let first = made.corners.len() as u32;
            for step in 0..=around {
                let (sin, cos) = (step as f32 / around as f32 * TAU).sin_cos();
                for (point, normal) in [(line[i], from), (line[i + 1], to)] {
                    let far = line.iter().map(|p| p.0).fold(1e-6, f32::max);
                    made.corners.push(Corner {
                        at: [sin * point.0, point.1, cos * point.0],
                        normal: [sin * normal.0, normal.1, cos * normal.0],
                        uv: [0.5 + sin * point.0 / far / 2.0, 0.5 + cos * point.0 / far / 2.0],
                    });
                }
            }
            for step in 0..around as u32 {
                let a = first + step * 2;
                made.triangles.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
            }
        }
        made
    }

    pub fn ball(radius: f32, fine: usize) -> Self {
        let line: Vec<_> = (0..=fine)
            .map(|i| {
                let (sin, cos) = (i as f32 / fine as f32 * PI).sin_cos();
                (sin * radius, -cos * radius)
            })
            .collect();
        Self::turned(&line, fine * 2, false)
    }

    /// A ring that lies flat. `thick` is the radius of its tube.
    pub fn ring(radius: f32, thick: f32, fine: usize) -> Self {
        let line: Vec<_> = (0..=fine)
            .map(|i| {
                let (sin, cos) = (i as f32 / fine as f32 * TAU).sin_cos();
                (radius + cos * thick, sin * thick)
            })
            .collect();
        let mut made = Self::turned(&line, fine * 4, false);
        // The seam of the tube is smooth too.
        for corner in &mut made.corners {
            let far = corner.at[0].hypot(corner.at[2]).max(1e-6);
            let middle = [corner.at[0] / far * radius, 0.0, corner.at[2] / far * radius];
            corner.normal = unit(sub(corner.at, middle));
        }
        made
    }

    /// Heights on a grid, one row behind the other. `heights` has `columns` in each row.
    pub fn land(heights: &[f32], columns: usize, w: f32, d: f32) -> Self {
        let rows = heights.len() / columns.max(1);
        let mut made = Self::default();
        if columns < 2 || rows < 2 {
            return made;
        }
        let at = |c: usize, r: usize| heights[r * columns + c];
        let (dx, dz) = (w / (columns - 1) as f32, d / (rows - 1) as f32);
        for r in 0..rows {
            for c in 0..columns {
                let (left, right) = (at(c.saturating_sub(1), r), at((c + 1).min(columns - 1), r));
                let (back, front) = (at(c, r.saturating_sub(1)), at(c, (r + 1).min(rows - 1)));
                let normal = unit([(left - right) / (2.0 * dx), 1.0, (back - front) / (2.0 * dz)]);
                made.corners.push(Corner {
                    at: [dx * c as f32 - w / 2.0, at(c, r), dz * r as f32 - d / 2.0],
                    normal,
                    uv: [c as f32 / (columns - 1) as f32, r as f32 / (rows - 1) as f32],
                });
            }
        }
        for r in 0..rows as u32 - 1 {
            for c in 0..columns as u32 - 1 {
                let a = r * columns as u32 + c;
                let below = a + columns as u32;
                made.triangles.extend([a, a + 1, below, a + 1, below + 1, below]);
            }
        }
        made
    }

    /// Flat triangles and their closed outlines become a body: a front, a small slanted
    /// edge that catches the light, the sides and a back. `faces` are the triangles of the
    /// flat shape, `outlines` go around it with the filled side always on the same hand.
    pub fn extruded(faces: &[[f32; 2]], outlines: &[Vec<[f32; 2]>], depth: f32, edge: f32) -> Self {
        let mut made = Self::default();
        let front = depth / 2.0;
        for (z, normal) in [(front, 1.0), (-front, -1.0)] {
            let first = made.corners.len() as u32;
            made.corners.extend(faces.iter().map(|p| Corner {
                at: [p[0], p[1], z],
                normal: [0.0, 0.0, normal],
                uv: [0.0; 2],
            }));
            made.triangles.extend(first..first + faces.len() as u32);
        }
        // Outer lines enclose more than holes do, so the sum tells which way they run.
        let area = |line: &Vec<[f32; 2]>| -> f32 {
            let next = line.iter().cycle().skip(1);
            line.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>()
        };
        let hand = if outlines.iter().map(area).sum::<f32>() >= 0.0 { 1.0 } else { -1.0 };
        for line in outlines {
            let count = line.len();
            if count < 3 {
                continue;
            }
            let side = |i: usize| -> [f32; 2] {
                let (a, b) = (line[i % count], line[(i + 1) % count]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length = dx.hypot(dy).max(1e-9);
                [dy / length * hand, -dx / length * hand]
            };
            let blend = |a: [f32; 2], b: [f32; 2]| {
                // Curves are smooth, corners stay corners.
                if a[0] * b[0] + a[1] * b[1] < 0.80 {
                    return None;
                }
                let (x, y) = (a[0] + b[0], a[1] + b[1]);
                let length = x.hypot(y).max(1e-9);
                Some([x / length, y / length])
            };
            for i in 0..count {
                let own = side(i);
                let from = blend(own, side(i + count - 1)).unwrap_or(own);
                let to = blend(own, side(i + 1)).unwrap_or(own);
                let (a, b) = (line[i], line[(i + 1) % count]);
                // The slanted edge goes outwards, so thin strokes stay whole.
                let out = |p: [f32; 2], n: [f32; 2]| [p[0] + n[0] * edge, p[1] + n[1] * edge];
                let (oa, ob) = (out(a, from), out(b, to));
                let slope = |n: [f32; 2], z: f32| unit([n[0], n[1], z]);
                let mut band = |p: [([f32; 2], f32, V3); 4]| {
                    let first = made.corners.len() as u32;
                    for (at, z, normal) in p {
                        made.corners.push(Corner { at: [at[0], at[1], z], normal, uv: [0.0; 2] });
                    }
                    made.triangles.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
                };
                let low = front - edge;
                band([
                    (a, front, slope(from, 0.9)),
                    (b, front, slope(to, 0.9)),
                    (ob, low, slope(to, 0.35)),
                    (oa, low, slope(from, 0.35)),
                ]);
                band([
                    (oa, low, slope(from, 0.0)),
                    (ob, low, slope(to, 0.0)),
                    (ob, -low, slope(to, 0.0)),
                    (oa, -low, slope(from, 0.0)),
                ]);
                band([
                    (oa, -low, slope(from, -0.5)),
                    (ob, -low, slope(to, -0.5)),
                    (b, -front, slope(to, -0.5)),
                    (a, -front, slope(from, -0.5)),
                ]);
            }
        }
        made
    }
}

/// What a surface is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub color: Color,
    /// 0 for clay and paint, 1 for metal.
    pub metal: f32,
    /// 0 for a mirror, 1 for chalk.
    pub rough: f32,
    /// How much light it gives by itself.
    pub glow: f32,
    /// The grooves of a record, or 0.
    pub grooves: f32,
}

impl Material {
    pub const fn new(color: Color, metal: f32, rough: f32) -> Self {
        Self { color, metal, rough, glow: 0.0, grooves: 0.0 }
    }
}

/// Triangles on the graphics card.
pub struct Mesh {
    corners: ID3D11Buffer,
    triangles: ID3D11Buffer,
    count: u32,
    id: u64,
    /// The box around it.
    pub low: V3,
    pub high: V3,
}

/// A picture that can lie on something.
pub struct Skin(ID3D11ShaderResourceView, u64);

fn next_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

/// One thing in a scene.
#[derive(Clone, Copy)]
pub struct Thing<'a> {
    pub mesh: &'a Mesh,
    pub at: V3,
    pub turn: V3,
    pub size: V3,
    pub material: Material,
    pub skin: Option<&'a Skin>,
}

/// Where the camera stands, and the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Studio {
    pub to: V3,
    pub far: f32,
    /// Around the scene and above it, in radians.
    pub around: f32,
    pub above: f32,
    /// How much of the height is seen, in radians. Small angles look like a long lens.
    pub angle: f32,
    /// Where the light comes from, its colour and strength.
    pub key: V3,
    pub color: Color,
    pub strength: f32,
    /// Light from everywhere.
    pub fill: f32,
    pub rim: f32,
    /// The room above and below.
    pub sky: Color,
    pub ground: Color,
    /// 0 for hard shadows, 1 for very soft ones.
    pub soft: f32,
    /// How dark the shadow on the floor is, and the height of the floor.
    pub shadow: f32,
    pub floor: f32,
    /// Whether things are seen in the floor.
    pub mirror: bool,
    /// From here on things fade, and there they are gone. Equal for never.
    pub fade: (f32, f32),
    pub exposure: f32,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            to: [0.0; 3],
            far: 6.0,
            around: 0.0,
            above: 0.0,
            angle: 0.52,
            key: [-0.55, 0.85, 0.75],
            color: Color::rgb(255, 246, 232),
            strength: 3.4,
            fill: 0.55,
            rim: 0.9,
            sky: Color::rgb(120, 128, 142),
            ground: Color::rgb(26, 26, 32),
            soft: 0.5,
            shadow: 0.0,
            floor: -1.0,
            mirror: false,
            fade: (0.0, 0.0),
            exposure: 0.92,
        }
    }
}

impl Studio {
    pub fn eye(&self) -> V3 {
        let ((sa, ca), (sb, cb)) = (self.around.sin_cos(), self.above.sin_cos());
        let to = self.to;
        [to[0] + sa * cb * self.far, to[1] + sb * self.far, to[2] + ca * cb * self.far]
    }

    fn view(&self, aspect: f32) -> M4 {
        let (near, far) = (self.far * 0.05, self.far * 8.0);
        let y = 1.0 / (self.angle / 2.0).tan();
        let depth = far / (far - near);
        let lens = [
            [y / aspect, 0.0, 0.0, 0.0],
            [0.0, y, 0.0, 0.0],
            [0.0, 0.0, depth, 1.0],
            [0.0, 0.0, -near * depth, 0.0],
        ];
        mul(&looking(self.eye(), self.to), &lens)
    }

    /// Where a point of the scene is seen, as parts of the picture from its upper left.
    pub fn seen(&self, at: V3, aspect: f32) -> (f32, f32) {
        let m = self.view(aspect);
        let p: [f32; 4] =
            std::array::from_fn(|c| at[0] * m[0][c] + at[1] * m[1][c] + at[2] * m[2][c] + m[3][c]);
        let w = if p[3].abs() < 1e-6 { 1e-6 } else { p[3] };
        (0.5 + p[0] / w / 2.0, 0.5 - p[1] / w / 2.0)
    }

    /// How wide and high the picture is in the plane of `to`.
    pub fn plane(&self, aspect: f32) -> (f32, f32) {
        let h = 2.0 * self.far * (self.angle / 2.0).tan();
        (h * aspect, h)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Frame {
    view: M4,
    lamp: M4,
    eye: [f32; 4],
    key: [f32; 4],
    key_color: [f32; 4],
    rim: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    depth: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct One {
    world: M4,
    turn: M4,
    color: [f32; 4],
    look: [f32; 4],
    extra: [f32; 4],
}

const LAMP: u32 = 1024;

fn linear(color: Color) -> V3 {
    [color.r, color.g, color.b].map(|v| (f32::from(v) / 255.0).powf(2.2))
}

/// The pictures that a scene is drawn into.
struct Film {
    /// Whose scene it is, and what it shows.
    slot: u32,
    stamp: Option<u64>,
    size: (u32, u32),
    samples: u32,
    paint: ID3D11Texture2D,
    paint_view: ID3D11RenderTargetView,
    depth_view: ID3D11DepthStencilView,
    done: ID3D11Texture2D,
    /// For a canvas of another device: the way back to memory.
    read: Option<ID3D11Texture2D>,
    /// The picture for Direct2D, and whether it has to be read again.
    picture: Option<Picture>,
    fresh: bool,
}

/// Draws scenes. Make one when it is needed, and drop it when it is not.
pub struct Room {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// Pictures can be shown without going through memory.
    shared: bool,
    corner: ID3D11VertexShader,
    corner_lamp: ID3D11VertexShader,
    paint: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    frame: ID3D11Buffer,
    thing: ID3D11Buffer,
    linear: ID3D11SamplerState,
    nearer: ID3D11SamplerState,
    blend: ID3D11BlendState,
    solid: ID3D11DepthStencilState,
    seen: ID3D11DepthStencilState,
    both: ID3D11RasterizerState,
    lamp_view: ID3D11DepthStencilView,
    lamp: ID3D11ShaderResourceView,
    floor: Mesh,
    films: Vec<Film>,
}

fn got<T>(made: Option<T>) -> Result<T> {
    made.ok_or_else(windows::core::Error::empty)
}

/// The device that a canvas draws with, if it is one that also draws solid things.
fn device_of(canvas: &Canvas) -> Option<ID3D11Device> {
    // SAFETY: plain queries on live objects.
    unsafe {
        let context: ID2D1DeviceContext = canvas.target.cast().ok()?;
        let device: ID2D1Device2 = context.GetDevice().ok()?.cast().ok()?;
        device.GetDxgiDevice().ok()?.cast().ok()
    }
}

fn buffer<T>(device: &ID3D11Device, data: &[T], bind: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
    let about = D3D11_BUFFER_DESC {
        ByteWidth: size_of_val(data) as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind.0 as u32,
        ..Default::default()
    };
    let first = D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr().cast(), ..Default::default() };
    let mut made = None;
    // SAFETY: the data is as long as the description says and only read during the call.
    unsafe { device.CreateBuffer(&about, Some(&first), Some(&mut made))? };
    got(made)
}

impl Room {
    pub fn new(canvas: &Canvas) -> Result<Self> {
        let own = device_of(canvas);
        let shared = own.is_some();
        // SAFETY: everything is created here, and out pointers are to locals. The shaders
        // are the files that belong to the layouts below.
        unsafe {
            let device = match own {
                Some(device) => device,
                None => {
                    let create = |kind| {
                        let mut device = None;
                        D3D11CreateDevice(
                            None::<&IDXGIAdapter>,
                            kind,
                            HMODULE::default(),
                            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                            None,
                            D3D11_SDK_VERSION,
                            Some(&mut device),
                            None,
                            None,
                        )?;
                        got(device)
                    };
                    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))?
                }
            };
            let context = device.GetImmediateContext()?;
            let code = include_bytes!("../shaders/corner.cso");
            let (mut corner, mut corner_lamp, mut paint, mut layout) = (None, None, None, None);
            device.CreateVertexShader(code, None, Some(&mut corner))?;
            device.CreateVertexShader(
                include_bytes!("../shaders/corner_lamp.cso"),
                None,
                Some(&mut corner_lamp),
            )?;
            device.CreatePixelShader(include_bytes!("../shaders/paint.cso"), None, Some(&mut paint))?;
            let part = |name, format, from| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: format,
                AlignedByteOffset: from,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            };
            let parts = [
                part(s!("POSITION"), DXGI_FORMAT_R32G32B32_FLOAT, 0),
                part(s!("NORMAL"), DXGI_FORMAT_R32G32B32_FLOAT, 12),
                part(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 24),
            ];
            device.CreateInputLayout(&parts, code, Some(&mut layout))?;
            let constant = |size: usize| {
                let about = D3D11_BUFFER_DESC {
                    ByteWidth: size.next_multiple_of(16) as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                };
                let mut made = None;
                device.CreateBuffer(&about, None, Some(&mut made))?;
                got(made)
            };
            let mut linear = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_ANISOTROPIC,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxAnisotropy: 8,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: D3D11_FLOAT32_MAX,
                    ..Default::default()
                },
                Some(&mut linear),
            )?;
            let mut nearer = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_LESS_EQUAL,
                    MaxLOD: D3D11_FLOAT32_MAX,
                    ..Default::default()
                },
                Some(&mut nearer),
            )?;
            // Colours are already multiplied with how solid they are.
            let mut mix = D3D11_BLEND_DESC::default();
            mix.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            device.CreateBlendState(&mix, Some(&mut blend))?;
            let order = |write| {
                let mut made = None;
                let about = D3D11_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: write,
                    DepthFunc: D3D11_COMPARISON_LESS_EQUAL,
                    ..Default::default()
                };
                device.CreateDepthStencilState(&about, Some(&mut made))?;
                got(made)
            };
            let mut both = None;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    MultisampleEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut both),
            )?;
            let mut lamp = None;
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: LAMP,
                    Height: LAMP,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R16_TYPELESS,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_DEPTH_STENCIL.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    ..Default::default()
                },
                None,
                Some(&mut lamp),
            )?;
            let lamp = got(lamp)?;
            let (mut lamp_view, mut lamp_seen) = (None, None);
            device.CreateDepthStencilView(
                &lamp,
                Some(&D3D11_DEPTH_STENCIL_VIEW_DESC {
                    Format: DXGI_FORMAT_D16_UNORM,
                    ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                }),
                Some(&mut lamp_view),
            )?;
            device.CreateShaderResourceView(
                &lamp,
                Some(&D3D11_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R16_UNORM,
                    ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
                    },
                }),
                Some(&mut lamp_seen),
            )?;
            Ok(Self {
                frame: constant(size_of::<Frame>())?,
                thing: constant(size_of::<One>())?,
                solid: order(D3D11_DEPTH_WRITE_MASK_ALL)?,
                seen: order(D3D11_DEPTH_WRITE_MASK_ZERO)?,
                floor: mesh(&device, &Solid::floor(1.0, 1.0))?,
                corner: got(corner)?,
                corner_lamp: got(corner_lamp)?,
                paint: got(paint)?,
                layout: got(layout)?,
                linear: got(linear)?,
                nearer: got(nearer)?,
                blend: got(blend)?,
                both: got(both)?,
                lamp_view: got(lamp_view)?,
                lamp: got(lamp_seen)?,
                films: Vec::new(),
                device,
                context,
                shared,
            })
        }
    }

    pub fn mesh(&self, solid: &Solid) -> Result<Mesh> {
        mesh(&self.device, solid)
    }

    /// A picture for a surface. `pixels` are rows of premultiplied BGRA.
    pub fn skin(&self, width: u32, height: u32, pixels: &[u8]) -> Result<Skin> {
        assert_eq!(pixels.len(), width as usize * height as usize * 4, "pixel data has the wrong length");
        // SAFETY: the length of the data was checked; out pointers are to locals.
        unsafe {
            let mut texture = None;
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: width,
                    Height: height,
                    // Smaller copies of it, so that it does not flicker from afar.
                    MipLevels: 0,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut texture),
            )?;
            let texture = got(texture)?;
            self.context.UpdateSubresource(&texture, 0, None, pixels.as_ptr().cast(), width * 4, 0);
            let mut view = None;
            self.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let view = got(view)?;
            self.context.GenerateMips(&view);
            Ok(Skin(view, next_id()))
        }
    }

    /// Forgets all scenes but these.
    pub fn keep_only(&mut self, slots: &[u32]) {
        self.films.retain(|film| slots.contains(&film.slot));
    }

    /// Returns where the film of a scene is. It is made new if the size changed.
    fn film(&mut self, slot: u32, size: (u32, u32), samples: u32) -> Result<usize> {
        if let Some(at) = self.films.iter().position(|film| film.slot == slot) {
            if (self.films[at].size, self.films[at].samples) == (size, samples) {
                return Ok(at);
            }
            // The old one goes first, or both would be in memory.
            self.films.swap_remove(at);
        }
        // SAFETY: plain creation; out pointers are to locals.
        unsafe {
            let texture = |format, samples, bind: D3D11_BIND_FLAG, read: bool| {
                let mut made = None;
                self.device.CreateTexture2D(
                    &D3D11_TEXTURE2D_DESC {
                        Width: size.0,
                        Height: size.1,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: format,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
                        Usage: if read { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
                        BindFlags: bind.0 as u32,
                        CPUAccessFlags: if read { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
                        ..Default::default()
                    },
                    None,
                    Some(&mut made),
                )?;
                got(made)
            };
            let color = DXGI_FORMAT_B8G8R8A8_UNORM;
            let paint: ID3D11Texture2D = texture(color, samples, D3D11_BIND_RENDER_TARGET, false)?;
            let depth = texture(DXGI_FORMAT_D32_FLOAT, samples, D3D11_BIND_DEPTH_STENCIL, false)?;
            let both = D3D11_BIND_FLAG(D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0);
            let done = texture(color, 1, both, false)?;
            let read = if self.shared { None } else { Some(texture(color, 1, D3D11_BIND_FLAG(0), true)?) };
            let (mut paint_view, mut depth_view) = (None, None);
            self.device.CreateRenderTargetView(&paint, None, Some(&mut paint_view))?;
            self.device.CreateDepthStencilView(&depth, None, Some(&mut depth_view))?;
            self.films.push(Film {
                slot,
                stamp: None,
                size,
                samples,
                paint,
                paint_view: got(paint_view)?,
                depth_view: got(depth_view)?,
                done,
                read,
                picture: None,
                fresh: true,
            });
        }
        Ok(self.films.len() - 1)
    }

    /// Whether the graphics card can smooth edges with so many looks for each pixel.
    fn smooths(&self, samples: u32) -> bool {
        // SAFETY: plain query.
        samples == 1
            || unsafe { self.device.CheckMultisampleQualityLevels(DXGI_FORMAT_B8G8R8A8_UNORM, samples) }
                .is_ok_and(|levels| levels > 0)
    }

    fn put(&self, thing: &Thing, floor: f32, kind: Kind, solid: f32) {
        let mut world = turned(thing.turn);
        let turn = world;
        for (row, size) in world.iter_mut().zip(thing.size) {
            row.iter_mut().for_each(|v| *v *= size);
        }
        world[3] = [thing.at[0], thing.at[1], thing.at[2], 1.0];
        let mut turn = turn;
        if matches!(kind, Kind::Mirrored) {
            // Below the floor as far as it is above it.
            for row in &mut world {
                row[1] = -row[1];
            }
            world[3][1] += 2.0 * floor;
            for row in &mut turn {
                row[1] = -row[1];
            }
        }
        let m = thing.material;
        let [r, g, b] = linear(m.color);
        let flag = |yes: bool| f32::from(u8::from(yes));
        let one = One {
            world,
            turn,
            color: [r, g, b, m.color.opacity() * solid],
            look: [m.metal, m.rough, flag(thing.skin.is_some()), m.grooves],
            extra: [flag(matches!(kind, Kind::Floor)), flag(matches!(kind, Kind::Mirrored)), m.glow, floor],
        };
        // SAFETY: buffers belong to this device, and `one` is as large as its buffer.
        unsafe {
            self.context.UpdateSubresource(&self.thing, 0, None, (&raw const one).cast(), 0, 0);
            self.context.PSSetShaderResources(0, Some(&[thing.skin.map(|skin| skin.0.clone())]));
            let (stride, offset) = (size_of::<Corner>() as u32, 0u32);
            let corners = Some(thing.mesh.corners.clone());
            self.context.IASetVertexBuffers(0, 1, Some(&corners), Some(&stride), Some(&offset));
            self.context.IASetIndexBuffer(&thing.mesh.triangles, DXGI_FORMAT_R32_UINT, 0);
            self.context.DrawIndexed(thing.mesh.count, 0, 0);
        }
    }

    /// Draws a scene over `rect` of the canvas. Later things that can be seen through should
    /// be further in front. The picture has a pixel for each one of the screen, but never
    /// more than `most`: each costs up to 32 bytes on the graphics card. `slot` is
    /// the number of the scene: each has a picture of its own, and if nothing in the scene
    /// has changed, that picture is simply shown again.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        canvas: &Canvas,
        slot: u32,
        rect: Rect,
        studio: &Studio,
        things: &[Thing],
        most: f32,
        samples: u32,
    ) -> Result<()> {
        let scale = canvas.pixels();
        let scale = scale * (most.max(64.0) / (rect.w * rect.h * scale * scale).max(1.0)).sqrt().min(1.0);
        let side = |v: f32| ((v * scale).round() as u32).clamp(8, 4096);
        let size = (side(rect.w), side(rect.h));
        let samples = [samples, 2, 1].into_iter().find(|count| self.smooths(*count)).unwrap_or(1);
        let film = self.film(slot, size, samples)?;
        let stamp = stamp(studio, things);
        if self.films[film].stamp == Some(stamp) {
            return self.show(canvas, film, rect);
        }
        let aspect = rect.w / rect.h.max(1.0);

        // The light sees everything that throws a shadow.
        let mut around = ([f32::MAX; 3], [f32::MIN; 3]);
        for thing in things {
            let turn = turned(thing.turn);
            for corner in 0..8 {
                let pick = |axis: usize| {
                    let from = if corner >> axis & 1 == 0 { thing.mesh.low } else { thing.mesh.high };
                    from[axis] * thing.size[axis]
                };
                let p = [pick(0), pick(1), pick(2)];
                for axis in 0..3 {
                    let v =
                        p[0] * turn[0][axis] + p[1] * turn[1][axis] + p[2] * turn[2][axis] + thing.at[axis];
                    around.0[axis] = around.0[axis].min(v);
                    around.1[axis] = around.1[axis].max(v);
                }
            }
        }
        if things.is_empty() {
            around = ([-1.0; 3], [1.0; 3]);
        }
        let middle: V3 = std::array::from_fn(|i| (around.0[i] + around.1[i]) / 2.0);
        let reach = (0..3).map(|i| (around.1[i] - around.0[i]).powi(2)).sum::<f32>().sqrt() / 2.0 * 1.08;
        let key = unit(studio.key);
        let from: V3 = std::array::from_fn(|i| middle[i] + key[i] * reach * 2.0);
        let flat = [
            [1.0 / reach, 0.0, 0.0, 0.0],
            [0.0, 1.0 / reach, 0.0, 0.0],
            [0.0, 0.0, 1.0 / (reach * 4.0), 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let lamp = mul(&looking(from, middle), &flat);
        let (eye, sky, ground, color) =
            (studio.eye(), linear(studio.sky), linear(studio.ground), linear(studio.color));
        let frame = Frame {
            view: studio.view(aspect),
            lamp,
            eye: [eye[0], eye[1], eye[2], studio.fill],
            key: [key[0], key[1], key[2], studio.strength],
            key_color: [color[0], color[1], color[2], studio.rim],
            rim: [-key[0], 0.35, -0.8, studio.exposure],
            sky: [sky[0], sky[1], sky[2], studio.shadow],
            ground: [ground[0], ground[1], ground[2], 0.0012 + studio.soft.clamp(0.0, 1.0) * 0.026],
            depth: [studio.fade.0, studio.fade.1, 0.0, 0.0],
        };
        let context = &self.context;
        let at = film;
        let film = &self.films[at];
        // SAFETY: all objects belong to this device and are live. What Direct2D has not yet
        // drawn is sent first, because both use the same device.
        unsafe {
            if self.shared {
                canvas.target.Flush(None, None)?;
            }
            context.UpdateSubresource(&self.frame, 0, None, (&raw const frame).cast(), 0, 0);
            let buffers = [Some(self.frame.clone()), Some(self.thing.clone())];
            context.VSSetConstantBuffers(0, Some(&buffers));
            context.PSSetConstantBuffers(0, Some(&buffers));
            context.IASetInputLayout(&self.layout);
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.RSSetState(&self.both);
            context.GSSetShader(None, None);

            let window = |w: u32, h: u32| D3D11_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.0,
                ..Default::default()
            };
            context.PSSetShaderResources(1, Some(&[None]));
            context.OMSetRenderTargets(None, &self.lamp_view);
            context.OMSetDepthStencilState(&self.solid, 0);
            context.ClearDepthStencilView(&self.lamp_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            context.RSSetViewports(Some(&[window(LAMP, LAMP)]));
            context.VSSetShader(&self.corner_lamp, None);
            context.PSSetShader(None, None);
            for thing in things.iter().filter(|thing| thing.material.color.a > 200) {
                self.put(thing, studio.floor, Kind::Plain, 1.0);
            }

            context.OMSetRenderTargets(Some(&[Some(film.paint_view.clone())]), &film.depth_view);
            context.ClearRenderTargetView(&film.paint_view, &[0.0; 4]);
            context.ClearDepthStencilView(&film.depth_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.RSSetViewports(Some(&[window(size.0, size.1)]));
            context.VSSetShader(&self.corner, None);
            context.PSSetShader(&self.paint, None);
            context.PSSetSamplers(0, Some(&[Some(self.linear.clone()), Some(self.nearer.clone())]));
            context.PSSetShaderResources(1, Some(&[Some(self.lamp.clone())]));
            if studio.mirror {
                for thing in things {
                    self.put(thing, studio.floor, Kind::Mirrored, 1.0);
                }
                context.ClearDepthStencilView(&film.depth_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            }
            if studio.shadow > 0.0 {
                context.OMSetDepthStencilState(&self.seen, 0);
                let floor = Thing {
                    mesh: &self.floor,
                    at: [middle[0], studio.floor, middle[2]],
                    turn: [0.0; 3],
                    size: [reach * 7.0; 3],
                    material: Material::new(Color::BLACK, 0.0, 1.0),
                    skin: None,
                };
                self.put(&floor, studio.floor, Kind::Floor, 1.0);
                context.OMSetDepthStencilState(&self.solid, 0);
            }
            for thing in things {
                self.put(thing, studio.floor, Kind::Plain, 1.0);
            }
            context.ResolveSubresource(&film.done, 0, &film.paint, 0, DXGI_FORMAT_B8G8R8A8_UNORM);
            context.OMSetRenderTargets(None, None);
            context.PSSetShaderResources(1, Some(&[None]));
        }
        self.films[at].stamp = Some(stamp);
        self.films[at].fresh = true;
        self.show(canvas, at, rect)
    }

    fn show(&mut self, canvas: &Canvas, at: usize, rect: Rect) -> Result<()> {
        let film = &mut self.films[at];
        // SAFETY: the texture is live and has the format that is named; the mapped memory is
        // only read within its rows and unmapped once.
        let picture = unsafe {
            if self.shared {
                if film.picture.is_none() {
                    let surface: IDXGISurface = film.done.cast()?;
                    let about = D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        ..Default::default()
                    };
                    let context: ID2D1DeviceContext = canvas.target.cast()?;
                    let bitmap = context.CreateBitmapFromDxgiSurface(&surface, Some(&about))?;
                    film.picture = Some(Picture(bitmap.cast()?));
                }
                got(film.picture.clone())?
            } else if let Some(known) = film.picture.as_ref().filter(|_| !film.fresh) {
                known.clone()
            } else {
                let read = got(film.read.as_ref())?;
                self.context.CopyResource(read, &film.done);
                let mut seen = D3D11_MAPPED_SUBRESOURCE::default();
                self.context.Map(read, 0, D3D11_MAP_READ, 0, Some(&mut seen))?;
                let (w, h) = (film.size.0 as usize, film.size.1 as usize);
                let mut pixels = Vec::with_capacity(w * h * 4);
                for row in 0..h {
                    let from = seen.pData.cast::<u8>().add(row * seen.RowPitch as usize);
                    pixels.extend_from_slice(std::slice::from_raw_parts(from, w * 4));
                }
                self.context.Unmap(read, 0);
                let picture = Picture::new(canvas.target, film.size.0, film.size.1, &pixels)?;
                film.picture = Some(picture.clone());
                picture
            }
        };
        film.fresh = false;
        canvas.picture(&picture, rect, 0.0, 1.0);
        if self.shared {
            // The next scene goes into the same picture, so this one has to be drawn now.
            // SAFETY: between BeginDraw and EndDraw.
            unsafe { canvas.target.Flush(None, None)? };
        }
        Ok(())
    }
}

/// The same number for the same scene.
fn stamp(studio: &Studio, things: &[Thing]) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    // Every number of the camera and the light is in its text.
    format!("{studio:?}").hash(&mut hash);
    for thing in things {
        (thing.mesh.id, thing.skin.map(|skin| skin.1)).hash(&mut hash);
        format!("{:?}{:?}{:?}{:?}", thing.at, thing.turn, thing.size, thing.material).hash(&mut hash);
    }
    hash.finish()
}

#[derive(Clone, Copy)]
enum Kind {
    Plain,
    Mirrored,
    Floor,
}

fn mesh(device: &ID3D11Device, solid: &Solid) -> Result<Mesh> {
    // An empty text is a body without triangles.
    let nothing = Solid { corners: vec![Corner::default(); 3], triangles: vec![0, 0, 0] };
    let solid = if solid.is_empty() { &nothing } else { solid };
    let (low, high) = solid.bounds();
    Ok(Mesh {
        corners: buffer(device, &solid.corners, D3D11_BIND_VERTEX_BUFFER)?,
        triangles: buffer(device, &solid.triangles, D3D11_BIND_INDEX_BUFFER)?,
        count: solid.triangles.len() as u32,
        id: next_id(),
        low,
        high,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle uses corners that exist, and every normal has a length of one.
    fn sound(solid: &Solid) {
        assert!(!solid.is_empty() && solid.triangles.len().is_multiple_of(3));
        assert!(solid.triangles.iter().all(|i| (*i as usize) < solid.corners.len()));
        for corner in &solid.corners {
            let length = dot(corner.normal, corner.normal).sqrt();
            assert!((length - 1.0).abs() < 0.01, "{corner:?}");
        }
    }

    #[test]
    fn bodies_are_closed_and_their_normals_point_outwards() {
        sound(&Solid::sheet(2.0, 1.0));
        sound(&Solid::ball(1.0, 12));
        sound(&Solid::ring(1.0, 0.2, 12));
        sound(&Solid::land(&[0.0, 0.2, 0.1, 0.4, 0.0, 0.3], 3, 2.0, 1.0));
        for corner in &Solid::ball(1.0, 12).corners {
            assert!(dot(corner.at, corner.normal) > 0.9, "{corner:?}");
        }
        let square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let faces = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for line in [square.clone(), square.into_iter().rev().collect()] {
            let body = Solid::extruded(&faces, &[line], 0.4, 0.02);
            sound(&body);
            let (low, high) = body.bounds();
            assert!((high[2] - low[2] - 0.4).abs() < 1e-5 && high[0] > 1.0 && low[0] < 0.0);
            // Seen from its middle, every side looks away.
            for corner in body.corners.iter().filter(|corner| corner.normal[2] == 0.0) {
                let out = sub(corner.at, [0.5, 0.5, corner.at[2]]);
                assert!(dot(out, corner.normal) > 0.0, "{corner:?}");
            }
        }
        assert!(Solid::land(&[1.0], 1, 1.0, 1.0).is_empty());
    }

    #[test]
    fn the_camera_sees_what_it_looks_at_in_the_middle() {
        let studio = Studio { around: 0.6, above: 0.3, to: [1.0, 2.0, 3.0], ..Default::default() };
        let (x, y) = studio.seen(studio.to, 1.6);
        assert!((x - 0.5).abs() < 1e-4 && (y - 0.5).abs() < 1e-4);
        let straight = Studio::default();
        let (w, h) = straight.plane(2.0);
        let (x, y) = straight.seen([w / 2.0, h / 2.0, 0.0], 2.0);
        assert!((x - 1.0).abs() < 1e-3 && y.abs() < 1e-3, "{x} {y}");
        let turn = turned([0.3, -0.7, 1.1]);
        let back = mul(&turn, &std::array::from_fn(|r| std::array::from_fn(|c| turn[c][r])));
        for (r, row) in back.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                assert!((value - f32::from(u8::from(r == c))).abs() < 1e-5);
            }
        }
    }
}
