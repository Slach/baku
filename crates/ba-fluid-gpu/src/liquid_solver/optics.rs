//! Reconstruct material coordinates on the final welded mesh, after smoothing.
use super::*;
use crate::mesher::FluidMesh;

pub(super) struct Optics {
    scatter: wgpu::ComputePipeline,
    gather: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

impl Optics {
    pub(super) fn new(ctx: &GpuContext) -> FluidResult<Self> {
        let device = &ctx.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("optical splat"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, true),
                storage_entry(3, true),
                storage_entry(4, false),
                storage_entry(5, false),
            ],
        });
        let module = compile_module(ctx, "optical splat", crate::shaders::OPTICAL_SPLAT)?;
        let pipeline = pipeline_layout(device, "optical splat", &layout);
        let make = |entry| build_pipeline(device, entry, &pipeline, &module, entry);
        Ok(Self {
            scatter: make("scatter")?,
            gather: make("gather")?,
            layout,
        })
    }
}

impl GpuLiquidSolver {
    pub(crate) fn attributes(
        &mut self,
        mesh: &FluidMesh,
    ) -> FluidResult<crate::sequence::PointFields> {
        let mixed = self.palette.mixed();
        let foam = self.liquid.foam.enabled && self.liquid.whitewater.enabled;
        let Some(opt) = &self.optics else {
            return Ok(vec![]);
        };
        let mut columns = Vec::new();
        if mixed {
            columns.extend([
                "mix_color_r",
                "mix_color_g",
                "mix_color_b",
                "mix_absorption_r",
                "mix_absorption_g",
                "mix_absorption_b",
                "mix_roughness",
                "mix_ior",
                "mix_transmission",
                "mix_metallic",
            ]);
        }
        if foam {
            columns.extend(["foam_density", "foam_edge", "foam_age"]);
        }
        let mut out: Vec<_> = columns
            .into_iter()
            .map(|s| (s, Vec::with_capacity(mesh.vertex_count())))
            .collect();
        if mesh.is_empty() {
            return Ok(out);
        }
        let device = &self.ctx.device;
        let grid = &self.grid;
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("optical transfer"),
            layout: &opt.layout,
            entries: &[
                uniform_binding(0, &self.uniforms.sim, 0, 64),
                storage_binding(1, &self.particles),
                storage_binding(2, &self.whitewater),
                storage_binding(3, &grid.obs_sdf),
                storage_binding(4, &grid.fixed),
                storage_binding(5, &grid.vel_rhs),
            ],
        });
        let mut basis = [[0.; 10]; 4];
        for (row, r) in basis.iter_mut().zip(&self.palette.recipes) {
            let o = &r.optics;
            row[..3].copy_from_slice(&o.base_color[..3]);
            row[3..6].copy_from_slice(
                &o.volume_absorption_color
                    .map(|c| (1. - c) * o.volume_absorption_density),
            );
            row[6..].copy_from_slice(&[o.roughness, o.ior, o.transmission_weight, o.metallic]);
        }
        let secondary = if foam { self.whitewater_capacity } else { 0 };
        let mut inputs = Vec::new();
        // These buffers are dead between drift and the next P2G. Reuse them,
        // chunking meshes larger than the MAC RHS instead of raising peak VRAM.
        for (page, points) in mesh
            .positions
            .chunks((grid.vel_rhs.size() / 32) as usize)
            .enumerate()
        {
            let [x, y, z] = self.dims;
            let [a, b, c] = self.domain.domain_min;
            let header = [
                [x, y, z, self.particle_count],
                [a, b, c, self.dx].map(f32::to_bits),
                [
                    secondary,
                    points.len() as u32,
                    self.closed_mask,
                    mixed as u32,
                ],
                self.palette
                    .column(|p| p.physics.rest_density)
                    .map(f32::to_bits),
            ];
            self.queue()
                .write_buffer(&self.uniforms.sim, 0, cast_slice(&header));
            inputs.clear();
            inputs.extend(
                points
                    .iter()
                    .map(|&[x, y, z]| [x, y, z, 0., 0., 0., 0., 0.]),
            );
            self.queue()
                .write_buffer(&grid.vel_rhs, 0, cast_slice(&inputs));
            let mut encoder = device.create_command_encoder(&Default::default());
            if page == 0 {
                encoder.clear_buffer(&grid.fixed, 0, Some(grid.vel_rhs.size() * 2));
            }
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                if page == 0 {
                    let count = secondary.max(if mixed { self.particle_count } else { 0 });
                    dispatch(
                        &mut pass,
                        "optical deposit",
                        &opt.scatter,
                        &bind,
                        flat_groups(count.max(1), 128),
                    );
                }
                dispatch(
                    &mut pass,
                    "optical gather",
                    &opt.gather,
                    &bind,
                    flat_groups(points.len() as u32, 128),
                );
            }
            self.queue().submit([encoder.finish()]);
            let values = self
                .ctx
                .read_buffer_typed::<[f32; 8]>(&grid.vel_rhs, points.len())?;
            for v in values {
                if mixed {
                    for (i, (_, column)) in out[..10].iter_mut().enumerate() {
                        column.push(
                            basis[0][i] * v[0]
                                + basis[1][i] * v[1]
                                + basis[2][i] * v[2]
                                + basis[3][i] * v[3],
                        );
                    }
                }
                if foam {
                    for ((_, column), value) in
                        out[if mixed { 10 } else { 0 }..].iter_mut().zip(&v[4..7])
                    {
                        column.push(*value);
                    }
                }
            }
        }
        Ok(out)
    }
}
