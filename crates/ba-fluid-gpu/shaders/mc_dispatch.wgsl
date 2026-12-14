// ba-fluid-gpu Marching Cubes dispatch builder (private to mesher.rs).
struct GpuDispatchArgs {
  x: u32,   // workgroups along the flat cell-index axis
  y: u32,
  z: u32,
  pad: u32,
};

@group(0) @binding(0) var<storage, read_write> counters: array<atomic<u32>>;
@group(0) @binding(1) var<storage, read_write> dispatch_args: GpuDispatchArgs;
@group(0) @binding(2) var<storage, read> active_cells: array<vec2<u32>>;

const WORKGROUP_SIZE: u32 = 128u;
// max_compute_workgroups_per_dimension on every backend wgpu targets; a grid
// above 128 * 65535 active cells is split over Y and packed along X, which
// extract_triangles linearizes as gid.x + gid.y * (num_workgroups.x * 128).
const MC_MAX_WORKGROUPS: u32 = 65535u;

@compute @workgroup_size(1)
fn build_mc_dispatch() {
  // counters[2] is the active cell count written by classify_active_cells.
  let capacity = arrayLength(&active_cells);
  let live = min(atomicLoad(&counters[2]), capacity);
  let groups = max((live + WORKGROUP_SIZE - 1u) / WORKGROUP_SIZE, 1u);
  let lim = MC_MAX_WORKGROUPS;
  let y = max((groups + lim - 1u) / lim, 1u);
  let x = min(groups, lim);
  dispatch_args.x = x;
  dispatch_args.y = y;
  dispatch_args.z = 1u;
}
