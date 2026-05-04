#![feature(generic_arg_infer, stmt_expr_attributes)]

extern crate std;

use common::{
    AreaHeader, AxisElem, Background, Billboard, ColorConstants, Event, Face, FigureTri,
    ModelPoint, ModelTri, ModelVert, Node, NodeKind, OrderedAxes, OrderedTri, Range, Stage,
    StageTri, Surface, SurfaceKind, Texture,
};
use math::{F, F16, F32};

use bytemuck::Zeroable;
use gba::video::Color;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    f32::consts::TAU,
    fs, io,
    num::NonZeroU16,
    path::PathBuf,
};
use vek::*;

fn parse_mat_attr<'a>(
    mat: &'a str,
    obj_fname: &str,
) -> (
    Surface,
    Option<Vec2<f32>>, // uv_anim
    bool,              // double-sided
    bool,              // invisible
    bool,              // billboard
    Option<&'a str>,   // node
    Option<&'a str>,   // face
    Option<usize>,     // transparent
    bool,              // also_geometry
) {
    let mut uv_anim = None;
    let mut double_sided = false;
    let mut is_invisible = false;
    let mut is_billboard = false;
    let mut node = None;
    let mut face = None;
    let mut transparent = None;
    let mut also_geometry = false;
    let surface = Surface(if let Some((_, attr)) = mat.rsplit_once(':') {
        attr.split(',').fold(0, |a, attr| {
            let mut parts = attr.split('=').map(str::trim);
            a | match (parts.next(), parts.next()) {
                (Some("slide"), None) => SurfaceKind::Slide as u16,
                (Some("slippery"), None) => SurfaceKind::Slippery as u16,
                (Some("unsolid"), None) => SurfaceKind::Unsolid as u16,
                (Some("floor"), None) => SurfaceKind::Floor as u16,
                (Some("monkeybars"), None) => SurfaceKind::Monkeybars as u16,
                (Some("billboard"), None) => {
                    is_billboard = true;
                    0
                }
                (Some("node"), Some(n)) => {
                    node = Some(n);
                    0
                }
                (Some("face"), Some(f)) => {
                    face = Some(f);
                    0
                }
                (Some("animate_u"), Some(n)) => {
                    uv_anim.get_or_insert(Vec2::zero()).x = n.parse().unwrap();
                    SurfaceKind::AnimateUV as u16
                }
                (Some("animate_v"), Some(n)) => {
                    uv_anim.get_or_insert(Vec2::zero()).y = n.parse().unwrap();
                    SurfaceKind::AnimateUV as u16
                }
                (Some("double_sided"), None) => {
                    double_sided = true;
                    0
                }
                (Some("invisible"), None) => {
                    is_invisible = true;
                    0
                }
                (Some("transparent"), Some(tint)) => {
                    transparent = Some(match tint {
                        "darken" => 0,
                        "lighten" => 1,
                        "water" => 2,
                        _ => panic!("no such transparent kind '{tint}'"),
                    });
                    0
                }
                (Some("also_geometry"), None) => {
                    also_geometry = true;
                    0
                }
                (Some("doorway"), None) => {
                    also_geometry = true;
                    is_invisible = true;
                    SurfaceKind::Doorway as u16
                }
                attr => {
                    eprintln!(
                        "---- WARNING ---- Unrecognised surface attribute {attr:?} in {obj_fname}"
                    );
                    0
                }
            }
        })
    } else {
        0
    });

    (
        surface,
        uv_anim,
        double_sided,
        is_invisible,
        is_billboard,
        node,
        face,
        transparent,
        also_geometry,
    )
}

struct ModelData<Tri> {
    points: Vec<ModelPoint>,
    tris: Vec<Tri>,
    billboards: Vec<Billboard>,
    textures: Vec<Texture>,
    axes: OrderedAxes<Vec<AxisElem>>,
    // (axis_offset, tri_index)
    tri_axes: Vec<OrderedTri>,
    segments: Vec<(String, OrderedAxes<Range<u16>>)>,
    // (name, position, ori, parent_segment)
    nodes: Vec<(String, Vec3<f32>, f32, u16)>,
}

impl<Tri: ModelTri> ModelData<Tri> {
    pub fn generate<const IS_KEYFRAME: bool>(
        asset_dir: &str,
        obj_fname: &str,
        mtl_fname: &str,
        shading_base: f32,
        shading: f32,
        sun_dir: Vec3<f32>,
        supports_underwater: bool,
        is_figure: bool,
        palette: &[exoquant::Color],
        faces: &BTreeMap<String, Face<ConfigMode>>,
    ) -> Self {
        println!("cargo::rerun-if-changed={}/{}", asset_dir, obj_fname);
        println!("cargo::rerun-if-changed={}/{}", asset_dir, mtl_fname);

        let obj_fname = format!("{}/{}", asset_dir, obj_fname);
        println!("Attempting to open {obj_fname:?}...");
        let model =
            wavefront::Obj::from_reader(io::BufReader::new(fs::File::open(&obj_fname).unwrap()))
                .unwrap();
        let mtl_fname = format!("{}/{}", asset_dir, mtl_fname);
        // println!("Attempting to open {mtl_fname:?}...");
        let mtl = fs::read_to_string(mtl_fname).unwrap();

        let mut images = HashMap::new();
        let mut textures = Vec::new();
        let mut texture_map = HashMap::new();
        let mut material_map = HashMap::new();

        let mut gen_texture = |textures: &mut Vec<_>, mat, intensity: f32| {
            const INTENSITY_LEVELS: u32 = 6;
            let intensity_disc =
                (intensity * INTENSITY_LEVELS as f32 / shading.max(0.01)).round() as u32;

            material_map
                .entry(mat)
                .or_insert_with(|| {
                    let mat_line = format!("newmtl {mat}");
                    let texture = mtl
                        .lines()
                        .skip_while(|l| !l.contains(&mat_line))
                        .filter_map(|l| l.strip_prefix("map_Kd ").or(l.strip_prefix("map_d ")))
                        .next()?
                        .replace("\\", "/");
                    let texture = texture.trim_start_matches("/");
                    Some(format!("{}/{texture}", asset_dir))
                })
                .clone()
                .and_then(|fname| {
                    *texture_map
                        .entry((fname.clone(), intensity_disc))
                        .or_insert_with(|| {
                            // println!("Attempting to open {fname:?}...");
                            let img = images.entry(fname.clone()).or_insert_with(|| {
                                println!("cargo::rerun-if-changed={fname}");
                                image::load(
                                    io::BufReader::new(fs::File::open(&fname).unwrap()),
                                    image::ImageFormat::Png,
                                )
                                .unwrap()
                                .into_rgba8()
                            });

                            let mut tex_transparent = false;

                            let texture_id = textures.len();
                            textures.push(Texture {
                                texels: [
                                    make_mipmap(
                                        0,
                                        1,
                                        false,
                                        intensity,
                                        &mut tex_transparent,
                                        &img,
                                        palette,
                                    ),
                                    make_mipmap(
                                        2,
                                        1,
                                        false,
                                        intensity,
                                        &mut tex_transparent,
                                        &img,
                                        palette,
                                    ),
                                ],
                            });

                            let texture_water_id = if supports_underwater {
                                let texture_water_id = textures.len();
                                textures.push(Texture {
                                    texels: [
                                        make_mipmap(
                                            0,
                                            1,
                                            true,
                                            intensity,
                                            &mut tex_transparent,
                                            &img,
                                            palette,
                                        ),
                                        make_mipmap(
                                            2,
                                            1,
                                            true,
                                            intensity,
                                            &mut tex_transparent,
                                            &img,
                                            palette,
                                        ),
                                    ],
                                });
                                texture_water_id
                            } else {
                                texture_id
                            };

                            let (n, total) =
                                img.pixels().fold((0, Vec3::zero()), |(n, total), px| {
                                    (n + 1, total + Vec4::<u8>::from(px.0).xyz().as_())
                                });
                            let avg_color = total / n as f32;

                            // Find the most common colour
                            let mut palette_count = [0; 256];
                            // Don't include transparents
                            for texel in textures[texture_id].texels[0] {
                                palette_count[texel as usize] += 1;
                            }
                            let flat_color = palette_count
                                .iter()
                                .enumerate()
                                .skip(1)
                                .max_by_key(|(_, count)| *count)
                                .unwrap()
                                .0;

                            Some((
                                texture_id,
                                texture_water_id,
                                avg_color,
                                tex_transparent,
                                flat_color as u16,
                            ))
                        })
                })
        };

        let mut points = Vec::new();
        let mut tris = Vec::new();
        let mut billboards = Vec::new();
        let mut nodes = Vec::new();
        let mut tri_axes = Vec::new();
        let mut segments = Vec::new();

        for pos in model.positions() {
            let p = Vec3::<f32>::from(*pos).map(|e| F16::from_raw::<8>((e * 1000.0) as i16));
            // Swap y and z because y = up is stupid. Mirror x accordingly.
            points.push(ModelPoint {
                pos: Vec3::new(-p.x, p.z, p.y),
            });
        }

        // The number of floors attached to each edge
        // ([a, b], [(c, norm)]*)
        let mut edge_face_floors =
            HashMap::<_, ([Vec3<f32>; 2], Vec<(Vec3<f32>, Vec3<f32>)>)>::new();
        for tri in model.triangles() {
            let get_pos = |idx: usize| {
                let p = Vec3::<f32>::from(tri.vertices()[idx].position());
                Vec3::new(-p.x, p.z, p.y)
            };
            let norm = (get_pos(0) - get_pos(1))
                .cross(get_pos(2) - get_pos(0))
                .normalized();
            for i in 0..3 {
                let mut edge = [
                    tri.vertices()[i].position_index(),
                    tri.vertices()[(i + 1) % 3].position_index(),
                ];
                edge.sort();

                let (a, b, c) = (get_pos(i), get_pos((i + 1) % 3), get_pos((i + 2) % 3));

                edge_face_floors
                    .entry(edge)
                    .or_insert(([a, b], Vec::new()))
                    .1
                    .push((c, norm));
            }
        }
        let is_ledge = |a: usize, b: usize| {
            let mut edge = [a, b];
            edge.sort();
            edge_face_floors
                .get(&edge)
                // Ledges must have only 2 connecting faces
                .map_or(false, |([a, b], extra)| match extra.as_slice() {
                    [(c0, norm0), (c1, norm1)] => {
                        let is_convex = |c0, norm0, c1: Vec3<f32>, norm1| {
                            if (c1 - a).dot(norm0) > 0.0 {
                                false
                            } else {
                                norm0.dot(norm1) < 0.35
                            }
                        };
                        // An edge is only a ledge if...
                        // - it has exactly two faces meeting it
                        // - It has a gradient that is close to horizontal
                        (a - b).normalized().z.abs() < 0.5
                            // - The faces meeting it have an angle of > ~250 degrees between them
                            && is_convex(*c0, *norm0, *c1, *norm1)
                            && is_convex(*c1, *norm1, *c0, *norm0)
                    }
                    _ => false,
                })
        };

        for (obj_name, obj) in model.objects() {
            let obj_tri_start = tris.len();
            let mut invisible_tris = Vec::new();
            for poly in obj.polygons() {
                let mat = poly.material().map_or("", |m| m.name());

                // Parse surface properties
                let (
                    surface,
                    uv_anim,
                    double_sided,
                    invisible,
                    is_billboard,
                    node,
                    face,
                    transparent,
                    also_geometry,
                ) = parse_mat_attr(mat, &obj_fname);
                let uv_anim = uv_anim.unwrap_or_else(Vec2::zero);

                let get_pos =
                    |i: usize| points[poly.vertices().nth(i).unwrap().position_index()].pos;

                let points_iter = poly
                    .vertices()
                    .map(|v| points[v.position_index()].pos_fixed().map(|e| e.to_f32()));
                // Find average of points to calculate centre of billboard
                // TODO: More ways to customise this
                let origin: Vec3<f32> =
                    points_iter.clone().sum::<Vec3<f32>>() / poly.vertices().len() as f32;
                let min = points_iter
                    .clone()
                    .fold(origin, |min, p| Vec3::partial_min(min, p));
                let max = points_iter
                    .clone()
                    .fold(origin, |max, p| Vec3::partial_max(max, p));

                // Special case: billboards
                if is_billboard {
                    let tex = gen_texture(&mut textures, mat, 1.0);
                    let tex_id = tex.map_or(0, |e| e.0) as u16;
                    let color = tex.map_or(0, |t| t.4);

                    billboards.push(Billboard {
                        angle: F32::zero(),
                        origin: ModelPoint::from_fixed(origin.map(F32::from_f32)),
                        bounds_min: Vec2::new(min.x - origin.x, min.z - origin.z)
                            .map(F16::from_f32),
                        bounds_max: Vec2::new(max.x - origin.x, max.z - origin.z)
                            .map(F16::from_f32),
                        tex_id,
                        color,
                        _pad: 0,
                    });
                } else {
                    if let Some(node) = node {
                        let norm = (get_pos(0) - get_pos(1))
                            .map(|e| e.to_f32())
                            .cross((get_pos(2) - get_pos(0)).map(|e| e.to_f32()));
                        let ori = norm[0].atan2(norm[1]);
                        nodes.push((
                            node.to_string(),
                            origin.xy().with_z(min.z),
                            ori,
                            segments.len() as u16,
                        ));

                        if !also_geometry {
                            continue;
                        }
                    }

                    for tri in poly.triangles() {
                        let tri_idx = tris.len() as u16;

                        let a = get_pos(0).map(F16::to_f32);
                        let b = get_pos(1).map(F16::to_f32);
                        let c = get_pos(2).map(F16::to_f32);

                        let norm = (a - b).cross(c - b).normalized();
                        let intensity =
                            Lerp::lerp(1.0, 0.5 + norm.dot(-sun_dir) * 0.5 + shading_base, shading);

                        // Fetch texture
                        let tex = if IS_KEYFRAME || invisible {
                            None
                        } else {
                            gen_texture(&mut textures, mat, intensity)
                        };

                        let vert = |i: usize| ModelVert {
                            point: tri.vertices()[i].position_index() as u16,
                            uv: Vec2::new(
                                F::<i16, _>::from_f32(
                                    tri.vertices()[i].uv().unwrap_or_default()[0] * 32.0,
                                ),
                                F::<i16, _>::from_f32(
                                    tri.vertices()[i].uv().unwrap_or_default()[1] * 32.0,
                                ),
                            ),
                        };

                        let obj_color = if let Some((_, _, avg_color, _, _)) = tex {
                            avg_color
                        } else {
                            Vec3::broadcast(255.0)
                        };

                        let (a, b, c) = (vert(0), vert(1), vert(2));
                        let min = Vec3::new(
                            get_pos(0).x.min(get_pos(1).x).min(get_pos(2).x),
                            get_pos(0).y.min(get_pos(1).y).min(get_pos(2).y),
                            get_pos(0).z.min(get_pos(1).z).min(get_pos(2).z),
                        );
                        let max = Vec3::new(
                            get_pos(0).x.max(get_pos(1).x).max(get_pos(2).x),
                            get_pos(0).y.max(get_pos(1).y).max(get_pos(2).y),
                            get_pos(0).z.max(get_pos(1).z).max(get_pos(2).z),
                        );
                        let norm = norm.map(|e| F16::from_f32(e));
                        assert!(
                            norm != Vec3::broadcast(F16::zero()),
                            "material `{}` in `{}`",
                            poly.material().unwrap().name(),
                            obj_fname
                        );
                        let tex_id = tex.map_or(0, |e| e.0) as u16;
                        let tex_water = tex.map_or(0, |e| e.1) as u16;
                        let flat_color = tex.map_or(0, |t| t.4);
                        let color = if let Some(kind) = transparent {
                            kind as u16 | 0xC000
                        } else if let Some((tex_id, _, _, alpha, _)) = tex {
                            // Calculate an appropriate colour from the triangle by finding the most common texel within the triangle's area
                            let uvs = [0, 1, 2].map(|i| {
                                (Vec3::<f32>::from(tri.vertices()[i].uv().unwrap_or_default()).xy()
                                    * 32.0)
                                    .as_::<i32>()
                            });
                            let uv_range = Aabr::new_empty(uvs[0])
                                .expanded_to_contain_point(uvs[1])
                                .expanded_to_contain_point(uvs[2]);
                            let texel_at = |p: Vec2<i32>| {
                                textures[tex_id].texels[0]
                                    [(p.y.rem_euclid(32) * 32 + p.x.rem_euclid(32)) as usize]
                            };
                            let mut palette_counts = [0; 256];
                            for x in uv_range.min.x..=uv_range.max.x {
                                for y in uv_range.min.y..=uv_range.max.y {
                                    let p = Vec2::new(x, y);
                                    let mask = [0, 1, 2]
                                        .map(|i| p.determine_side(uvs[i], uvs[(i + 1) % 3]) >= 0);
                                    if mask == [true; 3] || mask == [false; 3] {
                                        palette_counts[texel_at(p) as usize] += 1;
                                    }
                                }
                            }
                            palette_counts
                                .iter()
                                .enumerate()
                                .skip(1)
                                .filter(|(_, count)| **count >= 1)
                                .max_by_key(|(_, count)| *count)
                                .map(|(idx, _)| idx as u8)
                                .unwrap_or(texel_at(uvs[0])) as u16
                                | (0x8000 * alpha as u16)
                        } else {
                            flat_color
                        };
                        let uv_anim = uv_anim.map(|e| F16::from_f32(e * 32.0));
                        let face = face.map(|f| {
                            NonZeroU16::new(
                                faces
                                    .keys()
                                    .enumerate()
                                    .find(|(_, k)| *k == f)
                                    .expect("no such face")
                                    .0 as u16
                                    + 1,
                            )
                            .unwrap()
                        });

                        let mut tri_vec = if invisible {
                            &mut invisible_tris
                        } else {
                            &mut tris
                        };

                        let ledges = if norm.z.to_f32() > 0.5 {
                            [
                                is_ledge(a.point as usize, b.point as usize),
                                is_ledge(b.point as usize, c.point as usize),
                                is_ledge(c.point as usize, a.point as usize),
                            ]
                        } else {
                            [false; 3]
                        };

                        tri_vec.push(Tri::new(
                            a, b, c, norm, min, max, tex_id, tex_water, color, surface, face,
                            uv_anim, ledges,
                        ));

                        // If the triangle is double-sided, duplicate it but reversed so it's visible from both sides
                        if (is_figure && tex.map_or(false, |e| e.3)) || double_sided {
                            tri_vec.push(Tri::new(
                                a,
                                c,
                                b,
                                -norm,
                                min,
                                max,
                                tex_id,
                                tex_water,
                                color,
                                surface,
                                face,
                                uv_anim,
                                [ledges[2], ledges[1], ledges[0]],
                            ));
                        }
                    }
                }
            }

            // Generate a list of ordered axes indices, adding it to the `tri_axes` buffer
            let mut gen_axis_dir = |dir| {
                let start = tri_axes.len();
                tri_axes.extend((obj_tri_start..tris.len()).map(|tri_idx| {
                    let tri = &tris[tri_idx];
                    let axis_offset = tri
                        .verts()
                        .iter()
                        .map(|v| points[v.point as usize].pos_fixed().dot(dir))
                        .min()
                        .unwrap()
                        .cast();
                    OrderedTri {
                        axis_offset,
                        tri_idx: tri_idx as u16,
                    }
                }));
                let end = tri_axes.len();
                tri_axes[start..end].sort_by_key(|tri| tri.axis_offset);
                (start as u16..end as u16).into()
            };

            let ordered_axes = OrderedAxes {
                neg_x: gen_axis_dir(Vec3::unit_x()),
                pos_x: gen_axis_dir(-Vec3::unit_x()),
                neg_y: gen_axis_dir(Vec3::unit_y()),
                pos_y: gen_axis_dir(-Vec3::unit_y()),
                neg_z: gen_axis_dir(Vec3::unit_z()),
                pos_z: gen_axis_dir(-Vec3::unit_z()),
            };

            segments.push((obj_name.to_string(), ordered_axes));

            tris.append(&mut invisible_tris);
        }

        let mut axis_pos_x = Vec::new();
        let mut axis_neg_x = Vec::new();
        let mut axis_pos_y = Vec::new();
        let mut axis_neg_y = Vec::new();
        let mut axis_pos_z = Vec::new();
        let mut axis_neg_z = Vec::new();

        if !IS_KEYFRAME {
            for (tri_idx, tri) in tris.iter().enumerate() {
                let tri_idx = tri_idx as u16;
                let get_pos = |v: &ModelVert| points[v.point as usize].pos;

                axis_pos_x.push(AxisElem {
                    tri_idx,
                    axis_test: get_pos(&tri.verts()[0])
                        .x
                        .max(get_pos(&tri.verts()[1]).x)
                        .max(get_pos(&tri.verts()[2]).x),
                });
                axis_neg_x.push(AxisElem {
                    tri_idx,
                    axis_test: -get_pos(&tri.verts()[0])
                        .x
                        .min(get_pos(&tri.verts()[1]).x)
                        .min(get_pos(&tri.verts()[2]).x),
                });
                axis_pos_y.push(AxisElem {
                    tri_idx,
                    axis_test: get_pos(&tri.verts()[0])
                        .y
                        .max(get_pos(&tri.verts()[1]).y)
                        .max(get_pos(&tri.verts()[2]).y),
                });
                axis_neg_y.push(AxisElem {
                    tri_idx,
                    axis_test: -get_pos(&tri.verts()[0])
                        .y
                        .min(get_pos(&tri.verts()[1]).y)
                        .min(get_pos(&tri.verts()[2]).y),
                });
                axis_pos_z.push(AxisElem {
                    tri_idx,
                    axis_test: get_pos(&tri.verts()[0])
                        .z
                        .max(get_pos(&tri.verts()[1]).z)
                        .max(get_pos(&tri.verts()[2]).z),
                });
                axis_neg_z.push(AxisElem {
                    tri_idx,
                    axis_test: -get_pos(&tri.verts()[0])
                        .z
                        .min(get_pos(&tri.verts()[1]).z)
                        .min(get_pos(&tri.verts()[2]).z),
                });
            }

            let order = |e: &AxisElem, axis: Vec3<f32>| {
                let t = &tris[e.tri_idx as usize];
                let get_pos = |i| {
                    let p = Vec3::from(model.positions()[i]) * 1000.0;
                    Vec3::new(-p.x, p.z, p.y)
                };
                let a = get_pos(t.verts()[0].point as usize);
                let b = get_pos(t.verts()[1].point as usize);
                let c = get_pos(t.verts()[2].point as usize);
                // a.dot(axis).min(b.dot(axis)).min(c.dot(axis)) as i32
                a.dot(axis).max(b.dot(axis)).max(c.dot(axis)) as i32
                // (a.dot(axis) + b.dot(axis) + c.dot(axis)) as i32
            };

            use core::cmp::Ordering;

            axis_pos_x.sort_by_key(|e| order(e, -Vec3::unit_x()));
            axis_neg_x.sort_by_key(|e| order(e, Vec3::unit_x()));
            axis_pos_y.sort_by_key(|e| order(e, -Vec3::unit_y()));
            axis_neg_y.sort_by_key(|e| order(e, Vec3::unit_y()));
            axis_pos_z.sort_by_key(|e| order(e, -Vec3::unit_z()));
            axis_neg_z.sort_by_key(|e| order(e, Vec3::unit_z()));
        }

        ModelData {
            points,
            tris,
            billboards,
            textures,
            axes: OrderedAxes {
                pos_x: axis_pos_x,
                neg_x: axis_neg_x,
                pos_y: axis_pos_y,
                neg_y: axis_neg_y,
                pos_z: axis_pos_z,
                neg_z: axis_neg_z,
            },
            tri_axes,
            segments,
            nodes,
        }
    }

    fn axes_to_arrays<const N: usize>(&self) -> Result<OrderedAxes<[AxisElem; N]>, ()> {
        Ok(OrderedAxes {
            pos_x: *<&[_; N]>::try_from(&self.axes.pos_x[..]).map_err(|_| {
                println!(
                    "---- ERROR ---- {} is the wrong length",
                    self.axes.pos_x.len()
                )
            })?,
            neg_x: *<&[_; N]>::try_from(&self.axes.neg_x[..]).map_err(|_| {
                println!(
                    "---- ERROR ---- {} is the wrong length",
                    self.axes.neg_x.len()
                )
            })?,
            pos_y: *<&[_; N]>::try_from(&self.axes.pos_y[..]).map_err(|_| {
                println!(
                    "---- ERROR ---- {} is the wrong length",
                    self.axes.pos_y.len()
                )
            })?,
            neg_y: *<&[_; N]>::try_from(&self.axes.neg_y[..]).map_err(|_| {
                println!(
                    "---- ERROR ---- {} is the wrong length",
                    self.axes.neg_y.len()
                )
            })?,
            pos_z: *<&[_; N]>::try_from(&self.axes.pos_z[..]).map_err(|_| {
                println!(
                    "---- ERROR ---- {} is the wrong length",
                    self.axes.pos_z.len()
                )
            })?,
            neg_z: *<&[_; N]>::try_from(&self.axes.neg_z[..]).map_err(|_| {
                println!(
                    "---- ERROR ---- {} is the wrong length",
                    self.axes.neg_z.len()
                )
            })?,
        })
    }
}

impl ModelData<StageTri> {
    fn generate_grid(&self) -> (Vec<u16>, [[Range<u16>; 64]; 64]) {
        let mut tri_ids = Vec::new();
        let mut grid = [[(0..0).into(); 64]; 64];

        for j in 0..64 {
            for i in 0..64 {
                let border = 0.75;

                let grid_pos = |e: usize| e as f32;
                let grid_cell = Aabr {
                    min: (Vec2::new(i, j).map(grid_pos) - 32.0) * Stage::GRID_SCALE as f32,
                    max: (Vec2::new(i + 1, j + 1).map(grid_pos) - 32.0) * Stage::GRID_SCALE as f32,
                };

                let tri_start = tri_ids.len();
                for (tri_idx, tri) in self.tris.iter().enumerate() {
                    // Only include solid surfaces
                    if tri.surface.is(SurfaceKind::Unsolid) {
                        continue;
                    }

                    let get_vert_pos =
                        |v: ModelVert| self.points[v.point as usize].pos_fixed().xy();
                    let in_cell = grid_cell.collides_with_aabr(Aabr {
                        min: Vec2::<F32>::min(
                            Vec2::min(get_vert_pos(tri.verts()[0]), get_vert_pos(tri.verts()[1])),
                            get_vert_pos(tri.verts()[2]),
                        )
                        .map(|e| e.to_f32() - border),
                        max: Vec2::<F32>::max(
                            Vec2::max(get_vert_pos(tri.verts()[0]), get_vert_pos(tri.verts()[1])),
                            get_vert_pos(tri.verts()[2]),
                        )
                        .map(|e| e.to_f32() + border),
                    });
                    if in_cell {
                        tri_ids.push(tri_idx as u16);
                    }
                }
                let tri_end = tri_ids.len();
                grid[j][i] = (tri_start as u16..tri_end as u16).into();
            }
        }

        (tri_ids, grid)
    }
}

fn make_mipmap(
    mip: isize,
    skip: usize,
    underwater: bool,
    intensity: f32,
    tex_transparent: &mut bool,
    img: &image::RgbaImage,
    palette: &[exoquant::Color],
) -> [u8; 32 * 32] {
    let mut texels = [0; 32 * 32];
    for j in 0..32 {
        for i in 0..32 {
            let px_at = |x, y| {
                img.get_pixel(
                    ((x as f32 / 32.0).rem_euclid(1.0) * img.width() as f32) as u32,
                    ((y as f32 / 32.0).rem_euclid(1.0) * img.height() as f32) as u32,
                )
                .0
            };

            let lighting = |col: Vec3<f32>| {
                let lit = col * intensity;
                if underwater {
                    Lerp::lerp(lit, Vec3::new(0.0, 0.2, 1.0) * 256.0, 0.5)
                } else {
                    lit
                }
            };

            let mut palette_counts = [0; 256];
            let mut total_col = Vec3::<f32>::zero();
            let mut samples = 0;
            for l in (-mip..mip + 1).step_by(skip) {
                for k in (-mip..mip + 1).step_by(skip) {
                    // TODO: Take transparency into account here!
                    let px = Vec4::<u8>::from(px_at(i as isize + k, j as isize + l));
                    if px.w >= 128 {
                        let col = px.xyz().as_();
                        total_col += col;
                        samples += 1;

                        let idx = closest_palette_idx(palette, lighting(px.xyz().as_()));
                        palette_counts[idx as usize] += 1;
                    }
                }
            }
            let col = lighting(
                (((total_col / samples as f32) - 128.0) * (1.0 + mip as f32 * 0.25)) + 128.0,
            );
            let transparent = px_at(i as isize, j as isize)[3] < 128;
            // Texture gets flipped vertically
            texels[(31 - j) * 32 + i] = if transparent {
                *tex_transparent = true;
                0
            } else {
                palette_counts
                    .iter()
                    .enumerate()
                    .skip(1)
                    .filter(|(_, count)| **count >= 1)
                    .max_by_key(|(_, count)| *count)
                    .map(|(idx, _)| idx as u8)
                    .unwrap_or(0)
                // closest_palette_idx(palette, col)
            };
        }
    }

    texels
}

fn make_texture(fname: &str, palette: &[exoquant::Color]) -> Texture {
    println!("cargo::rerun-if-changed={}", fname);
    let img = image::load(
        io::BufReader::new(fs::File::open(fname).unwrap()),
        image::ImageFormat::Png,
    )
    .unwrap()
    .into_rgba8();

    Texture {
        texels: [
            make_mipmap(0, 1, false, 1.0, &mut false, &img, palette),
            make_mipmap(1, 1, false, 1.0, &mut false, &img, palette),
        ],
    }
}

use std::path::Path;
fn find_colors(dir: impl AsRef<Path>, colors: &mut exoquant::Histogram) {
    println!("Searching path {:?} for palette images...", dir.as_ref());
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let entry_path = entry.path();

        if entry.file_type().unwrap().is_dir() {
            find_colors(&entry_path, colors);
        } else if entry_path
            .extension()
            .map_or(false, |e| e.to_str() == Some("png"))
        {
            // println!("Found image for palette generation: {entry_path:?}");
            for (_, _, px) in image::load(
                io::BufReader::new(fs::File::open(&entry_path).unwrap()),
                image::ImageFormat::Png,
            )
            .unwrap_or_else(|e| panic!("Failed to open {entry_path:?}: {e}"))
            .into_rgba8()
            .enumerate_pixels()
            {
                // Light intensity variations
                // TODO: Don't do this here, apply quantisation after lighting
                if px.0[3] == 255 {
                    for light in 0..=6 {
                        colors.extend([exoquant::Color {
                            r: (px.0[0] as f32 * (0.5 + light as f32 / 6.0 * 0.5)) as u8,
                            g: (px.0[1] as f32 * (0.5 + light as f32 / 6.0 * 0.5)) as u8,
                            b: (px.0[2] as f32 * (0.5 + light as f32 / 6.0 * 0.5)) as u8,
                            a: 255,
                        }]);
                    }
                }
            }
        }
    }
}

fn closest_palette_idx(palette: &[exoquant::Color], col: Vec3<f32>) -> u8 {
    palette
        .iter()
        .enumerate()
        // First index is transparent
        .skip(1)
        .min_by_key(|(_, c)| {
            Vec3::new(c.r, c.g, c.b)
                .as_::<i32>()
                .distance_squared(col.as_::<i32>())
        })
        .unwrap()
        .0 as u8
}

fn generate_background(path: impl AsRef<Path>, palette: &[exoquant::Color]) -> Background {
    println!(
        "cargo::rerun-if-changed={}",
        path.as_ref().to_str().unwrap()
    );
    let img = image::load(
        io::BufReader::new(fs::File::open(path).unwrap()),
        image::ImageFormat::Png,
    )
    .unwrap()
    .into_rgb8();
    assert_eq!(
        img.dimensions(),
        (Background::DIM as u32, Background::DIM as u32)
    );

    let mut bg = Background {
        texels: [0; Background::DIM * Background::DIM],
    };

    let img = exoquant::Remapper::new(
        palette,
        &exoquant::SimpleColorSpace::default(),
        &exoquant::ditherer::None, //FloydSteinberg::new(),
    )
    .remap(
        &img.enumerate_pixels()
            .map(|(_, _, c)| exoquant::Color {
                r: c.0[0],
                g: c.0[1],
                b: c.0[2],
                a: 255,
            })
            .collect::<Vec<_>>(),
        Background::DIM,
    );

    for i in 0..Background::DIM.pow(2) {
        // let px = img.get_pixel((i % Background::DIM) as u32, (i / Background::DIM) as u32);
        bg.texels[i] = img[i]; //closest_palette_idx(palette, Vec3::<u8>::from(px.0).map(|e| e as f32));
    }

    bg
}

fn generate_ui_data() {
    let _ = fs::create_dir("processed");

    let ui_tiles = image::open("data/ui_tiles.png").unwrap().into_rgba8();
    println!("cargo::rerun-if-changed=data/ui_tiles.png");
    let ui_tiles = &ui_tiles;
    let ui_tiles = (0..256)
        .flat_map(|tile_idx| {
            (0..64).map(move |px_idx| {
                let x = (tile_idx % 16) * 8 + px_idx % 8;
                let y = (tile_idx / 16) * 8 + px_idx / 8;
                let px = ui_tiles.get_pixel(x, y);
                exoquant::Color {
                    r: px.0[0],
                    g: px.0[1],
                    b: px.0[2],
                    a: px.0[3],
                }
            })
        })
        .collect::<Vec<_>>();

    let (ui_palette, ui_tiles) = exoquant::convert_to_indexed(
        &ui_tiles,
        128, // Width
        256, // Palette size
        &exoquant::optimizer::WeightedKMeans,
        &exoquant::ditherer::None,
    );

    let ui_tiles: [[u8; 128]; 128] = ui_tiles
        .chunks(128)
        .map(|e| e.try_into().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    fs::write("processed/ui_tiles.data", bytemuck::bytes_of(&ui_tiles)).unwrap();

    let ui_palette: [u16; 256] = ui_palette
        .into_iter()
        .map(|c| {
            Color::new()
                .with_red(c.r as u16 / 8)
                .with_green(c.g as u16 / 8)
                .with_blue(c.b as u16 / 8)
                .0
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    fs::write("processed/ui_palette.data", bytemuck::bytes_of(&ui_palette)).unwrap();
}

fn generate_lut_map(
    remap: impl Fn(Vec3<f32>) -> Vec3<f32>,
    palette: &[exoquant::Color],
) -> [u8; 256] {
    let mut mapper = [0; 256];
    for i in 0..mapper.len() {
        let col = palette[i];
        mapper[i] = closest_palette_idx(
            &palette,
            remap(Vec3::new(col.r, col.g, col.b).map(|e| e as f32)),
        );
    }
    mapper
}

#[derive(Deserialize)]
pub struct ConfigMode;

impl common::NodeMode for ConfigMode {
    type Segment = String;
    type SegmentSet = String;
}

#[derive(Deserialize)]
pub struct StartMeta {
    pos: Vec3<f32>,
    ori: f32,
    cam_ori: Option<f32>,
}

#[derive(Deserialize)]
pub struct SegmentMeta {
    segments: Vec<String>,
    start: String,
    sets: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
pub struct AreaMeta {
    model: PathBuf,
    #[serde(default)]
    supports_underwater: bool,
    skybox: PathBuf,
    start: StartMeta,
    #[serde(default)]
    nodes: BTreeMap<String, Node<ConfigMode>>,
    #[serde(default)]
    faces: BTreeMap<String, Face<ConfigMode>>,
    #[serde(default)]
    segmented: Option<SegmentMeta>,
}

#[derive(Deserialize)]
pub struct StageMeta {
    name: String,
    mnemonic: String,
    asset_dir: PathBuf,
    start_area: String,
    areas: BTreeMap<String, AreaMeta>,
}

fn main() {
    let mut failed = false;

    generate_ui_data();

    let mut colors = exoquant::Histogram::new();
    find_colors("data/", &mut colors);
    let palette = exoquant::generate_palette(
        &colors,
        &exoquant::SimpleColorSpace::default(),
        &exoquant::optimizer::WeightedKMeans,
        256,
    )
    .into_iter()
    // .map(|c| Vec3::new(c.r as f32, c.g as f32, c.b as f32))
    .collect::<Vec<_>>();

    // let palette = image::open("data/palette.png").unwrap().into_rgb8();
    // println!("cargo::rerun-if-changed=data/palette.png");
    // let palette = (0..256)
    //     .map(|i| Vec3::<u8>::from(palette.get_pixel(i, 0).0).map(|e| e as f32))
    //     .collect::<Vec<_>>();
    let palette_data: [u16; 256] = palette
        .iter()
        .map(|col| {
            let col = Vec3::new(col.r, col.g, col.b)
                .map(|e| (e as f32 / 256.0 * 32.0 + 0.5).clamp(0.0, 31.0).round() as u16);
            Color::new()
                .with_red(col.x)
                .with_green(col.y)
                .with_blue(col.z)
                .0
        })
        .chain(std::iter::repeat(0))
        .take(256)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();

    fs::write(
        "processed/tree_tex.data",
        bytemuck::bytes_of(&make_texture("data/sprites/tree.png", &palette)),
    )
    .unwrap();
    fs::write(
        "processed/dust_tex.data",
        bytemuck::bytes_of(&make_texture("data/sprites/dust.png", &palette)),
    )
    .unwrap();
    fs::write(
        "processed/shadow_tex.data",
        bytemuck::bytes_of(&make_texture("data/sprites/shadow.png", &palette)),
    )
    .unwrap();
    fs::write(
        "processed/sparkle_tex.data",
        bytemuck::bytes_of(&make_texture("data/sprites/sparkle.png", &palette)),
    )
    .unwrap();

    fs::write(
        "processed/color_constants.data",
        bytemuck::bytes_of(&ColorConstants {
            sky: closest_palette_idx(&palette, Vec3::new(0.5, 0.9, 1.0) * 256.0),
            black: closest_palette_idx(&palette, Vec3::zero()),
            remaps: [
                // Darken
                generate_lut_map(|col| col * 0.5, &palette),
                // Lighten
                generate_lut_map(|col| col + Vec3::broadcast(35.0), &palette),
                // Water
                generate_lut_map(
                    |col| Lerp::lerp(col, Vec3::new(0.0, 100.0, 200.0), 0.4),
                    &palette,
                ),
                // Dust
                generate_lut_map(|col| Lerp::lerp(col, Vec3::broadcast(200.0), 0.5), &palette),
            ],
            palette: palette_data,
            gba_palette: palette_data.map(|col| {
                let col = Color(col);
                let col = Vec3::new(
                    col.red() as f32 / 31.0,
                    col.green() as f32 / 31.0,
                    col.blue() as f32 / 31.0,
                );
                let exposure = 3.0;
                let col = col.map(|e| {
                    ((1.0 - (e * -exposure).exp()).powf(1.35) * 1.0 + 0.0).clamp(0.0, 1.0)
                });
                // let (in_gamma, out_gamma) = (4.0, 1.0);
                // let exposure = 4.0;
                // let col = col.map(|e| (1.0 - (-e * exposure).exp()).powf(in_gamma).powf(1.0 / out_gamma));
                Color::new()
                    .with_red((col.x as f32 * 31.0).round() as u16)
                    .with_green((col.y as f32 * 31.0).round() as u16)
                    .with_blue((col.z as f32 * 31.0).round() as u16)
                    .0
            }),
            water_palette: palette_data.map(|col| {
                let col = Color(col);
                Color::new()
                    .with_red((col.red() as f32 * 0.5) as u16)
                    .with_green((col.green() as f32 * 0.7) as u16)
                    .with_blue((col.blue() as f32 * 1.0) as u16)
                    .0
            }),
            paused_palette: palette_data.map(|col| {
                let col = Color(col);
                Color::new()
                    .with_red((col.red() as f32 * 0.5) as u16)
                    .with_green((col.green() as f32 * 0.5) as u16)
                    .with_blue((col.blue() as f32 * 0.5) as u16)
                    .0
            }),
            lighten_palettes: {
                let mut lighten_palettes = [[0; 256]; 16];
                for i in 0..lighten_palettes.len() {
                    lighten_palettes[i] = palette_data.map(|col| {
                        let col = Color(col);
                        let col =
                            Vec3::new(col.red() as f32, col.green() as f32, col.blue() as f32);
                        let new_col = Lerp::lerp(
                            col,
                            Vec3::broadcast(31.0),
                            (i + 1) as f32 / lighten_palettes.len() as f32,
                        );
                        Color::new()
                            .with_red(new_col.x as u16)
                            .with_green(new_col.y as u16)
                            .with_blue(new_col.z as u16)
                            .0
                    });
                }
                lighten_palettes
            },
        }),
    )
    .unwrap();

    // SOUND
    macro_rules! process_sound {
        ($ty:ident, $processed:literal, $wav_fname:literal) => {
            let mut reader = hound::WavReader::open($wav_fname).unwrap();
            println!("cargo::rerun-if-changed={}", $wav_fname);

            let mut sound = $ty::empty();

            let iter = reader.samples();
            assert_eq!(
                iter.len(),
                sound.samples.len(),
                "---- ERROR ---- Number of samples for {} in .wav and in asset do not match",
                stringify!($ty)
            );
            for (i, s) in iter.enumerate() {
                sound.samples[i] = s.unwrap();
            }

            sound.freq = F32::from_int(reader.spec().sample_rate as i32);

            fs::write(
                format!("processed/{}", $processed),
                bytemuck::bytes_of(&sound),
            )
            .unwrap();
        };
    }

    {
        use common::sounds::*;

        process_sound!(BobBg, "bob_bg.data", "data/music/bob.wav");
        process_sound!(CastleBg, "castle_bg.data", "data/music/castle.wav");
        process_sound!(DddBg, "ddd_bg.data", "data/music/ddd.wav");
        process_sound!(SnBg, "sn_bg.data", "data/music/sn.wav");
        process_sound!(KrBg, "kr_bg.data", "data/music/kr.wav");
        process_sound!(PssBg, "pss_bg.data", "data/music/pss.wav");
        process_sound!(MarioYah, "mario_yah.data", "data/sfx/yah.wav");
        process_sound!(MarioWah, "mario_wah.data", "data/sfx/wah.wav");
        process_sound!(MarioYahoo, "mario_yahoo.data", "data/sfx/yahoo.wav");
        process_sound!(MarioHooHoo, "mario_hoohoo.data", "data/sfx/hoohoo.wav");
        process_sound!(MarioOoph, "mario_ooph.data", "data/sfx/ooph.wav");
        process_sound!(MarioHurt, "mario_hurt.data", "data/sfx/mario_hurt.wav");
        process_sound!(LarryHuh, "larry_huh.data", "data/sfx/LarrySM64GBA000.wav");
        process_sound!(
            LarryHooHoo,
            "larry_hoohoo.data",
            "data/sfx/LarrySM64GBA001.wav"
        );
        process_sound!(
            LarryHahaa,
            "larry_hahaa.data",
            "data/sfx/LarrySM64GBA002.wav"
        );
        process_sound!(
            LarryYahahaha,
            "larry_yahahaha.data",
            "data/sfx/LarrySM64GBA003.wav"
        );
        process_sound!(JoshHuh, "josh_huh.data", "data/sfx/Josh000HUH.wav");
        process_sound!(JoshDum, "josh_dum.data", "data/sfx/Josh001DUM.wav");
        process_sound!(JoshHippo, "josh_hippo.data", "data/sfx/Josh002YOSHI.wav");
        process_sound!(JoshHahn, "josh_hahn.data", "data/sfx/Josh003HAHN.wav");
        process_sound!(JoshBonk, "josh_bonk.data", "data/sfx/yoshi_bonk.wav");
        process_sound!(WaggyYah, "waggy_yah.data", "data/sfx/LUIGI000YAH.wav");
        process_sound!(WaggyHey, "waggy_hey.data", "data/sfx/LUIGI001HEY.wav");
        process_sound!(
            WaggyHahawl,
            "waggy_hahawl.data",
            "data/sfx/LUIGI002HAHAWL.wav"
        );
        process_sound!(WaggyHwaah, "waggy_hwaah.data", "data/sfx/LUIGI003HWAAH.wav");
        process_sound!(WarloHau, "warlo_hau.data", "data/sfx/Wario000HAU.wav");
        process_sound!(WarloHuh, "warlo_huh.data", "data/sfx/Wario001HAH.wav");
        process_sound!(WarloWahaa, "warlo_wahaa.data", "data/sfx/Wario002WAHAA.wav");
        process_sound!(WarloWuaa, "warlo_wuaa.data", "data/sfx/Wario002WUAA.wav");
        process_sound!(
            CameraZoomIn,
            "camera_zoom_in.data",
            "data/sfx/camera_zoom_in.wav"
        );
        process_sound!(
            CameraZoomOut,
            "camera_zoom_out.data",
            "data/sfx/camera_zoom_out.wav"
        );

        process_sound!(
            CollectCoin,
            "collect_coin.data",
            "data/sfx/collect_coin.wav"
        );
        process_sound!(
            CollectStar,
            "collect_star.data",
            "data/sfx/collect_star.wav"
        );
        process_sound!(EnterStage, "enter_stage.data", "data/sfx/enter_stage.wav");
        process_sound!(KickedOut, "kicked_out.data", "data/sfx/kicked_out.wav");
        process_sound!(WarpPipe, "warp_pipe.data", "data/sfx/warp_pipe.wav");
        process_sound!(MenuPause, "menu_pause.data", "data/sfx/menu_pause.wav");
        process_sound!(MenuChange, "menu_change.data", "data/sfx/menu_change.wav");
        process_sound!(DoorOpen, "door_open.data", "data/sfx/door_open.wav");
        process_sound!(DoorClose, "door_close.data", "data/sfx/door_close.wav");
        process_sound!(
            MarioStepGrass,
            "mario_step_grass.data",
            "data/sfx/step-grass.wav"
        );
        process_sound!(
            GroundPound,
            "ground_pound.data",
            "data/sfx/ground_pound.wav"
        );
        process_sound!(
            GoombaFlatten,
            "goomba_flatten.data",
            "data/sfx/goomba_flatten.wav"
        );
        process_sound!(
            GoombaDeath,
            "goomba_death.data",
            "data/sfx/goomba_death.wav"
        );
        process_sound!(Sliding, "sliding.data", "data/sfx/sliding.wav");
        process_sound!(BigSplash, "big_splash.data", "data/sfx/big_splash.wav");
    }

    let sun_dir = Vec3::new(0.2, -0.4, -1.0).normalized();

    println!("cargo::rerun-if-changed=meta/stages.ron");
    let stages: Vec<StageMeta> =
        ron::from_str(&std::fs::read_to_string("meta/stages.ron").unwrap())
            .unwrap_or_else(|err| panic!("in `stages.ron`: {err}"));
    for stage in stages {
        let areas =
            stage
                .areas
                .iter()
                .map(|(name, area)| {
                    let model = ModelData::generate::<false>(
                        stage.asset_dir.to_str().unwrap(),
                        area.model.to_str().unwrap(),
                        &area.model.to_str().unwrap().replace(".obj", ".mtl"),
                        0.0,
                        0.7,
                        sun_dir,
                        area.supports_underwater,
                        false,
                        &palette,
                        &area.faces,
                    );

                    let (grid_tris, grid) = model.generate_grid();

                    let mut buf = Vec::<u8>::new();
                    let mut write_buf = |bytes: &[u8]| {
                        while buf.len() % 8 != 0 {
                            buf.push(0)
                        }
                        let before = buf.len();
                        buf.extend_from_slice(bytes);
                        (before as u32..buf.len() as u32).into()
                    };
                    let points = write_buf(bytemuck::cast_slice(&model.points[..]));
                    let tris = write_buf(bytemuck::cast_slice(&model.tris[..]));
                    let billboards = write_buf(bytemuck::cast_slice(&model.billboards[..]));
                    let textures = write_buf(bytemuck::cast_slice(&model.textures[..]));
                    let tri_axes = write_buf(bytemuck::cast_slice(&model.tri_axes[..]));
                    let grid_tris = write_buf(bytemuck::cast_slice(&grid_tris[..]));
                    let segments = model
                        .segments
                        .iter()
                        .map(|(_, axes)| *axes)
                        .collect::<Vec<_>>();
                    let segment_tris = write_buf(bytemuck::cast_slice(&segments[..]));

                    let get_segment_set_id = |name: &str| {
                        if let Some(s) = &area.segmented {
                            s.sets
                                .keys()
                                .enumerate()
                                .find(|(_, n)| **n == name)
                                .expect("no such segment")
                                .0 as u16
                        } else {
                            panic!("Segment ID, but segmentation not enabled")
                        }
                    };
                    let (segment_sets, segment_set_segments, start_segment_set) =
                        if let Some(s) = &area.segmented {
                            let mut segment_set_segments = Vec::<u16>::new();
                            let segment_sets = s
                                .sets
                                .values()
                                .map(|set| {
                                    let before_len = segment_set_segments.len();
                                    segment_set_segments.extend(set.iter().map(|s| {
                                        model
                                            .segments
                                            .iter()
                                            .enumerate()
                                            .find(|(_, (n, _))| n == s)
                                            .expect("no such segment!")
                                            .0 as u16
                                    }));
                                    (before_len as u16..segment_set_segments.len() as u16).into()
                                })
                                .collect::<Vec<Range<_>>>();
                            (
                                segment_sets,
                                segment_set_segments,
                                get_segment_set_id(&s.start),
                            )
                        } else {
                            (
                                vec![(0..model.segments.len() as u16).into()],
                                (0..model.segments.len() as u16).collect(),
                                0,
                            )
                        };
                    let (segment_sets, segment_set_segments) = (
                        write_buf(bytemuck::cast_slice(&segment_sets[..])),
                        write_buf(bytemuck::cast_slice(&segment_set_segments[..])),
                    );

                    // Nodes

                    fn build_event(
                        e: &Event<ConfigMode>,
                        get_segment_set_id: impl Fn(&str) -> u16,
                    ) -> Event {
                        match e {
                            Event::ChangeSegmentSet(n) => {
                                Event::ChangeSegmentSet(get_segment_set_id(n))
                            }
                            Event::ChangeStage(s) => Event::ChangeStage(*s),
                            Event::EnterStage(s, kind) => Event::EnterStage(*s, *kind),
                        }
                    }

                    let mut nodes = Vec::new();
                    for (node, pos, ori, parent_segment) in model.nodes {
                        let entry = &area
                            .nodes
                            .get(&node)
                            .unwrap_or_else(|| panic!("no node '{node}' exists!"));
                        let kind = match &entry.kind {
                            NodeKind::Collectable { model_id } => NodeKind::Collectable {
                                model_id: *model_id,
                            },
                            NodeKind::Goomba => NodeKind::Goomba,
                            NodeKind::Door { on_enter, flip } => NodeKind::Door {
                                on_enter: on_enter
                                    .as_ref()
                                    .map(|e| build_event(e, get_segment_set_id)),
                                flip: *flip,
                            },
                            NodeKind::Tree => NodeKind::Tree,
                        };

                        nodes.push(Node {
                            kind,
                            pos: pos.map(F32::from_f32),
                            ori: F32::from_f32(ori),
                            // always_loaded: entry.always_loaded,
                            parent_segment: Some(parent_segment),
                        });
                    }
                    let nodes = write_buf(
                        &bincode::serde::encode_to_vec(&nodes, bincode::config::standard())
                            .unwrap()[..],
                    );

                    // Faces
                    let faces = area
                        .faces
                        .values()
                        .map(|f| Face {
                            on_touch: f
                                .on_touch
                                .as_ref()
                                .map(|e| build_event(e, get_segment_set_id)),
                        })
                        .collect::<Vec<_>>();
                    let faces = write_buf(
                        &bincode::serde::encode_to_vec(&faces, bincode::config::standard())
                            .unwrap()[..],
                    );

                    let mut bytes = bytemuck::bytes_of(&AreaHeader {
                        points,
                        tris,
                        billboards,
                        textures,
                        grid_tris,
                        grid,
                        tri_axes,
                        segment_tris,
                        segment_set_segments,
                        segment_sets,
                        start_segment_set: start_segment_set as u32,
                        start_pos: area.start.pos.map(F32::from_f32),
                        start_dir: Vec2::new(
                            (area.start.ori * TAU).sin(),
                            (area.start.ori * TAU).cos(),
                        )
                        .with_z(0.0)
                        .map(F32::from_f32),
                        background: generate_background(&area.skybox, &palette),
                        nodes,
                        faces,
                    })
                    .to_vec();
                    bytes.append(&mut buf);
                    (name, bytes)
                })
                .collect::<Vec<_>>();

        assert_eq!(areas.len(), 1, "TODO: support stages with multiple areas");

        fs::write(format!("processed/{}.data", stage.mnemonic), &areas[0].1).unwrap();
    }

    macro_rules! process_figure {
        (
            $processed:literal,
            $asset_dir:literal,
            $obj_fname:literal,
            $mtl_fname:literal,
            $ty:ident,
            ($shading_base:expr, $shading:expr),
            [$([$($anim_model:literal),* $(,)?]),* $(,)?],
            $(,)?
        ) => {
            (#[inline(never)] || {
                #[allow(unused_mut)]
                let mut model = ModelData::generate::<false>(
                    $asset_dir,
                    $obj_fname,
                    $mtl_fname,
                    $shading_base,
                    $shading,
                    Vec3::unit_z(),
                    false,
                    true,
                    &palette,
                    &BTreeMap::default(),
                );

                #[allow(unused_mut)]
                let mut keyframes = Vec::new();
                #[allow(unused_mut)]
                let mut anims = Vec::new();
                $({
                    let anim_start = keyframes.len() as u32;
                    $({
                        let mut anim = ModelData::<FigureTri>::generate::<true>(
                            $asset_dir,
                            $anim_model,
                            $mtl_fname,
                            $shading_base,
                            $shading,
                            Vec3::unit_z(),
                            false,
                            true,
                            &palette,
                            &BTreeMap::default(),
                        );
                        let keyframe_start = model.points.len() as u32;
                        model.points.append(&mut anim.points);
                        let keyframe_end = model.points.len() as u32;
                        keyframes.push((keyframe_start, keyframe_end));
                    })*
                    let anim_end = keyframes.len() as u32;
                    anims.push((anim_start, anim_end));
                })*

                let model = || -> Result<_, ()> {
                    Ok($ty {
                        points: *<&[_; _]>::try_from(&model.points[..])
                            .map_err(|err| println!("---- ERROR ---- {} is the wrong length for {}.points: {err}", model.points.len() / (1 + $ty::KEYFRAMES), stringify!($ty)))?,
                        keyframes: *<&[_; _]>::try_from(&keyframes[..])
                            .map_err(|err| println!("---- ERROR ---- {} is the wrong length for {}.keyframes: {err}", keyframes.len(), stringify!($ty)))?,
                        anims: *<&[_; _]>::try_from(&anims[..])
                            .map_err(|err| println!("---- ERROR ---- {} is the wrong length for {}.anims: {err}", anims.len(), stringify!($ty)))?,
                        tris: *<&[_; _]>::try_from(&model.tris[..])
                            .map_err(|err| println!("---- ERROR ---- {} is the wrong length for {}.tris: {err}", model.tris.len(), stringify!($ty)))?,
                        billboards: *<&[_; _]>::try_from(&model.billboards[..])
                            .map_err(|err| println!("---- ERROR ---- {} is the wrong length for {}.billboards: {err}", model.billboards.len(), stringify!($ty)))?,
                        axes: model.axes_to_arrays()?,
                        textures: *<&[_; _]>::try_from(&model.textures[..])
                            .map_err(|err| println!("---- ERROR ---- {} is the wrong length for {}.textures: {err}", model.textures.len(), stringify!($ty)))?,
                    })
                };

                if let Ok(model) = model() {
                    fs::write(
                        format!("processed/{}", $processed),
                        bytemuck::bytes_of(&model),
                    )
                    .unwrap();
                } else {
                    failed = true;
                }
            })();
        };
    }

    {
        use common::figures::*;

        process_figure!(
            "mario.data",
            "data/mario",
            "mario0001.obj",
            "mario0001.mtl",
            Mario,
            (0.1, 0.5),
            [
                [
                    "mario0002.obj",
                    "mario0047.obj",
                    "mario0025.obj",
                    "mario0026.obj",
                    "mario0048.obj",
                    "mario0027.obj"
                ], // Stand
                ["mario0003.obj", "mario0004.obj", "mario0005.obj"], // Run
                ["mario0006.obj"],                                   // Jump
                ["mario0008.obj"],                                   // Crouch
                ["mario0024.obj", "mario0052.obj", "mario0009.obj"], // Long jump
                ["mario0007.obj"],                                   // Dive
                ["mario0010.obj"],                                   // Flip
                ["mario0011.obj"],                                   // Double jump
                ["mario0012.obj"],                                   // Triple jump fall
                ["mario0013.obj"],                                   // Wall slide
                ["mario0014.obj"],                                   // Fall
                ["mario0015.obj"],                                   // Ground pound
                ["mario0016.obj"],                                   // Turn
                ["mario0017.obj", "mario0018.obj"],                  // Open door
                ["mario0019.obj"],                                   // Dead
                [
                    "mario0022.obj",
                    "mario0021.obj",
                    "mario0023.obj",
                    "mario0020.obj"
                ], // Got star
                ["mario0028.obj"],                                   // Idle swim
                ["mario0029.obj", "mario0030.obj"],                  // Power swim
                ["mario0031.obj", "mario0032.obj"],                  // Kick swim
                ["mario0033.obj"],                                   // Wall stand
                ["mario0034.obj", "mario0035.obj"],                  // Wall walk right
                ["mario0036.obj", "mario0037.obj"],                  // Wall walk left
                ["mario0038.obj"],                                   // Butt slide
                ["mario0039.obj"],                                   // Side jump
                ["mario0044.obj", "mario0045.obj", "mario0046.obj"], // Crawl
                ["mario0040.obj"],                                   // Kick
                ["mario0049.obj", "mario0041.obj"],                  // Punch
                ["mario0085.obj"],                                   // Bonk
                ["mario0043.obj"],                                   // Sat down (tired)
                ["mario0053.obj"],                                   // Slide kick
                [
                    "mario0054.obj",
                    "mario0055.obj",
                    "mario0056.obj",
                    "mario0057.obj",
                    "mario0058.obj",
                    "mario0059.obj",
                    "mario0060.obj",
                    "mario0061.obj",
                ], // Monkey bars
                ["mario0062.obj"],                                   // Skid
                ["mario0042.obj"],                                   // Ledge grab
                ["mario0064.obj", "mario0063.obj"],                  // Pole climb
                ["mario0065.obj"],                                   // Handstand
            ],
        );
        process_figure!(
            "yoshi.data",
            "data/yoshi",
            "yoshi0001.obj",
            "yoshi0001.mtl",
            Yoshi,
            (0.1, 0.5),
            [
                [
                    "yoshi0002.obj",
                    "yoshi0047.obj",
                    "yoshi0025.obj",
                    "yoshi0026.obj",
                    "yoshi0048.obj",
                    "yoshi0027.obj"
                ], // Stand
                ["yoshi0003.obj", "yoshi0004.obj", "yoshi0005.obj"], // Run
                ["yoshi0006.obj"],                                   // Jump
                ["yoshi0008.obj"],                                   // Crouch
                ["yoshi0024.obj", "yoshi0052.obj", "yoshi0009.obj"], // Long jump
                ["yoshi0007.obj"],                                   // Dive
                ["yoshi0010.obj"],                                   // Flip
                ["yoshi0011.obj"],                                   // Double jump
                ["yoshi0012.obj"],                                   // Triple jump fall
                ["yoshi0013.obj"],                                   // Wall slide
                ["yoshi0014.obj"],                                   // Fall
                ["yoshi0015.obj"],                                   // Ground pound
                ["yoshi0016.obj"],                                   // Turn
                ["yoshi0017.obj", "yoshi0018.obj"],                  // Open door
                ["yoshi0019.obj"],                                   // Dead
                [
                    "yoshi0022.obj",
                    "yoshi0021.obj",
                    "yoshi0023.obj",
                    "yoshi0020.obj"
                ], // Got star
                ["yoshi0028.obj"],                                   // Idle swim
                ["yoshi0029.obj", "yoshi0030.obj"],                  // Power swim
                ["yoshi0031.obj", "yoshi0032.obj"],                  // Kick swim
                ["yoshi0033.obj"],                                   // Wall stand
                ["yoshi0034.obj", "yoshi0035.obj"],                  // Wall walk right
                ["yoshi0036.obj", "yoshi0037.obj"],                  // Wall walk left
                ["yoshi0038.obj"],                                   // Butt slide
                ["yoshi0039.obj"],                                   // Side jump
                ["yoshi0044.obj", "yoshi0045.obj", "yoshi0046.obj"], // Crawl
                ["yoshi0040.obj"],                                   // Kick
                ["yoshi0049.obj", "yoshi0041.obj"],                  // Punch
                ["yoshi0085.obj"],                                   // Bonk
                ["yoshi0043.obj"],                                   // Sat down (tired)
                ["yoshi0053.obj"],                                   // Slide kick
                [
                    "yoshi0054.obj",
                    "yoshi0055.obj",
                    "yoshi0056.obj",
                    "yoshi0057.obj",
                    "yoshi0058.obj",
                    "yoshi0059.obj",
                    "yoshi0060.obj",
                    "yoshi0061.obj",
                ], // Monkey bars
                ["yoshi0062.obj"],                                   // Skid
                ["yoshi0042.obj"],                                   // Ledge grab
            ],
        );
        process_figure!(
            "larry.data",
            "data/larry",
            "larry0001.obj",
            "larry0001.mtl",
            Larry,
            (0.1, 0.5),
            [
                [
                    "larry0002.obj",
                    "larry0025.obj",
                    "larry0026.obj",
                    "larry0027.obj",
                    "larry0047.obj",
                    "larry0048.obj"
                ], // Stand
                ["larry0003.obj", "larry0004.obj", "larry0005.obj"], // Run
                ["larry0006.obj"],                                   // Jump
                ["larry0008.obj"],                                   // Crouch
                ["larry0024.obj", "larry0052.obj", "larry0009.obj"], // Long jump
                ["larry0007.obj"],                                   // Dive
                ["larry0010.obj"],                                   // Flip
                ["larry0011.obj"],                                   // Double jump
                ["larry0012.obj"],                                   // Triple jump fall
                ["larry0013.obj"],                                   // Wall slide
                ["larry0014.obj"],                                   // Fall
                ["larry0015.obj"],                                   // Ground pound
                ["larry0016.obj"],                                   // Turn
                ["larry0017.obj", "larry0018.obj"],                  // Open door
                ["larry0019.obj"],                                   // Dead
                [
                    "larry0022.obj",
                    "larry0021.obj",
                    "larry0023.obj",
                    "larry0020.obj"
                ], // Got star
                ["larry0028.obj"],                                   // Idle swim
                ["larry0029.obj", "larry0030.obj"],                  // Power swim
                ["larry0031.obj", "larry0032.obj"],                  // Kick swim
                ["larry0033.obj"],                                   // Wall stand
                ["larry0034.obj", "larry0035.obj"],                  // Wall walk right
                ["larry0036.obj", "larry0037.obj"],                  // Wall walk left
                ["larry0038.obj"],                                   // Butt slide
                ["larry0039.obj"],                                   // Side jump
                ["larry0044.obj", "larry0045.obj", "larry0046.obj"], // Crawl
                ["larry0040.obj"],                                   // Kick
                ["larry0049.obj", "larry0041.obj"],                  // Punch
                ["larry0085.obj"],                                   // Bonk
                ["larry0043.obj"],                                   // Sat down (tired)
                ["larry0053.obj"],                                   // Slide kick
                // TODO: None of the below are correct
                [
                    "larry0054.obj",
                    "larry0055.obj",
                    "larry0056.obj",
                    "larry0057.obj",
                    "larry0058.obj",
                    "larry0059.obj",
                    "larry0060.obj",
                    "larry0061.obj",
                ], // Monkey bars
                ["larry0062.obj"], // Skid
                ["larry0042.obj"], // Ledge grab
            ],
        );
        process_figure!(
            "wario.data",
            "data/wario",
            "wario0001.obj",
            "wario0001.mtl",
            Wario,
            (0.1, 0.5),
            [
                [
                    "wario0002.obj",
                    "wario0025.obj",
                    "wario0026.obj",
                    "wario0027.obj",
                    "wario0047.obj",
                    "wario0048.obj",
                    "wario0049.obj",
                    "wario0050.obj",
                    "wario0051.obj"
                ], // Stand
                ["wario0003.obj", "wario0004.obj", "wario0005.obj"], // Run
                ["wario0006.obj"],                                   // Jump
                ["wario0008.obj"],                                   // Crouch
                ["wario0009.obj"],                                   // Long jump
                ["wario0007.obj"],                                   // Dive
                ["wario0010.obj"],                                   // Flip
                ["wario0011.obj"],                                   // Double jump
                ["wario0012.obj"],                                   // Triple jump fall
                ["wario0013.obj"],                                   // Wall slide
                ["wario0014.obj"],                                   // Fall
                ["wario0015.obj"],                                   // Ground pound
                ["wario0016.obj"],                                   // Turn
                ["wario0017.obj", "wario0018.obj"],                  // Open door
                ["wario0019.obj"],                                   // Dead
                [
                    "wario0022.obj",
                    "wario0021.obj",
                    "wario0023.obj",
                    "wario0020.obj"
                ], // Got star
                ["wario0028.obj"],                                   // Idle swim
                ["wario0029.obj", "wario0030.obj"],                  // Power swim
                ["wario0031.obj", "wario0032.obj"],                  // Kick swim
                ["wario0033.obj"],                                   // Wall stand
                ["wario0034.obj", "wario0035.obj"],                  // Wall walk right
                ["wario0036.obj", "wario0037.obj"],                  // Wall walk left
                ["wario0038.obj"],                                   // Butt slide
                ["wario0039.obj"],                                   // Side jump
                ["wario0040.obj"],                                   // Kick
                ["wario0053.obj", "wario0041.obj"],                  // Punch
            ],
        );
        process_figure!(
            "luigi.data",
            "data/luigi",
            "luigi0001.obj",
            "luigi0001.mtl",
            Luigi,
            (0.1, 0.5),
            [
                [
                    "luigi0002.obj",
                    "luigi0047.obj",
                    "luigi0025.obj",
                    "luigi0026.obj",
                    "luigi0048.obj",
                    "luigi0027.obj"
                ], // Stand
                ["luigi0003.obj", "luigi0004.obj", "luigi0005.obj"], // Run
                ["luigi0006.obj"],                                   // Jump
                ["luigi0008.obj"],                                   // Crouch
                ["luigi0024.obj", "luigi0052.obj", "luigi0009.obj"], // Long jump
                ["luigi0007.obj"],                                   // Dive
                ["luigi0010.obj"],                                   // Flip
                ["luigi0011.obj"],                                   // Double jump
                ["luigi0012.obj"],                                   // Triple jump fall
                ["luigi0013.obj"],                                   // Wall slide
                ["luigi0014.obj"],                                   // Fall
                ["luigi0015.obj"],                                   // Ground pound
                ["luigi0016.obj"],                                   // Turn
                ["luigi0017.obj", "luigi0018.obj"],                  // Open door
                ["luigi0019.obj"],                                   // Dead
                [
                    "luigi0022.obj",
                    "luigi0021.obj",
                    "luigi0023.obj",
                    "luigi0020.obj"
                ], // Got star
                ["luigi0028.obj"],                                   // Idle swim
                ["luigi0029.obj", "luigi0030.obj"],                  // Power swim
                ["luigi0031.obj", "luigi0032.obj"],                  // Kick swim
                ["luigi0033.obj"],                                   // Wall stand
                ["luigi0034.obj", "luigi0035.obj"],                  // Wall walk right
                ["luigi0036.obj", "luigi0037.obj"],                  // Wall walk left
                ["luigi0038.obj"],                                   // Butt slide
                ["luigi0039.obj"],                                   // Side jump
                ["luigi0044.obj", "luigi0045.obj", "luigi0046.obj"], // Crawl
                ["luigi0040.obj"],                                   // Kick
                ["luigi0049.obj", "luigi0041.obj"],                  // Punch
                ["luigi0085.obj"],                                   // Bonk
                ["luigi0043.obj"],                                   // Sat down (tired)
                ["luigi0053.obj"],                                   // Slide kick
                [
                    "luigi0054.obj",
                    "luigi0055.obj",
                    "luigi0056.obj",
                    "luigi0057.obj",
                    "luigi0058.obj",
                    "luigi0059.obj",
                    "luigi0060.obj",
                    "luigi0061.obj",
                ], // Monkey bars
                ["luigi0062.obj"],                                   // Skid
                ["luigi0042.obj"],                                   // Ledge grab
            ],
        );

        process_figure!(
            "goomba.data",
            "data/goomba",
            "goomba.obj",
            "goomba.mtl",
            Goomba,
            (0.0, 0.1),
            [],
        );
        process_figure!(
            "toad.data",
            "data/toad",
            "toad.obj",
            "toad.mtl",
            Toad,
            (0.1, 0.5),
            [],
        );
        process_figure!(
            "koopa.data",
            "data/koopa",
            "koopa.obj",
            "koopa.mtl",
            Koopa,
            (0.1, 0.5),
            [],
        );
        process_figure!(
            "door.data",
            "data/door",
            "door.obj",
            "door.mtl",
            Door,
            (0.0, 0.3),
            [],
        );
        process_figure!(
            "star.data",
            "data/star",
            "star.obj",
            "star.mtl",
            Star,
            (0.0, 0.0),
            [],
        );
        process_figure!(
            "coin.data",
            "data/coin",
            "coin.obj",
            "coin.mtl",
            Coin,
            (0.0, 0.0),
            [],
        );
        process_figure!(
            "bob_bridge.data",
            "data/bob_bridge",
            "bob_bridge.obj",
            "bob_bridge.mtl",
            BobBridge,
            (0.0, 0.0),
            [],
        );
        process_figure!(
            "sign.data",
            "data/sign",
            "sign.obj",
            "sign.mtl",
            Sign,
            (0.0, 0.0),
            [],
        );
        process_figure!(
            "tree.data",
            "data/tree",
            "tree.obj",
            "tree.mtl",
            Tree,
            (0.0, 0.0),
            [],
        );
    }

    if failed {
        panic!("Build failed due to previous errors");
    }
}
