// ba-fluid-gpu gas brick gather (private to gas_solver.rs).
struct ExtractParams {
  grid_dims: vec4<u32>,   // nx, ny, nz, active_brick_count
};

@group(0) @binding(0) var<uniform> params: ExtractParams;
@group(0) @binding(1) var<storage, read> scalars_in: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> vel_in: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> active_bricks: array<u32>;
@group(0) @binding(4) var<storage, read_write> scalars_out: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> vel_out: array<vec4<f32>>;

const BRICK_AXIS: u32 = 8u;
const BRICK_VOXELS: u32 = 512u;
const WG_SIZE: u32 = 64u;

@compute @workgroup_size(64)
fn gather_bricks(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  let total = params.grid_dims.w * BRICK_VOXELS;
  let row = gid.x + gid.y * (nwg.x * WG_SIZE);
  if (row >= total) {
    return;
  }
  let brick = row / BRICK_VOXELS;
  if (brick >= arrayLength(&active_bricks)) {
    return;
  }
  let local = row - brick * BRICK_VOXELS;
  let key = active_bricks[brick];
  let base_x = (key & 1023u) * BRICK_AXIS;
  let base_y = ((key >> 10u) & 1023u) * BRICK_AXIS;
  let base_z = (key >> 20u) * BRICK_AXIS;
  let x = base_x + (local & 7u);
  let y = base_y + ((local >> 3u) & 7u);
  let z = base_z + (local >> 6u);

  var s = vec4<f32>(0.0);
  var v = vec4<f32>(0.0);
  if (x < nx && y < ny && z < nz) {
    let cell = x + y * nx + z * nx * ny;
    if (cell < arrayLength(&scalars_in)) {
      s = scalars_in[cell];
    }
    if (cell < arrayLength(&vel_in)) {
      v = vel_in[cell];
    }
  }
  if (row < arrayLength(&scalars_out)) {
    scalars_out[row] = s;
  }
  if (row < arrayLength(&vel_out)) {
    vel_out[row] = v;
  }
}
