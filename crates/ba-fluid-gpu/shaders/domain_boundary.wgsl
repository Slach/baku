// Identical closed-face slip and open-face retirement for fused and
// swept advection. Keep the original arithmetic on both backends.
struct Drift {
  pos: vec3<f32>,
  vel: vec3<f32>,
  live: bool,
};

fn domain_boundary(position:vec3<f32>,velocity:vec3<f32>,margin:f32,
                   restitution:f32,lo:vec3<f32>,hi:vec3<f32>,mask:u32)->Drift{
  var p=position;
  var v=velocity;
  var live = true;
  for (var axis = 0u; axis < 3u; axis++) {
    if ((mask & (1u << (2u * axis))) != 0u) {
      if (p[axis] < lo[axis] + margin) {
        p[axis] = lo[axis] + margin;
        v[axis] -= (1.0 + restitution) * min(v[axis], 0.0);
      }
    } else if (p[axis] < lo[axis]) { live = false; }
    if ((mask & (2u << (2u * axis))) != 0u) {
      if (p[axis] > hi[axis] - margin) {
        p[axis] = hi[axis] - margin;
        v[axis] -= (1.0 + restitution) * max(v[axis], 0.0);
      }
    } else if (p[axis] > hi[axis]) { live = false; }
  }

  return Drift(p,v,live);
}
