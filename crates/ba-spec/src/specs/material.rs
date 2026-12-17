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
    let mut fields = json!({
        "name":{"type":"string","minLength":1,"maxLength":255,"description":"Exact material name, at most 255 UTF-8 bytes."},
        "object":{"type":"string","minLength":1,"description":"Mesh to assign and source of geometry masks."},
        "preset":{"type":"string","enum":["concrete","brick","asphalt","plaster","metal_brushed","metal_painted","metal_rusted","wood","fabric","stone","ceramic","wet_asphalt"]},
        "seed":{"type":"integer","minimum":0,"maximum":4294967295u32},
        "resolution":{"type":"integer","enum":[1024,2048,4096],"default":2048},
        "projection":{"type":"string","enum":["triplanar","uv"],"default":"triplanar"},
        "scale":{"type":"number","exclusiveMinimum":0,"description":"Metres per tile for triplanar."},
        "images":{"type":"object","additionalProperties":false,"properties":{
            "albedo":path,"roughness":path,"normal":path,"height":path,"metallic":path
        },"description":"Paths to sRGB albedo and Non-Color data maps."},
        "jointless":{"type":"boolean","description":"Omit joints on brick or ceramic."},
        "rotation":{"type":"number","enum":[-270,-180,-90,0,90,180,270],"description":"Rotate generated tile in degrees."},
        "pigment":rgb,"coat":unit,"color":rgb,"tint":rgb,"roughness":unit,"metallic":unit,
        "wear":unit,"grime":unit,"wetness":unit,"dust":unit,
        "layers":{"type":"array","maxItems":16,"items":layer}
    });
    let single = fields
        .as_object()
        .unwrap()
        .keys()
        .map(|key| (key.clone(), json!({})))
        .collect::<serde_json::Map<_, _>>();
    let item = json!({"type":"object","properties":fields,"required":["name"],"additionalProperties":false});
    fields["materials"] = json!({"type":"array","minItems":1,"maxItems":32,"items":item});
    fields["lint"] = json!({"type":"boolean","description":"Include scene.lint with materials enabled after a batch."});
    let result = json!({"type":"object","required":["name","images"],"properties":{"name":{"type":"string"},"images":{"type":"object","additionalProperties":{"type":"string"}}},"additionalProperties":false});
    CommandSpec {
        name: "material.build".into(),
        category: "material".into(),
        summary: "Texture a whole scene in one batch or build one packed Principled material.".into(),
        description: "await ba.material.build({materials:[{name:'Wall',preset:'brick',scale:2},{name:'Rail',preset:'metal_brushed',grime:0.3}],lint:true}). Exact names replace shared graphs in place; use distinct names and assignment targets. Set pigment to recolor a preset while preserving relief and tonal variation. Use jointless on modeled bricks or pottery. An explicit object assigns its active slot. In script.run: await ba.material.build({name:'Paint',object:'Pump',preset:'metal_painted',wear:0.6,grime:0.3}). Use linear RGB for color and tint. Triplanar projects in world metres without UVs; uv uses tangent-space OpenGL (+Y) normals. Wear and grime use curvature and AO on meshes with UVs, Cycles pointiness and noise otherwise. Explicit curvature, cavity and ao layers need non-overlapping UVs (invert ao for grime). Height is normalized object Z (invert for rising damp); normal_z selects upward faces. Layers are applied in order. Preview alternatives with render.contact_sheet variants.".into(),
        side_effects: "Changes material nodes, packs images and assigns the material when object is supplied.".into(),
        cost_hint: "GPU synthesis and geometry masks scale with resolution squared; use 1024 for look development.".into(),
        params_schema: json!({
            "type":"object","properties":fields,"additionalProperties":false,
            "oneOf":[
                {"required":["name"],"properties":single,"additionalProperties":false},
                {"required":["materials"],"properties":{"materials":{},"lint":{}},"additionalProperties":false}
            ]
        }),
        result_schema: json!({"type":"object","oneOf":[result,{
            "type":"object","properties":{"materials":{"type":"array","items":result},"lint":{"type":"object"}},
            "required":["materials"],"additionalProperties":false
        }]}),
        examples: vec![CommandExample {
            params: json!({"materials":[{"name":"Panel","preset":"wood"},{"name":"Trim","preset":"metal_brushed"}],"lint":true}),
            note: "Replace shared finishes and check the result.".into(),
        },CommandExample {
            params: json!({"name":"Masonry","object":"Wall","preset":"brick","scale":2.0}),
            note: "Project a two-metre brick tile across a wall.".into(),
        }],
        mutating: true,
        scene_write: SceneWrite::Always,
        returns_image: false,
        plane: CommandPlane::Scene,
    }
}
