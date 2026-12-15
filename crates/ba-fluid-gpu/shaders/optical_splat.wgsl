// After the final swept drift, reuse the idle MAC fixed-point and viscosity
// buffers. No particle readback, no dense high-resolution optical volume.
struct Params {
  dims: vec4<u32>, // cells, primary count (after band rebalance)
  origin: vec4<f32>, // world origin, dx
  counts: vec4<u32>, // secondary capacity, vertex count, closed mask, mixed
  time: vec4<f32>, // end time, frame dt, lifetime cap, radius scale
  densities: vec4<f32>, // volume fractions to mass coordinates
}
struct Primary { pos: vec4<f32>, vel: vec4<f32>, c0: vec4<f32>, c1: vec4<f32>, c2: vec4<f32> }
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage,read> markers: array<Primary>;
@group(0) @binding(2) var<storage,read> drops: array<PackedDrop>;
@group(0) @binding(3) var<storage,read> solids: array<vec4<f32>>;
@group(0) @binding(4) var<storage,read_write> grid: array<atomic<i32>>;
@group(0) @binding(5) var<storage,read_write> vertices: array<vec4<f32>>;

@group(0) @binding(6) var<storage,read> positions: array<f32>;

fn coord(p: vec3<f32>) -> vec3<f32> {
  return clamp((p-params.origin.xyz)/params.origin.w, vec3<f32>(0.0), vec3<f32>(params.dims.xyz)-vec3<f32>(0.0001));
}
fn offset(k: u32) -> vec3<u32> { return vec3<u32>(k&1u,(k>>1u)&1u,k>>2u); }
fn span()->u32 { return params.counts.w+u32(params.counts.x>0u); }
fn index(q: vec3<u32>) -> u32 {
  let d = params.dims.xyz+vec3<u32>(1u);
  return 4u*span()*(q.x+d.x*(q.y+d.y*q.z));
}
fn weight(t: vec3<f32>, o: vec3<u32>) -> f32 {
  let w = select(vec3<f32>(1.0)-t,t,o!=vec3<u32>(0u));
  return w.x*w.y*w.z;
}
fn wall(g: vec3<f32>) -> f32 {
  let c = vec3<u32>(g);
  let d = params.dims.xyz;
  var gap = solids[c.x+d.x*(c.y+d.y*c.z)].w / params.origin.w;
  for (var a=0u; a<3u; a++) {
    if ((params.counts.z & (1u<<(2u*a))) != 0u) { gap = min(gap,g[a]); }
    if ((params.counts.z & (2u<<(2u*a))) != 0u) { gap = min(gap,f32(d[a])-g[a]); }
  }
  return 1.0-smoothstep(0.5,2.5,gap);
}

@compute @workgroup_size(128)
fn scatter(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
  let i = gid.x+gid.y*128u*ng.x;
  if (params.counts.w != 0u && i < params.dims.w) {
    let m = markers[i];
    if ((bitcast<u32>(m.c2.w)&1u) != 0u) {
      let g = coord(m.pos.xyz);
      let bits = select(0u,bitcast<u32>(m.c1.w)-0x80800000u,m.c1.w<0.0);
      let x = vec3<f32>(vec3<u32>(bits,bits>>10u,bits>>20u)&vec3<u32>(1023u))/1023.0;
      let f = vec4<f32>(max(0.0,1.0-dot(x,vec3<f32>(1.0))),x);
      let scale = 65536.0*m.vel.w/(params.origin.w*params.origin.w*params.origin.w);
      for (var k=0u;k<8u;k++) {
        let o = offset(k);
        let b = index(vec3<u32>(g)+o);
        let q = vec4<i32>(round(f*(scale*weight(fract(g),o))));
        for (var j=0u;j<4u;j++) { if (q[j]>0) { atomicAdd(&grid[b+j],q[j]); } }
      }
    }
  }
  if (i>=params.counts.x) { return; }
  let w = drops[i];
  if (!drop_live(w) || drop_fraction(w)==0.0) { return; }
  let g = drop_cell(w,params.dims.xyz);
  let edge = wall(g);
  let age = max(0.0,params.time.x-w.birth);
  // Optical depth is projected bubble area per area of support.
  // One record stands for an unresolved raft. Drainage reduces coverage
  // before the film disappears. Age and wall fraction use the same weights.
  let r = drop_radius(w,params.time.w)/params.origin.w;
  let footprint = min(4.0, 24.0 * r * r);
  let strength = footprint*drop_fade(age,drop_lifetime(w,params.time.z),params.time.y)*drop_fraction(w);
  for (var k=0u;k<8u;k++) {
    let o = offset(k);
    let b = index(vec3<u32>(g)+o);
    let value = strength*weight(fract(g),o)*16384.0;
    atomicAdd(&grid[b+4u*params.counts.w],i32(round(value)));
    atomicAdd(&grid[b+4u*params.counts.w+1u],i32(round(value*edge)));
    atomicAdd(&grid[b+4u*params.counts.w+2u],i32(round(value*min(age,60.0))));
  }
}

@compute @workgroup_size(128)
fn gather(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
  let i = gid.x+gid.y*128u*ng.x;
  if (i>=params.counts.y) { return; }
  let g = coord(vec3<f32>(positions[3u*i],positions[3u*i+1u],positions[3u*i+2u]));
  var f = vec4<f32>(0.0);
  var foam = vec3<f32>(0.0);
  for (var k=0u;k<8u;k++) {
    let o = offset(k);
    let b = index(vec3<u32>(g)+o);
    let w = weight(fract(g),o);
    if (params.counts.w!=0u) { for (var j=0u;j<4u;j++) { f[j] += w*f32(atomicLoad(&grid[b+j])); }
    }
    if (params.counts.x!=0u) {
      for (var j=0u;j<3u;j++) { foam[j] += w*f32(atomicLoad(&grid[b+4u*params.counts.w+j])); }
    }
  }
  if(params.counts.w!=0u){
  f *= params.densities;
  let sum = dot(f,vec4<f32>(1.0));
  vertices[span()*i] = select(vec4<f32>(1.0,0.0,0.0,0.0),f/max(sum,1e-6),sum>0.0);
  }
  if(params.counts.x==0u){return;}
  let density = 1.0-exp(-foam.x*(1.1/16384.0));
  vertices[span()*i+params.counts.w] = vec4<f32>(density,density*foam.y/max(foam.x,1e-6),foam.z/max(foam.x,1e-6),0.0);
}
