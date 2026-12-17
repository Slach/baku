//! Portable Principled materials. The full schema lives in describe, off tools/list.
use crate::schema::{CommandExample, CommandPlane, CommandSpec, SceneWrite};
use serde_json::json;

pub fn build() -> CommandSpec {
    let unit = json!({"type":"number","minimum":0,"maximum":1});
    let rgb = json!({"type":"array","minItems":3,"maxItems":3,"items":unit});
    let path = json!({"type":"string","minLength":1,"description":"Image file path; under root in scripts."});
    let layer = json!({
        "type":"object","required":["mask","strength"],"additionalProperties":false,
        "properties":{
            "mask":{"type":"string","enum":["curvature","cavity","ao","height","normal_z"]},
            "strength":unit,"color":rgb,"roughness":unit,"metallic":unit,"coat":unit,
            "invert":{"type":"boolean"}
        }
    });
    CommandSpec {
        name: "material.build".into(),
        category: "material".into(),
        summary: "Build and assign a packed PBR material from a GPU preset, image maps or a solid color.".into(),
        description: "ba material build --name Wall --object Facade --preset brick --scale 2. In script.run: await ba.material.build({name:'Paint',object:'Pump',preset:'metal_painted',wear:0.6,grime:0.3}). Use linear RGB for color and tint. Triplanar projects in world metres without UVs; uv uses tangent-space OpenGL (+Y) normals. Wear and grime use curvature and AO on meshes with UVs, variation noise otherwise. Explicit curvature, cavity and ao layers need non-overlapping UVs (invert ao for grime). Height is normalized object Z (invert for rising damp); normal_z selects upward faces. Layers are applied in order. Preview alternatives with render.contact_sheet variants.".into(),
        side_effects: "Changes material nodes, packs images and assigns the material when object is supplied.".into(),
        cost_hint: "GPU synthesis and geometry masks scale with resolution squared; use 1024 for look development.".into(),
        params_schema: json!({
            "type":"object","required":["name"],"additionalProperties":false,
            "properties":{
                "name":{"type":"string","minLength":1,"description":"Material name."},
                "object":{"type":"string","minLength":1,"description":"Mesh to assign and source of geometry masks."},
                "preset":{"type":"string","enum":["concrete","brick","asphalt","plaster","metal_brushed","metal_painted","metal_rusted","wood","fabric","stone","ceramic","wet_asphalt"]},
                "seed":{"type":"integer","minimum":0,"maximum":4294967295u32},
                "resolution":{"type":"integer","enum":[1024,2048,4096],"default":1024},
                "projection":{"type":"string","enum":["triplanar","uv"],"default":"triplanar"},
                "scale":{"type":"number","exclusiveMinimum":0,"description":"Metres per tile for triplanar."},
                "images":{"type":"object","additionalProperties":false,"properties":{
                    "albedo":path,"roughness":path,"normal":path,"height":path,"metallic":path
                },"description":"Paths to sRGB albedo and Non-Color data maps."},
                "color":rgb,"tint":rgb,"roughness":unit,"metallic":unit,
                "wear":unit,"grime":unit,"wetness":unit,"dust":unit,
                "layers":{"type":"array","maxItems":16,"items":layer}
            }
        }),
        result_schema: json!({"type":"object","required":["name","images"],"properties":{"name":{"type":"string"},"images":{"type":"object","additionalProperties":{"type":"string"}}},"additionalProperties":false}),
        examples: vec![CommandExample {
            params: json!({"name":"Masonry","object":"Wall","preset":"brick","scale":2.0}),
            note: "Project a two-metre brick tile across a wall.".into(),
        }],
        mutating: true,
        scene_write: SceneWrite::Always,
        returns_image: false,
        plane: CommandPlane::Scene,
    }
}
