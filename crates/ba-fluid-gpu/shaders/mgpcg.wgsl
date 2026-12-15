// Two-level additive geometric multigrid preconditioner with a PCG outer
// iteration. A = -L on the quantized active rows of the production MAC
// stencil. b is minus the stored RHS. Air is a zero Dirichlet neighbour.
struct Params { dims:vec4<u32>, dx:vec4<f32>, solver:vec4<f32>, flags:vec4<u32> }
struct State { r:f32, z:f32, p:f32, ap:f32 }
struct Scalars { rz:f32, alpha:f32, beta:f32, b2:f32, r2:f32, stopped:u32 }
@group(0) @binding(0) var<uniform> cfg:Params;
@group(0) @binding(1) var<storage,read> rows:array<vec4<u32>>;
@group(0) @binding(2) var<storage,read_write> pressure:array<f32>;
@group(0) @binding(3) var<storage,read_write> state:array<State>;
@group(0) @binding(4) var<storage,read_write> coarse:array<f32>;
@group(0) @binding(5) var<storage,read_write> partial:array<vec4<f32>>;
@group(0) @binding(6) var<storage,read_write> data:Scalars;
var<workgroup> sums:array<vec4<f32>,128>;

fn decode(bits:u32)->vec3<f32>{
  if(cfg.solver.w==0.0){return unpack4x8unorm(bits).xyz;}
  return vec3<f32>(vec3<u32>(bits,bits>>10u,bits>>20u)&vec3<u32>(1023u))/1023.0;
}
fn flat(c:vec3<u32>,n:vec3<u32>)->u32{return c.x+n.x*(c.y+n.y*c.z);}
fn xyz(i:u32,n:vec3<u32>)->vec3<u32>{return vec3<u32>(i%n.x,(i/n.x)%n.y,i/(n.x*n.y));}
fn sample_at(c:vec3<u32>,direction:bool)->f32{
  let n=cfg.dims.xyz;
  if(any(c>=n)){return 0.0;}
  let i=flat(c,n);
  if(direction){return state[i].p;}
  return pressure[i];
}
fn apply(i:u32,direction:bool)->f32{
  let st=rows[i];
  if(st.z==0u){return 0.0;}
  let c=xyz(i,cfg.dims.xyz);
  let w=decode(st.x);
  let e=decode(st.y);
  let centre=sample_at(c,direction);
  var result=0.0;
  for(var a=0u;a<3u;a++){
    var step=vec3<u32>();step[a]=1u;
    result+=w[a]*(centre-sample_at(c-step,direction))+e[a]*(centre-sample_at(c+step,direction));
  }
  return result;
}
fn reduce(v:vec4<f32>,lane:u32)->vec4<f32>{
  sums[lane]=v;
  for(var k=64u;k>0u;k>>=1u){
    workgroupBarrier();
    if(lane<k){sums[lane]+=sums[lane+k];}
  }
  workgroupBarrier();
  return sums[0];
}
fn total(lane:u32)->vec4<f32>{
  var a=vec4<f32>();
  for(var k=lane;k<arrayLength(&partial);k+=128u){a+=partial[k];}
  return reduce(a,lane);
}
@compute @workgroup_size(128)
fn initialize(@builtin(global_invocation_id) g:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>){
  let i=g.x+g.y*ng.x*128u;
  if(i>=arrayLength(&state)){return;}
  state[i].r=select(0.0,-bitcast<f32>(rows[i].w)-apply(i,false),rows[i].z!=0u);
  state[i].p=0.0;
}

// P is constant on a fully connected 2³ aggregate. Reject every cut,
// partial or missing link rather than folding two chambers into one.
// One diagonal coarse solve with diag(Pᵀ A P) = sum of exterior weights.
@compute @workgroup_size(128)
fn restrict_residual(@builtin(global_invocation_id) g:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>){
  let j=g.x+g.y*ng.x*128u;
  if(j>=arrayLength(&coarse)){return;}
  let n=cfg.dims.xyz;
  let base=2u*xyz(j,(n+1u)/2u);
  var diagonal=0.0;
  var r=0.0;
  coarse[j]=0.0;
  if(any(base+1u>=n)){return;}
  for(var k=0u;k<8u;k++){
    let bit=vec3<u32>(k,k>>1u,k>>2u)&vec3<u32>(1u);
    let i=flat(base+bit,n);
    let row=rows[i];
    if(row.z==0u){return;}
    let lo=decode(row.x);
    let hi=decode(row.y);
    if(any(select(hi,lo,bit!=vec3<u32>())==vec3<f32>())){return;}
    diagonal+=dot(select(lo,hi,bit!=vec3<u32>()),vec3<f32>(1.0));
    r+=state[i].r;
  }
  if(diagonal>1e-6){coarse[j]=r/diagonal;}
}
@compute @workgroup_size(128)
fn precondition(@builtin(global_invocation_id) g:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>,@builtin(local_invocation_index) lane:u32){
  let i=g.x+g.y*ng.x*128u;
  var local=vec4<f32>();
  if(i<arrayLength(&state)){
    let n=cfg.dims.xyz;
    let j=flat(xyz(i,n)/2u,(n+1u)/2u);
    let r=state[i].r;
    let z=0.65*bitcast<f32>(rows[i].z)*r+coarse[j];
    state[i].z=z;
    let b=select(0.0,bitcast<f32>(rows[i].w),rows[i].z!=0u);
    local=vec4<f32>(r*z,r*r,b*b,0.0);
  }
  let v=reduce(local,lane);
  if(lane==0u && i<arrayLength(&state)){partial[i/128u]=v;}
}
@compute @workgroup_size(128)
fn first(@builtin(local_invocation_index) lane:u32){
  let v=total(lane);
  if(lane==0u){data=Scalars(v.x,0.,0.,v.z,v.y,u32(v.y<=max(1e-16,1e-8*v.z)));}
}
@compute @workgroup_size(128)
fn next(@builtin(local_invocation_index) lane:u32){
  let v=total(lane);
  if(lane==0u && data.stopped==0u){
    data.beta=v.x/max(data.rz,1e-30);
    data.rz=v.x;
    data.r2=v.y;
    if(v.y<=max(1e-16,1e-8*data.b2) || !(v.x>0.)){data.stopped=1u;}
  }
}
@compute @workgroup_size(128)
fn direction(@builtin(global_invocation_id) g:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>){
  let i=g.x+g.y*ng.x*128u;
  if(i<arrayLength(&state)&&data.stopped==0u){state[i].p=state[i].z+data.beta*state[i].p;}
}
@compute @workgroup_size(128)
fn product(@builtin(global_invocation_id) g:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>,@builtin(local_invocation_index) lane:u32){
  let i=g.x+g.y*ng.x*128u;
  var dot_product=0.0;
  if(i<arrayLength(&state)&&data.stopped==0u){
    let ap=apply(i,true);
    state[i].ap=ap;
    dot_product=state[i].p*ap;
  }
  let v=reduce(vec4<f32>(dot_product,0.,0.,0.),lane);
  if(lane==0u && i<arrayLength(&state)){partial[i/128u]=v;}
}
@compute @workgroup_size(128)
fn coefficient(@builtin(local_invocation_index) lane:u32){
  let d=total(lane).x;
  if(lane==0u && data.stopped==0u){
    if(!(d>1e-30)){data.stopped=1u;}else{data.alpha=data.rz/d;}
  }
}
@compute @workgroup_size(128)
fn update(@builtin(global_invocation_id) g:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>){
  let i=g.x+g.y*ng.x*128u;
  if(i>=arrayLength(&state)||data.stopped!=0u){return;}
  pressure[i]=clamp(pressure[i]+data.alpha*state[i].p,-1e7,1e7);
  state[i].r-=data.alpha*state[i].ap;
}
