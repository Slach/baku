// Inextensible, unshearable Cosserat variant. One workgroup per strand;
// parallel inertial prediction, root-to-tip block projection. Coordinates in metres.
struct Step {
    old_q:vec4f, new_q:vec4f, old_t:vec4f, new_t:vec4f,
    wind_dt:vec4f, material:vec4f, contact:vec4f, info:vec4u,
    previous:array<vec4f,8>, current:array<vec4f,8>,
}
struct Rest { pos_len:vec4f, intrinsic:vec4f }
struct Particle { point:vec4f, velocity:vec4f, rotation:vec4f }
struct Cell {
    count:atomic<i32>, vx:atomic<i32>,vy:atomic<i32>,vz:atomic<i32>,
    x:atomic<i32>,y:atomic<i32>,z:atomic<i32>,reserved:atomic<i32>,
}
@group(0) @binding(0) var<uniform> step: Step;
@group(0) @binding(1) var<storage,read> rest:array<Rest>;
@group(0) @binding(2) var<storage,read_write> state:array<Particle>;
@group(0) @binding(3) var<storage,read_write> grid:array<Cell>;
@group(0) @binding(4) var<storage,read_write> out_pos:array<vec4f>;

fn unit(x:vec3f, fallback:vec3f) -> vec3f {
    let d=dot(x,x);
    return select(fallback, x*inverseSqrt(max(1e-16,d)), d>1e-16);
}
fn safe_q(q:vec4f)->vec4f {
    let d=dot(q,q);
    return select(vec4f(0,0,0,1), q*inverseSqrt(max(1e-16,d)),d>1e-16);
}
fn product(a:vec4f,b:vec4f)->vec4f {
    return vec4f(a.w*b.xyz+b.w*a.xyz+cross(a.xyz,b.xyz),a.w*b.w-dot(a.xyz,b.xyz));
}
fn inv(q:vec4f)->vec4f { return vec4f(-q.xyz,q.w); }
fn rotate(q:vec4f,v:vec3f)->vec3f {
    return v+2.0*cross(q.xyz,cross(q.xyz,v)+q.w*v);
}
fn arc(a:vec3f,b:vec3f)->vec4f {
    let d=1.0+dot(a,b);
    if d<0.000001 {
        let r=select(vec3f(1,0,0),vec3f(0,1,0),abs(a.x)>0.75);
        return vec4f(normalize(cross(a,r)),0);
    }
    return safe_q(vec4f(cross(a,b),d));
}
fn capped(p:vec3f, speed:f32)->vec3f {
    return p*min(1.0,speed*inverseSqrt(max(1e-10,dot(p,p))));
}
// Bounded perfect spatial hash, 32³ cells, 32 mm pitch. Outside this
// head-centred region there is no neighbour response (never wrap/clamp a cell).
fn cell(x:vec3f)->u32 {
    let c=vec3i(floor((x-step.old_t.xyz)*31.25))+vec3i(16);
    if any(c<vec3i(0))||any(c>=vec3i(32)) { return 32768u; }
    return u32(c.x+32*c.y+1024*c.z);
}

@compute @workgroup_size(128)
fn scatter(@builtin(global_invocation_id) id:vec3u) {
    if id.x>=33u*step.info.x {return;}
    let p=state[id.x];
    let i=cell(p.point.xyz);
    if i>=32768u { return; }
    // At most 8192*33 contributors, bounded to fit signed 32-bit sums.
    let v=vec3i(round(clamp(p.velocity.xyz,vec3f(-12),vec3f(12))*512.0));
    let x=vec3i(round((p.point.xyz-step.old_t.xyz)*8192.0));
    atomicAdd(&grid[i].count,1);
    atomicAdd(&grid[i].vx,v.x);atomicAdd(&grid[i].vy,v.y);atomicAdd(&grid[i].vz,v.z);
    atomicAdd(&grid[i].x,x.x);atomicAdd(&grid[i].y,x.y);atomicAdd(&grid[i].z,x.z);
}

// Keep a constant-length segment outside a sphere. If its closest point
// is interior, use the tangent cone; otherwise solve the endpoint circle.
fn outside(p:vec3f,d:vec3f,len:f32,r:f32)->vec3f {
    let pp=dot(p,p);
    if pp>=(r+len)*(r+len){return d;}
    let dist=sqrt(max(pp,1e-14));
    let n=p/dist;
    let limit2=max(0.,pp-r*r);
    var h=-sqrt(limit2)/dist;
    if limit2>=len*len || pp<r*r {
        h=clamp((r*r-pp-len*len)/(2.0*dist*len),-1.,1.);
    }
    let s=dot(n,d);
    if s>=h {return d;}
    let ortho=select(vec3f(0,1,0),vec3f(1,0,0),abs(n.y)>.85);
    return h*n+sqrt(max(0.,1.-h*h))*unit(d-n*s,normalize(cross(n,ortho)));
}
var<workgroup> prediction:array<vec4f,32>;
var<workgroup> previous:array<vec4f,32>;
var<workgroup> director:array<vec4f,32>;
var<workgroup> intrinsic:array<vec4f,32>;
var<workgroup> solved:array<vec4f,32>;
var<workgroup> anchor:array<vec4f,32>;
var<workgroup> hit:array<u32,32>;

@compute @workgroup_size(32)
fn rods(@builtin(workgroup_id) group:vec3u,@builtin(local_invocation_index) lane:u32) {
    let root=group.x*33u;
    let j=root+lane+1u;
    let basis=rest[j];
    let body=state[j];
    let dt=step.wind_dt.w;
    let dt2=dt*dt;
    var pos=body.point.xyz;
    var vel=body.velocity.xyz;
    let u=f32(lane+1u)/32.;
    let phase=fract(f32(group.x)*0.61803399);
    let hash=cell(pos);
    var cohesion=vec3f(0.);
    if (step.material.w>0.0 || step.contact.y>0.0) && hash<32768u {
        let count=atomicLoad(&grid[hash].count);
        if count>1 {
            let iv=vec3f(f32(atomicLoad(&grid[hash].vx)),f32(atomicLoad(&grid[hash].vy)),f32(atomicLoad(&grid[hash].vz)));
            let ip=vec3f(f32(atomicLoad(&grid[hash].x)),f32(atomicLoad(&grid[hash].y)),f32(atomicLoad(&grid[hash].z)));
            let avg=iv/(512.*f32(count));
            vel=mix(vel,avg,step.material.w*u);
            cohesion=(step.old_t.xyz+ip/(8192.*f32(count))-pos)*step.contact.y;
        }
    }
    anchor[lane]=body.point;
    intrinsic[lane]=basis.intrinsic;
    director[lane]=body.rotation;
    let drag=step.material.z*(.7+.6*phase);
    let root_pos=rest[root].pos_len.xyz;
    for(var k=0u;k<step.info.y;k++){
        let f=f32(k+1u)/f32(step.info.y);
        let f0=f32(k)/f32(step.info.y);
        let spin=safe_q(mix(step.old_q,step.new_q,f));
        let q0=safe_q(mix(step.old_q,step.new_q,f0));
        let tr=mix(step.old_t.xyz,step.new_t.xyz,f);
        let prior=mix(step.old_t.xyz,step.new_t.xyz,f0);
        let rig=tr+rotate(product(spin,inv(q0)),pos-prior);
        let pose=tr+rotate(spin,basis.pos_len.xyz);
        // Bounded transport of a sudden root velocity shock; the free ends trail.
        let shock=min(1.,length(rig-pos)*8.);
        let weight=.92*pow(1.-u,6.)+(.06+.26*shock)*(1.-.69*u);
        let acc=vec3f(0,0,-9.81)+cohesion+drag*(step.wind_dt.xyz-vel)+(pose-pos)*(16.+11.*phase);
        let proposal=mix(pos+dt*vel+dt2*acc,rig,weight);
        previous[lane]=vec4f(pos,0.);
        prediction[lane]=vec4f(proposal,basis.pos_len.w);
        workgroupBarrier();
        if lane==0u {
            var lead=tr+rotate(spin,root_pos);
            var q=spin;
            // The root and each already-finalised parent have zero inverse
            // mass in this directional projection. No global scatter races.
            for(var i=0u;i<32u;i++){
                let item=prediction[i];
                let length0=item.w;
                let ref_q=safe_q(product(q,intrinsic[i]));
                let axis=rotate(ref_q,vec3f(0,0,1));
                let guessed=unit(item.xyz-lead,axis);
                let alpha=step.material.x*(.69+.54*phase);
                let compliance=alpha/(dt2+alpha);
                // Limit elastic curvature at the rest director, independently of
                // roll. A leader shock must not fold an edge back on itself.
                let elastic=guessed-axis*dot(axis,guessed);
                let curvature=length0*(1.85+2.7*phase);
                let trial=unit(axis+capped(elastic*compliance,curvature),axis);
                let transported=rotate(product(product(spin,inv(q0)),director[i]),vec3f(0,0,1));
                // Bound the relative angular increment. Do not feed a
                // high-frequency projection jump back as angular momentum.
                var d=unit(transported+capped((trial-transported)*.44,dt*5.7),trial);
                var contact=0u;
                for(var b=0u;b<step.info.z;b++){
                    let s0=step.previous[b];
                    let s1=mix(step.previous[b],step.current[b],f);
                    let p=lead-s1.xyz;
                    let r=s1.w+step.contact.x;
                    let sweep_span=lead-anchor[i].xyz+s0.xyz-s1.xyz;
                    let broad=r+length0+length(sweep_span);
                    if dot(p,p)>broad*broad{continue;}
                    let old=anchor[i].xyz-s0.xyz;
                    let travel=p+d*length0-old;
                    let t=clamp(-dot(old,travel)/max(1e-15,dot(travel,travel)),0.,1.);
                    let closest=old+travel*t;
                    if dot(closest,closest)<r*r && t<.999{
                        let normal=unit(closest,unit(old,axis));
                        let to=p+d*length0;
                        d=unit(d+normal*(max(0.,r-dot(to,normal))/length0),d);
                        contact=1u;
                    }
                    let safe=outside(p,d,length0,r);
                    if dot(safe-d,safe-d)>1e-12{contact=1u;}
                    d=safe;
                }
                // Split swing/twist: the shortest swing changes the tangent
                // without introducing extra roll. Project relative axial roll
                // with XPBD normalised compliance (zero is a hard constraint).
                let aligned=product(arc(axis,d),ref_q);
                var spin_delta=vec4f(0,0,0,1);
                if step.material.y>0. {
                    let diff=product(inv(aligned),director[i]);
                    let eta=step.material.y/(dt2+step.material.y);
                    spin_delta=safe_q(vec4f(0.,0.,diff.z*sign(diff.w)*eta,1.-eta+eta*abs(diff.w)));
                }
                q=safe_q(product(aligned,spin_delta));
                director[i]=q;
                lead=lead+length0*d;
                solved[i]=vec4f(lead,2.*atan2(spin_delta.z,spin_delta.w));
                hit[i]=contact;
            }
        }
        workgroupBarrier();
        let point=solved[lane].xyz;
        vel=capped((point-pos)/dt,11.)*select(.81,.37,hit[lane]!=0u);
        pos=point;
        workgroupBarrier();
    }
    if lane==0u {
        let p=vec4f(step.new_t.xyz+rotate(step.new_q,root_pos),0.);
        state[root]=Particle(p,vec4f(0.),step.new_q);
        out_pos[root]=p;
    }
    state[j]=Particle(solved[lane],vec4f(vel,0),director[lane]);
    out_pos[j]=solved[lane];
}
