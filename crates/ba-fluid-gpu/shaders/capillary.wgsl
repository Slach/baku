// An independent damped gravity-capillary sheet. The wave is never fed
// into the finite-volume bulk height or momentum. All lengths are metres.
struct Sheet {
  dims: vec4<u32>,             // nx, ny, film mode, number of wave substeps
  grid: vec4<f32>,             // origin xy, pitch xy
  physics: vec4<f32>,          // gravity, sigma/rho, effective depth, damping
  time: vec4<f32>,             // substep dt, frame dt, reserved, wake coupling
  body: vec4<f32>,             // centre in chart coordinates, cos and sin
  tool: vec4<f32>,             // half extents, bottom relative to bed, omega
  motion: vec4<f32>,           // linear velocity.xy, enabled, reserved
  impact: vec4<f32>,           // centre, radius, peak deposited thickness
  kick: vec4<f32>,             // initial vertical velocity, twice kinematic viscosity
};
@group(0) @binding(0) var<uniform> params: Sheet;
@group(0) @binding(1) var<storage,read_write> bulk: array<vec4<f32>>;
@group(0) @binding(2) var<storage,read_write> wave_in: array<vec4<f32>>;
@group(0) @binding(3) var<storage,read_write> wave_out: array<vec4<f32>>;
@group(0) @binding(4) var<storage,read_write> lap: array<f32>;
@group(0) @binding(5) var<storage,read> bed: array<f32>;
@group(0) @binding(6) var<storage,read_write> forcing: array<vec4<f32>>;

fn neighbours(i:u32) -> vec4<u32> {
  let n=params.dims.x;
  let x=i%n;
  return vec4<u32>(select(i-1u,i,x==0u),select(i+1u,i,x+1u==n),
                   select(i-n,i,i<n),select(i+n,i,i+n>=params.dims.y*n));
}
fn laplacian(f:f32, adjacent:vec4<f32>) -> f32 {
  let h=params.grid.zw;
  return (adjacent.x-2.0*f+adjacent.y)/(h.x*h.x)
       + (adjacent.z-2.0*f+adjacent.w)/(h.y*h.y);
}

@compute @workgroup_size(128)
fn drive_sheet(@builtin(global_invocation_id) gid:vec3<u32>) {
  let i=gid.x;
  if(i>=arrayLength(&bulk)){return;}
  let loc=vec2<u32>(i%params.dims.x,i/params.dims.x);
  let p=params.grid.xy+(vec2<f32>(loc)+vec2<f32>(0.5))*params.grid.zw;
  var impulse=0.0;
  if(params.impact.z>0.0) {
    let q=(p-params.impact.xy)/params.impact.z;
    let d=dot(q,q);
    if (d<9.0) {
      let kernel=exp(-d);
      let volume=kernel*params.impact.w;
      if(volume>0.0) {
        bulk[i].x+=volume;
        if(params.dims.z!=0u){bulk[i].w=1.0;}
      }
      impulse+=params.kick.x*(1.0-d)*kernel;
    }
  }
  // A keyed box sweeps a finite footprint, not an infinite line. Force
  // is nonzero only where the lower face intersects this column of fluid.
  var drive=vec4<f32>(0.);
  if(params.motion.z>0.0) {
    let u=params.body.zw;
    let v=vec2<f32>(-u.y,u.x);
    let q=p-params.body.xy;
    let velocity=params.motion.xy+params.tool.w*vec2<f32>(-q.y,q.x);
    let half_move=0.5*params.time.y*velocity;
    let local=vec2<f32>(dot(q+half_move,u),dot(q+half_move,v));
    let extent=params.tool.xy+abs(vec2<f32>(dot(half_move,u),dot(half_move,v)));
    let delta=abs(local)-extent;
    let sdf=length(max(delta,vec2<f32>(0.)))+min(max(delta.x,delta.y),0.);
    let r=2.25*max(params.grid.z,params.grid.w);
    let cover=1.-smoothstep(-r,r,sdf);
    let depth=max(bulk[i].x-max(0.,params.tool.z-bed[i]),0.);
    let immersed=smoothstep(0.,max(0.001,bulk[i].x),depth);
    let n=select(sign(local.y)*v,sign(local.x)*u,delta.x>delta.y);
    let distance=sdf/(2.4*r);
    impulse+=params.time.w*dot(n,velocity)*exp(-distance*distance)*immersed*params.time.y;
    drive=vec4<f32>(velocity*immersed,depth*cover,cover*immersed);
  }
  forcing[i]=drive;
  wave_in[i].y+=impulse;
}

@compute @workgroup_size(128)
fn sheet_laplacian(@builtin(global_invocation_id) gid:vec3<u32>){
  let i=gid.x;
  if(i>=arrayLength(&bulk)){return;}
  let j=neighbours(i);
  let f=wave_in[i].x;
  lap[i]=laplacian(f,vec4<f32>(wave_in[j.x].x,wave_in[j.y].x,wave_in[j.z].x,wave_in[j.w].x));
}

// Symplectic Euler for eta'' = gH Lap(eta) - (sigma/rho)H Lap²(eta).
// Two passes make both derivatives read one immutable time level.
@compute @workgroup_size(128)
fn step_sheet(@builtin(global_invocation_id) gid:vec3<u32>){
  let i=gid.x;
  if(i>=arrayLength(&bulk)){return;}
  let depth=max(bulk[i].x,0.);
  let old=wave_in[i];
  let j=neighbours(i);
  let bend=laplacian(lap[i],vec4<f32>(lap[j.x],lap[j.y],lap[j.z],lap[j.w]));
  let h=min(depth,params.physics.z);
  let dt=params.time.x;
  // The short-wave viscous term damps sub-texel chatter preferentially.
  // Bound its contribution by the explicit diffusion stability interval.
  let v_lap=laplacian(old.y,vec4<f32>(wave_in[j.x].y,wave_in[j.y].y,wave_in[j.z].y,wave_in[j.w].y));
  let k=4.*dot(1./params.grid.zw,1./params.grid.zw);
  let accel=h*(params.physics.x*lap[i]-params.physics.y*bend)+min(params.kick.y,0.3/(dt*k))*v_lap;
  let edge=smoothstep(0.00001,0.0004,depth);
  let rate=(old.y+dt*accel)*exp(-dt*(params.physics.w+40.*(1.-edge)))*edge;
  let limit=0.45*h;
  // Relax the zero-frequency mode left by asymmetric wake forcing.
  let eta=clamp(old.x*exp(-dt*params.physics.w*0.38)+dt*rate,-limit,limit)*edge;
  let crest=smoothstep(0.03,0.19,abs(rate))*smoothstep(0.,0.0005,eta);
  wave_out[i]=vec4<f32>(eta,rate,max(crest,old.z*exp(-dt*4.)),bed[i]);
}
