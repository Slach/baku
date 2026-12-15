// ba-fluid-gpu gas frame statistics (private to gas_solver.rs).
struct StatsParams {
  grid_dims: vec4<u32>,   // nx, ny, nz, cell_count
};

@group(0) @binding(0) var<uniform> params: StatsParams;
@group(0) @binding(1) var<storage, read> scalars_in: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> counters: array<atomic<u32>>;

const WG_SIZE: u32 = 64u;

@compute @workgroup_size(64)
fn reduce_max_temperature(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let count = params.grid_dims.w;
  let row = gid.x + gid.y * (nwg.x * WG_SIZE);
  if (row >= count) {
    return;
  }
  if (row >= arrayLength(&scalars_in) || arrayLength(&counters) <= 6u) {
    return;
  }
  // Non-negative IEEE-754 bit patterns order exactly like the floats they
  // encode, so an integer atomicMax is a float max with no float atomics.
  let temperature = max(scalars_in[row].y, 0.0);
  atomicMax(&counters[6], bitcast<u32>(temperature));
}
