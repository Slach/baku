// Curvature from the trace of the colour Hessian restricted to the two
// tangent directions. The normal second derivative (including arbitrary
// 1D changes of interface width) does not contribute. Units are κ h.
fn mixed_derivative(p:vec3<i32>,u:vec3<i32>,v:vec3<i32>)->f32{
  return 0.25*(interface_colour(p+u+v)+interface_colour(p-u-v)
              -interface_colour(p+u-v)-interface_colour(p-u+v));
}
fn interface_curvature(p:vec3<i32>)->f32{
  let ex=vec3<i32>(1,0,0);
  let ey=vec3<i32>(0,1,0);
  let ez=vec3<i32>(0,0,1);
  let c=interface_colour(p);
  let a=vec3<f32>(interface_colour(p-ex),interface_colour(p-ey),interface_colour(p-ez));
  let b=vec3<f32>(interface_colour(p+ex),interface_colour(p+ey),interface_colour(p+ez));
  let g=(b-a)*0.5;
  let mag=length(g);
  if (mag<0.01){return 0.0;}
  let n=g/mag;
  let diagonal=a+b-2.0*c;
  let off=vec3<f32>(mixed_derivative(p,ey,ez),mixed_derivative(p,ez,ex),mixed_derivative(p,ex,ey));
  let trace=dot(vec3<f32>(1.0)-n*n,diagonal)-2.0*dot(n.yzx*n.zxy,off);
  return clamp(-trace/mag,-2.0,2.0)*smoothstep(0.01,0.12,mag);
}
