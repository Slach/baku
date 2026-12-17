// All coordinates are periodic. UV is one turn in Q16; noise and blends use
// Q8. Only the hash uses wrapping multiplication. No transcendental functions,
// implicit derivatives, filtered textures, or backend-specific rounding.
struct Params {
    size: u32,
    seed: u32,
    preset: u32,
    period: u32,
    jointless: u32,
    turns: u32,
}
@group(0) @binding(0) var<uniform> cfg: Params;
@group(0) @binding(1) var<storage, read_write> albedo: array<array<u32, 3>>;
@group(0) @binding(2) var<storage, read_write> normal: array<array<u32, 3>>;
@group(0) @binding(3) var<storage, read_write> height: array<u32>;
@group(0) @binding(4) var<storage, read_write> roughness: array<u32>;
@group(0) @binding(5) var<storage, read_write> metallic: array<u32>;

fn hash(p: vec2u, salt: u32) -> u32 {
    var x = (p.x * 0x9e3779b9u) ^ (p.y * 0x85ebca6bu) ^ cfg.seed ^ salt;
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return x ^ (x >> 16u);
}

fn lerp(a: i32, b: i32, t: i32) -> i32 {
    return a + (((b - a) * t + 128) >> 8u);
}

fn tint(a: vec3i, b: vec3i, t: i32) -> vec3i {
    return a + (((b - a) * t + vec3i(128)) >> vec3u(8u));
}

// Signed value noise on a torus. Frequency is a power of two per axis.
fn noise(uv: vec2u, freq: vec2u, salt: u32) -> i32 {
    let q = uv * freq;
    let mask = freq - vec2u(1u);
    let p = (q >> vec2u(16u)) & mask;
    let n = (p + vec2u(1u)) & mask;
    let f = vec2i((q >> vec2u(8u)) & vec2u(255u));
    let w = (f * f * (vec2i(768) - 2 * f) + vec2i(32768)) >> vec2u(16u);
    let a = i32(hash(p, salt) >> 24u);
    let b = i32(hash(vec2u(n.x, p.y), salt) >> 24u);
    let c = i32(hash(vec2u(p.x, n.y), salt) >> 24u);
    let d = i32(hash(n, salt) >> 24u);
    return lerp(lerp(a, b, w.x), lerp(c, d, w.x), w.y) - 128;
}

fn mask8(v: i32) -> i32 { return clamp(v, 0, 256); }
fn wave(v: i32) -> i32 { return abs((v & 511) - 256); }

// Integer sqrt of a nonnegative input below 2^28.
fn root(v: i32) -> i32 {
    var r = 0;
    for (var bit = 8192; bit > 0; bit >>= 1u) {
        let next = r | bit;
        r = select(r, next, next * next <= v);
    }
    return r;
}

struct Surface {
    color: vec3i,
    height: i32,
    rough: i32,
    metal: i32,
}

// Cell-relative coordinates about a jittered feature. Fade to zero before
// the nearest cell boundary, so the feature can cross the texture seam.
fn feature(uv: vec2u, count: vec2u, salt: u32, density: u32) -> vec3i {
    let p = uv * count + vec2u(32768u);
    let h = hash((p >> vec2u(16u)) & (count - vec2u(1u)), salt);
    // Only a fraction of cells have a feature; its radius (z) and
    // centre (xy) vary independently. Radius + jitter never exceeds 512.
    let jitter = vec2i(vec2u(h, h >> 9u) & vec2u(511u)) - vec2i(256);
    let radius = select(0, 128 + i32((h >> 18u) & 127u), (h >> 25u) < density);
    let delta = vec2i((p & vec2u(65535u)) >> vec2u(6u)) - vec2i(512) + jitter;
    return vec3i(delta, radius);
}

// Periodic jittered Voronoi F2-F1. A small domain warp breaks the straight
// bisectors; wrapping the site ID (not the distance) keeps cracks continuous.
fn crack(uv: vec2u, warp: vec2i) -> i32 {
    let q = (vec2i(uv) + warp) & vec2i(65535);
    let cell = q >> vec2u(13u);
    let local = (q & vec2i(8191)) >> vec2u(3u);
    var first = 8388608;
    var second = first;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let offset = vec2i(i, j);
            let h = hash(vec2u((cell + offset) & vec2i(7)), 1399u);
            let site = vec2i(vec2u(h, h >> 12u) & vec2u(511u)) + vec2i(256);
            let delta = offset * 1024 + site - local;
            let dist = delta.x * delta.x + delta.y * delta.y;
            second = min(second, max(first, dist));
            first = min(first, dist);
        }
    }
    return mask8(256 - (root(second) - root(first)) * 15);
}

fn material(coord: vec2u) -> Surface {
    // Rotate the source, before deriving normals. Box projection keeps the
    // same orientation on all three axes and seam endpoints still coincide.
    var px = coord;
    if (cfg.turns & 1u) != 0u { px = vec2u(coord.y, (cfg.period - coord.x) % cfg.period); }
    if (cfg.turns & 2u) != 0u { px = (vec2u(cfg.period) - px) % cfg.period; }
    let uv = px * 65536u / cfg.period;
    let x = i32(uv.x);
    let y = i32(uv.y);
    let cloud = noise(uv, vec2u(4u), 713u);
    let mid = noise(uv, vec2u(32u), 1171u);
    let grit = noise(uv, vec2u(128u), 1777u);
    let sand = noise(uv, vec2u(512u), 3331u);
    let grain = i32(hash(px, 5711u) >> 24u) - 128;
    // Warp the large stain field with two independent finer bands.
    let warped = vec2u((vec2i(uv) + vec2i(mid * 23 + sand, grit * 7 - mid * 12)) & vec2i(65535));
    let bloom = noise(warped, vec2u(8u), 2011u);
    let tide = noise(warped, vec2u(2u, 4u), 9541u);
    let patina = cloud / 6 + bloom / 8 + mid / 8 + grit / 12;
    let fine = sand / 8 + grain / 14;
    var s: Surface;
    switch cfg.preset {
        case 0u: { // Concrete: exposed aggregate, pinholes and mottling
            let pit = mask8((-sand - grit / 3 - 66) * 10);
            let fleck = mask8((grit + sand / 3 - 70) * 9);
            let joint = mask8(256 - abs(((x + grit / 3) & 16383) - 8192) * 3);
            let stain = mask8((-cloud - mid / 4 - 35) * 5);
            let tone = patina + fine - pit / 4 + fleck / 8 - stain / 15 - joint / 11;
            s.color = vec3i(149, 145, 136) + vec3i(tone + tide / 9, tone, tone - tide / 8);
            s.height = 140 + patina + fine - pit / 3 + fleck / 11 - joint / 10;
            s.rough = 190 + fine + pit / 8 - fleck / 5 + bloom / 4;
        }
        case 1u: { // Running bond, bevels, crumbling edges and recessed mortar
            let row = y >> 12u;
            let bx = x + (row & 1) * 4096;
            let kiln = i32(hash(vec2u(u32(bx >> 13u) & 7u, u32(row)), 19u) >> 24u) - 128;
            let edge = min(4096 - abs((bx & 8191) - 4096), 2048 - abs((y & 4095) - 2048));
            let spall = mask8((-bloom - grit / 2 - sand / 2 - 60) * 6);
            let brick = select(mask8(edge - 175 + grit / 2 + sand / 2 - spall), 256, cfg.jointless != 0u);
            let fired = select(kiln, tide / 3, cfg.jointless != 0u);
            let clay = vec3i(141, 69, 43) + vec3i(fired / 3, fired / 5, fired / 8);
            let lime = mask8((tide + mid / 2 + sand / 2 - 60) * 4);
            let pores = mask8((-sand + grain / 2 - 80) * 9);
            let face = tint(clay, vec3i(181, 149, 110), lime / 2);
            let joint = vec3i(130, 123, 109) - vec3i(spall / 7 + abs(grit) / 6);
            s.color = tint(joint, face, brick) + vec3i(patina + fine - pores / 5);
            s.height = 55 + brick / 2 + fine + grit / 7 + (fired * brick) / 2048 - (pores + spall) * brick / 1792;
            s.rough = 225 - brick / 6 + fine + bloom / 4 + pores / 8;
        }
        case 2u, 11u: { // Bitumen with gravel. Water fills hollows first.
            let gravel = mask8((sand + grit / 2 + grain / 4 - 10) * 4);
            let tone = fine + gravel / 8 + grit / 11 + mid / 10 + bloom / 10;
            s.color = vec3i(48, 49, 51) + vec3i(tone + gravel / 30, tone, tone - gravel / 35);
            s.height = 99 + patina + fine + gravel / 4 + grain / 8;
            s.rough = 219 - gravel / 7 + fine;
            if cfg.preset == 11u {
                let pool = mask8(166 - cloud * 2 - tide * 2 - bloom * 2 - mid - grit / 2 - gravel / 3);
                let d = feature(uv, vec2u(8u), 987u, 39u);
                let r = root(d.x * d.x + d.y * d.y);
                let ripple = (wave(r * 7 + mid / 4) - 128) * mask8(d.z - r) / 4096;
                s.color = tint(s.color, vec3i(26, 32, 39) + vec3i(tone / 5 + ripple / 4), pool);
                s.height = lerp(s.height, 136 + ripple + bloom / 32, pool);
                s.rough = lerp(118 + fine - gravel / 6 + mid / 5, 16 + abs(ripple) + abs(bloom) / 11, pool);
            }
        }
        case 3u: { // Lime plaster with sweeping trowel marks
            let stroke = noise(uv, vec2u(8u, 64u), 915u);
            let ridge = mask8(255 - abs(stroke + cloud / 2 - 20) * 16);
            let split = crack(uv, vec2i(mid * 6 + grit * 2, stroke * 5 + sand)) * mask8(121 + bloom * 3 + tide) / 256;
            s.color = vec3i(212, 201, 181) + vec3i(patina + fine / 2 + ridge / 19 - split / 2);
            s.height = 128 + patina + fine + stroke / 5 + ridge / 9 - split / 5;
            s.rough = 206 + grain / 10 - ridge / 9 + stroke / 8;
        }
        case 4u: { // Abrasive striations with occasional deep scratches
            let line = noise(uv, vec2u(8u, 1024u), 35u);
            let brush = noise(uv, vec2u(4u, 256u), 13u);
            let cut = mask8((-line - 81) * 9);
            let tone = line / 4 + brush / 7 + grain / 20 - cut / 6;
            s.color = vec3i(194, 198, 202) + vec3i(tone);
            s.height = 140 + line / 6 + brush / 11 - cut / 6 + grain / 25;
            s.rough = 82 - tone / 2 + brush / 8 + cut / 9 + bloom / 4 + patina / 2;
            s.metal = 255;
        }
        case 5u: { // Chipped enamel revealing bright metal underneath
            let wear = tide / 2 + bloom + mid / 2 + grit / 2 + sand / 3;
            let chip = mask8((wear - 98) * 18);
            let rim = mask8(256 - abs(wear - 91) * 14);
            let streak = noise(uv, vec2u(128u, 8u), 1709u);
            let oxide = mask8(76 + streak * 2 + grit + cloud);
            let steel = tint(vec3i(165, 163, 151), vec3i(86, 42, 19), oxide);
            let paint = tint(vec3i(28, 79, 91), vec3i(114, 63, 31), rim / 2);
            s.color = tint(paint, steel, chip) + vec3i(patina / 2 + fine / 2 + streak / 15);
            s.height = 156 + fine / 2 + rim / 9 - chip / 4 + grit / 14;
            s.rough = 88 + mid / 7 + fine + chip / 5 + rim / 5 + streak / 6 + bloom / 5;
            s.metal = min(255, chip * (256 - oxide) / 256);
        }
        case 6u: { // Flaky oxide, dark pits and remaining steel
            let corrosion = cloud + bloom / 2 + mid + grit / 2 + sand / 3;
            let rust = mask8(221 + corrosion * 4);
            let pit = mask8((corrosion - 80) * 5);
            let oxide = tint(vec3i(152, 71, 29), vec3i(73, 37, 23), pit);
            s.color = tint(vec3i(119, 122, 120), oxide, rust) + vec3i(fine + grit / 5);
            s.height = 91 + rust / 4 - pit / 3 + grit / 6 + fine;
            s.rough = 85 + rust / 2 + fine;
            s.metal = 255 - min(255, rust);
        }
        case 7u: { // Growth rings bending around elliptical knots
            let d = feature(uv, vec2u(4u, 8u), 831u, 26u);
            let knot = mask8(d.z - root(d.x * d.x + d.y * d.y));
            let fiber = noise(uv, vec2u(8u, 512u), 373u);
            let figure = noise(uv, vec2u(2u, 16u), 112u);
            let sweep = noise(uv, vec2u(2u, 4u), 2333u);
            let phase = y / 4 + cloud * 3 + figure * 3 + sweep * 7 + mid / 3 + knot * 4;
            let rings = wave(phase + fiber / 6);
            let ray = mask8((fiber + grain / 3 - 63) * 6);
            let latewood = mask8((rings - 174) * 3);
            let stain = mask8(latewood / 3 + knot + 81 - cloud / 3 - figure / 2 + ray / 4 + wave(phase / 4) / 6);
            s.color = tint(vec3i(185, 127, 73), vec3i(59, 25, 12), stain)
                + vec3i(fiber / 6 + grain / 22);
            s.height = 158 - latewood / 9 - knot / 8 + fiber / 8 + grain / 27;
            s.rough = 114 - latewood / 10 + fiber / 5 + fine / 2 + ray / 6 + patina;
        }
        case 8u: { // Plain weave: alternating warp/weft, spun thread highlights
            let u = x + mid / 2 + grit / 4;
            let v = y + bloom + sand / 8;
            let warp = (((u >> 9u) ^ (v >> 9u)) & 1) == 0;
            let across = select(v, u, warp);
            let along = select(u, v, warp);
            let crown = 256 - wave(across);
            let twist = wave(across * 6 + along * 2 + grit / 2);
            let yarn = crown / 3 + twist / 10 + grain / 11 - wave(along) / 12;
            s.color = select(vec3i(133, 122, 103), vec3i(181, 166, 140), warp)
                + vec3i(yarn / 2 + patina + grit / 7);
            s.height = 62 + yarn + fine;
            s.rough = 226 - yarn / 3 + grain / 10;
        }
        case 9u: { // Folded mineral veins and quartz inclusions
            let strata = noise(warped, vec2u(4u, 16u), 1283u);
            let seam = abs(strata + cloud / 2 + mid / 4 + grit / 9 + sand / 16);
            let vein = mask8(256 - seam * 19) * mask8(160 + tide + bloom) / 256;
            let quartz = mask8(256 - abs(seam - 22) * 40);
            s.color = tint(vec3i(170, 167, 157), vec3i(64, 60, 56), vein)
                + vec3i(patina + fine / 2 + quartz / 5);
            s.height = 142 + fine / 2 + patina / 2 - vein / 9 + quartz / 15;
            s.rough = 129 + fine + vein / 6 - quartz / 6;
        }
        default: { // Glazed ceramic tiles with rounded shoulders and flecks
            let tile = i32(hash(uv >> vec2u(13u), 247u) >> 24u) - 128;
            let edge = 4096 - max(abs((x & 8191) - 4096), abs((y & 8191) - 4096));
            let glazed = cfg.jointless != 0u;
            let glaze = select(mask8((edge - 125 + grit / 5) * 2), 256, glazed);
            let fleck = mask8((-sand - grit / 3 - 91) * 10);
            let enamel = vec3i(173, 202, 193) + vec3i(select(tile / 6, 0, glazed) + patina / 2 - fleck / 3);
            s.color = tint(vec3i(118, 113, 106) + vec3i(fine), enamel, glaze);
            s.height = 53 + glaze / 3 + select(mask8(edge / 3) / 5, 50, glazed) + mid / 21 - fleck / 26;
            s.rough = lerp(194 + fine, 45 + mid / 10 + bloom / 8 + fleck / 5, glaze);
        }
    }
    s.height = clamp(s.height, 0, 255);
    return s;
}

fn rgb(c: vec3i) -> u32 {
    let b = vec3u(clamp(c, vec3i(0), vec3i(255)));
    return b.x | (b.y << 8u) | (b.z << 16u);
}

// A 16x12 output tile, with a one-texel periodic halo for centered differences.
// Pack groups of four adjacent pixels into PNG scanline order on the GPU.
// Each packed store has one owner, even for partial groups on the right.
var<workgroup> heights: array<i32, 252>;
var<workgroup> packed: array<vec3u, 252>;

fn pack_rgb(a: u32, b: u32, c: u32, d: u32) -> array<u32, 3> {
    return array<u32, 3>(a | (b << 24u), (b >> 8u) | (c << 16u), (c >> 16u) | (d << 8u));
}

fn pack_bytes(v: vec4u) -> u32 {
    let b = v & vec4u(255u);
    return b.x | (b.y << 8u) | (b.z << 16u) | (b.w << 24u);
}

@compute @workgroup_size(18, 14)
fn main(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_id) tid: vec3u,
        @builtin(local_invocation_index) lane: u32) {
    let pos = group.xy * vec2u(16u, 12u) + tid.xy;
    // Endpoints coincide. Wrap the halo over the unique samples, but write
    // both copies of the seam to distinct scanline positions.
    let px = (pos + vec2u(cfg.period - 1u)) % cfg.period;
    let s = material(px);
    heights[lane] = s.height;
    workgroupBarrier();
    let interior = all(tid.xy > vec2u(0u)) && all(tid.xy <= vec2u(16u, 12u));
    if interior {
        // PNG rows increase downward. In OpenGL tangent space +Y points up.
        let dx = heights[lane - 1u] - heights[lane + 1u];
        let dy = heights[lane + 18u] - heights[lane - 18u];
        let v = vec3i(dx, dy, 0) * i32(cfg.size) / 128 + vec3i(0, 0, 1024);
        let len = root(v.x * v.x + v.y * v.y + v.z * v.z);
        // Round (v / len + 1) * 127.5 to the nearest UNORM8 code.
        let n = rgb((v * 255 + vec3i(len * 256)) / (2 * len));
        let props = u32(s.height) | (u32(clamp(s.rough, 0, 255)) << 8u) | (u32(s.metal) << 16u);
        packed[lane] = vec3u(rgb(s.color), n, props);
    }
    workgroupBarrier();
    if !interior || (tid.x & 3u) != 1u || any(pos > vec2u(cfg.size)) {
        return;
    }
    let a = packed[lane];
    let b = packed[lane + 1u];
    let c = packed[lane + 2u];
    let d = packed[lane + 3u];
    let dst = pos - vec2u(1u);
    let idx = dst.y * ((cfg.size + 3u) >> 2u) + (dst.x >> 2u);
    albedo[idx] = pack_rgb(a.x, b.x, c.x, d.x);
    normal[idx] = pack_rgb(a.y, b.y, c.y, d.y);
    let props = vec4u(a.z, b.z, c.z, d.z);
    height[idx] = pack_bytes(props);
    roughness[idx] = pack_bytes(props >> vec4u(8u));
    metallic[idx] = pack_bytes(props >> vec4u(16u));
}
