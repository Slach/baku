//! VIS-03: two-level additive multigrid PCG for review. The stopping
//! flag freezes a converged system; this prototype still submits its
//! remaining reductions. Use the existing tile solver for large grids.
use super::*;

pub(super) struct Multigrid {
    bind: wgpu::BindGroup,
    kernels: Vec<wgpu::ComputePipeline>,
    fine: (u32, u32, u32),
    coarse: (u32, u32, u32),
}

pub(super) fn bytes(dims: [u32; 3]) -> u64 {
    let n = dims.into_iter().product::<u32>() as u64;
    let c = dims.map(|x| x.div_ceil(2)).into_iter().product::<u32>() as u64;
    n * 16 + c * 4 + n.div_ceil(128) * 16 + 24
}

impl Multigrid {
    pub(super) fn new(
        ctx: &GpuContext,
        grid: &GridBuffers,
        params: &wgpu::Buffer,
        dims: [u32; 3],
    ) -> FluidResult<Self> {
        let n = dims.into_iter().product::<u32>();
        let c = dims.map(|x| x.div_ceil(2)).into_iter().product::<u32>();
        let device = &ctx.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("MGPCG"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, false),
                storage_entry(3, false),
                storage_entry(4, false),
                storage_entry(5, false),
                storage_entry(6, false),
            ],
        });
        let buffer = |size| {
            create_buffer(
                device,
                "pressure scratch",
                size,
                wgpu::BufferUsages::STORAGE,
                device.limits().max_buffer_size,
            )
        };
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MGPCG"),
            layout: &layout,
            entries: &[
                ranged_binding(0, params, 0, size_of::<GpuPressureParams>() as u64),
                ranged_binding(1, &grid.fixed, 0, 16 * u64::from(n)),
                storage_binding(2, &grid.pressure),
                storage_binding(3, &buffer(16 * u64::from(n))?),
                storage_binding(4, &buffer(4 * u64::from(c))?),
                storage_binding(5, &buffer(16 * u64::from(n.div_ceil(128)))?),
                storage_binding(6, &buffer(24)?),
            ],
        });
        let module = compile_module(ctx, "MGPCG", include_str!("../../shaders/mgpcg.wgsl"))?;
        let pl = pipeline_layout(device, "MGPCG", &layout);
        let kernels = [
            "initialize",
            "restrict_residual",
            "precondition",
            "first",
            "direction",
            "product",
            "coefficient",
            "update",
            "next",
        ]
        .iter()
        .map(|name| build_pipeline(device, name, &pl, &module, name))
        .collect::<FluidResult<Vec<_>>>()?;
        Ok(Self {
            bind,
            kernels,
            fine: flat_groups(n, 128),
            coarse: flat_groups(c, 128),
        })
    }
    pub(super) fn project(&self, pass: &mut wgpu::ComputePass<'_>, iters: u32) {
        let mut run = |k: usize| {
            let shape = match k {
                1 => self.coarse,
                3 | 6 | 8 => (1, 1, 1),
                _ => self.fine,
            };
            dispatch(pass, "mgpcg", &self.kernels[k], &self.bind, shape);
        };
        for k in [0, 1, 2, 3] {
            run(k);
        }
        for _ in 0..iters {
            for k in [4, 5, 6, 7, 1, 2, 8] {
                run(k);
            }
        }
    }
}
