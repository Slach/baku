//! Portable motion probes, with no prebuilt rig, cache or installation needed.
use anyhow::{Result, ensure};
use ba_hair_gpu::{MAX_GUIDES, POINTS, SEGMENTS};
use serde_json::json;
use std::{
    f32::consts::{PI, TAU},
    io::BufWriter,
};
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let case = args.next().unwrap_or("gust".into());
    let n = args.next().as_deref().unwrap_or("500").parse::<usize>()?;
    ensure!((1..=MAX_GUIDES).contains(&n), "invalid guide count");
    ensure!(
        matches!(case.as_str(), "whip" | "spin" | "coils" | "gust" | "collar"),
        "expected whip, spin, coils, gust or collar"
    );
    let coil = case == "coils";
    let mut points = Vec::with_capacity(n * POINTS);
    for i in 0..n {
        let a = (i as f32) * 2.399963;
        let sign = (i % 24) as f32 / 11.5 - 1.;
        for j in 0..POINTS {
            let u = j as f32 / SEGMENTS as f32;
            let p = if coil {
                let angle = a + TAU * 3. * u;
                let radius = 0.0065 + 0.0015 * (a * 2.).sin();
                [
                    0.110 * a.cos() + radius * angle.cos(),
                    0.23 + 0.039 * a.sin() + radius * angle.sin(),
                    0.075 - 0.202 * u,
                ]
            } else if case == "spin" || case == "whip" {
                [
                    0.012 * a.cos() + 0.036 * u * (a + u).sin(),
                    0.178 + 0.11 * (1. - (-6. * u).exp()) + 0.024 * u * a.sin(),
                    0.076 - (0.316 + 0.043 * a.cos()) * u * u,
                ]
            } else {
                [
                    0.115 * sign + 0.024 * u * (a + 5. * u).cos(),
                    0.197 + 0.074 * u + 0.009 * (a + 6. * u).sin(),
                    0.003 - (0.304 + 0.035 * a.sin()) * u,
                ]
            };
            points.push(p);
        }
    }
    let frames:Vec<_>=(0..120).map(|i|{
   let t=i as f32;
   let yaw=match case.as_str(){
    "whip"=>PI*smooth((t-12.)/8.),
    "spin"=>6.*PI*((t-12.)/24.).clamp(0.,1.),
    "collar"=>1.02*(TAU*t/56.).sin(),
    _=>0.42*(0.07*t).sin()
   };
   let pulse=if case=="gust"{14.}else if coil{5.}else{4.};
   let gust=pulse*smooth((t-10.)/15.)*(1.-smooth((t-60.)/10.))+2.*smooth((t-60.)/10.);
   let x=0.026*(0.09*t).cos();
   let y=0.012*(0.11*t).sin();
   let lift=if case=="collar"{0.038*(1.+(t*0.16).sin())}else{0.};
   let spheres=[[x-0.07*yaw.sin(),y+0.07*yaw.cos(),0.004,0.078],[x,0.070,-0.143,0.053],[0.,0.071,-0.344,0.123],[0.142,0.088,-0.298+lift,0.09],[-0.142,0.087,-0.298+lift,0.09],[0.,0.091,-0.215+lift*0.56,0.071]];
   json!({"origin":[x,y,0.0],"rotation":[0.0,0.0,(yaw*0.5).sin(),(yaw*0.5).cos()],"spheres":spheres,
       "wind":[gust*(t*0.115).cos(),gust*(t*0.115).sin()*0.25,1.15*(t*0.33).sin()]})
 }).collect();
    let mut packet = json!({"points":points,"frames":frames,"pre":24,"substeps":5,"margin":0.016});
    if coil {
        packet["roll"] = json!(0.072);
        packet["bend"] = json!(0.00000065);
    }
    serde_json::to_writer(BufWriter::new(std::io::stdout().lock()), &packet)?;
    Ok(())
}
