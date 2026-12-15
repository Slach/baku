// Six words per resident secondary. Keep the slot implicit and birth in
// full precision: (slot,birth) must not alias when a vacancy is reused.
// XYZ: UNORM20 in the domain. Spare high bits carry optical history.
// velocity / lifetime: binary16. Zero lifetime marks a hole and -1
// denotes the exact shared lifetime (do not round the master cap).
struct PackedDrop {
  x: u32, y: u32, z: u32, vxy: u32, vz_time: u32, birth: f32,
}
const POS_MASK: u32 = 1048575u;
fn drop_live(p: PackedDrop)->bool {return (p.vz_time>>16u)!=0u;}
fn drop_kind(p: PackedDrop)->f32 {return f32((p.x>>27u)&3u);}
fn drop_density(p: PackedDrop)->f32 {return f32((p.x>>20u)&127u)/127.0;}
fn drop_fraction(p: PackedDrop)->f32 {return f32((p.x>>29u)|((p.y>>29u)<<3u))/63.0;}
fn drop_cell(p: PackedDrop,n:vec3<u32>)->vec3<f32>{
  return vec3<f32>(vec3<u32>(p.x,p.y,p.z)&vec3<u32>(POS_MASK))*(vec3<f32>(n)/1048575.0);
}
fn drop_radius(p:PackedDrop,limit:f32)->f32{return f32(p.z>>20u)*(limit/4095.0);}
fn drop_velocity(p:PackedDrop)->vec3<f32>{
  return vec3<f32>(unpack2x16float(p.vxy),unpack2x16float(p.vz_time).x);
}
fn drop_lifetime(p:PackedDrop,cap:f32)->f32{
  let life=unpack2x16float(p.vz_time).y;
  return select(min(life,cap),cap,life<0.0);
}
fn drop_fade(age:f32,life:f32,dt:f32)->f32{
  return smoothstep(0.0,6.0*dt,age)*smoothstep(0.0,12.0*dt,life-age);
}
fn set_position(p:PackedDrop,g:vec3<f32>,n:vec3<u32>)->PackedDrop{
  var out=p;
  let q=vec3<u32>(round(clamp(g/vec3<f32>(n),vec3<f32>(0.0),vec3<f32>(1.0))*1048575.0));
  out.x=(p.x&~POS_MASK)|q.x;
  out.y=(p.y&~POS_MASK)|q.y;
  out.z=(p.z&~POS_MASK)|q.z;
  return out;
}
fn set_motion(p:PackedDrop,v:vec3<f32>,kind:f32,r:f32,limit:f32,lifetime:f32,cap:f32)->PackedDrop{
  var out=p;
  out.x=(p.x&~(3u<<27u))|(u32(kind)<<27u);
  out.z=(p.z&POS_MASK)|(u32(clamp(round(4095.0*r/limit),1.0,4095.0))<<20u);
  out.vxy=pack2x16float(v.xy);
  out.vz_time=pack2x16float(vec2<f32>(v.z,select(lifetime,-1.0,lifetime>=cap)));
  return out;
}
