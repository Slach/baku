//! GPU-free regression cases: invalid atlases must be handled *before* bake.
use super::*;
use crate::{HandlerRegistry, SessionState, handlers::asset::Handles};
use ba_protocol::{BaConfig, ErrorCode};
use ba_spec::SpecRegistry;
use serde_json::{Value, json};

fn scene(test: impl FnOnce(&mut dyn FnMut(Value) -> Result<Value, CommandError>) + Send + 'static) {
    blender_sys::shared_engine(move |engine| {
        engine.file_reset(32, 32, 1, 24).unwrap();
        engine
            .op_call_json("MESH_OT_primitive_plane_add", "{}", None)
            .unwrap();
        let _handles = Handles::acquire().unwrap();
        let handlers = HandlerRegistry::new();
        let specs = SpecRegistry::load_all();
        let mut state = SessionState::new("material-images");
        let mut config = BaConfig::default();
        test(&mut |params| {
            handlers.dispatch(
                "material.build",
                &params,
                engine,
                &mut state,
                &mut config,
                &specs,
            )
        });
    });
}

#[test]
fn suffixed_packed_maps_are_reused_and_retired_without_touching_the_collision() {
    scene(|build| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("roughness.png");
        image::RgbImage::from_pixel(2, 2, image::Rgb([127; 3]))
            .save(&path)
            .unwrap();
        let hash = blake3::hash(&std::fs::read(&path).unwrap()).to_hex();
        let key = format!("BA_roughness_{}", &hash[..24]);
        let images = R::data().unwrap().ptr("images").unwrap();
        let unrelated = images
            .make("new", &[Arg::Str(&key), Arg::Num(4.), Arg::Num(4.)])
            .unwrap();
        let initial = images.len().unwrap();
        let params = json!({"name":"Paint","images":{"roughness":path}});
        let mut current = build(params.clone()).unwrap();
        assert_ne!(current["images"]["roughness"], key);
        for dirty in [false, true] {
            assert_eq!(build(params.clone()).unwrap(), current);
            assert_eq!(images.len().unwrap(), initial + 1);
            let name = current["images"]["roughness"].as_str().unwrap();
            let image = images.named(name).unwrap().unwrap();
            assert!(image.opt("packed_file").unwrap().is_some());
            if dirty {
                image.set_pixels(&mut [0.2; 16]).unwrap();
                assert!(image.boolean("is_dirty").unwrap());
            } else {
                image
                    .ptr("colorspace_settings")
                    .unwrap()
                    .set_str("name", "sRGB")
                    .unwrap();
            }
            let repaired = build(params.clone()).unwrap();
            assert!(images.named(name).unwrap().is_none());
            current = repaired;
        }
        assert_eq!(build(params).unwrap(), current);
        build(json!({"name":"Paint","color":[0.1,0.2,0.3]})).unwrap();
        assert_eq!(images.len().unwrap(), initial);
        assert_eq!(images.named(&key).unwrap().unwrap().0, unrelated.0);
        assert_eq!(unrelated.array("size").unwrap(), [4., 4.]);
    });
}

#[test]
fn unusable_uvs_only_disable_automatic_weathering() {
    scene(|build| {
        let plane = R::data()
            .unwrap()
            .ptr("objects")
            .unwrap()
            .named("Plane")
            .unwrap()
            .unwrap();
        let layer = plane
            .ptr("data")
            .unwrap()
            .ptr("uv_layers")
            .unwrap()
            .at(0)
            .unwrap();
        for scale in [0., 2.] {
            let uv = layer.ptr("uv").unwrap();
            for (i, point) in [[0., 0.], [scale, 0.], [scale, scale], [0., scale]]
                .iter()
                .enumerate()
            {
                uv.at(i)
                    .unwrap()
                    .write("vector", Arg::Array(point))
                    .unwrap();
            }
            rna::sync(false);
            let mut p = json!({"name":"Patina","object":"Plane","wear":0.4,"grime":0.5});
            assert_eq!(build(p.clone()).unwrap()["images"], json!({}));
            let nodes = plane
                .ptr("active_material")
                .unwrap()
                .ptr("node_tree")
                .unwrap()
                .ptr("nodes")
                .unwrap();
            assert!(nodes.named("BA Flakes").unwrap().is_some());
            for mask in ["ao", "curvature", "cavity"] {
                p["layers"] = json!([{"mask":mask,"strength":0.5,"roughness":0.1}]);
                assert_eq!(
                    build(p.clone()).unwrap_err().code,
                    ErrorCode::ValidationError
                );
            }
        }
    });
}

#[test]
fn atlas_allows_shared_edges_but_rejects_partial_overlap_and_partial_udim() {
    let tri = |a, b, c| Triangle {
        corners: [a, b, c].map(|uv| ba_bake_gpu::Corner {
            uv,
            ..Default::default()
        }),
        material: 0,
    };
    let a = tri([0., 0.], [1., 0.], [0., 1.]);
    let b = tri([0., 1.], [1., 1.], [1., 0.]);
    assert!(atlas_usable(&[a, b], 1024));
    for bad in [
        a,
        tri([0.1, 0.1], [0.1, 0.2], [0.2, 0.1]),
        tri([0.2, 0.7], [0.7, 0.2], [1., 1.]),
        tri([1., 1.], [2., 1.], [1., 0.]),
        tri([0., 1.], [0.5, 1.], [1., 1.]),
    ] {
        assert!(!atlas_usable(&[a, bad], 1024));
    }
}

#[test]
fn ao_mesh_uses_scene_metres_and_inverse_transpose_normals() {
    scene(|_| {
        let scene = R::context().unwrap().ptr("scene").unwrap();
        let units = scene.ptr("unit_settings").unwrap();
        units.set_str("system", "METRIC").unwrap();
        units.write("scale_length", Arg::Num(0.01)).unwrap();
        let plane = scene
            .ptr("objects")
            .unwrap()
            .named("Plane")
            .unwrap()
            .unwrap();
        plane.write("scale", Arg::Array(&[2., 1., 4.])).unwrap();
        plane.write("location", Arg::Array(&[1e6, 0., 0.])).unwrap();
        rna::sync(false);
        let mut mesh = [Triangle::default()];
        for corner in &mut mesh[0].corners {
            corner.position = [100.; 3];
            corner.normal = [1., 1., 0.];
        }
        transform_mesh(&mut mesh, world_basis("Plane").unwrap()).unwrap();
        let corner = mesh[0].corners[0];
        assert!(Vec3::from(corner.position).abs_diff_eq(Vec3::new(2., 1., 4.), 1e-5));
        assert!(Vec3::from(corner.normal).abs_diff_eq(Vec3::new(1., 2., 0.).normalize(), 1e-5));
    });
}

#[test]
fn cancel_staged_edit_preserves_existing_shader_and_node_mode() {
    use super::super::{Batch, resolve};
    scene(|build| {
        build(json!({"name":"Original","object":"Plane","roughness":0.25})).unwrap();
        let materials = R::data().unwrap().ptr("materials").unwrap();
        let mat = materials.named("Original").unwrap().unwrap();
        // Blender 5.3 accepts the deprecated setter but still reports true.
        // Capture the actual mode so this also covers a writable implementation.
        mat.set_bool("use_nodes", false).unwrap();
        let mode = mat.boolean("use_nodes").unwrap();
        let tree = mat.ptr("node_tree").unwrap();
        let nodes = tree.ptr("nodes").unwrap();
        let original = nodes.named("Material Output").unwrap().unwrap();
        let size = nodes.len().unwrap();
        let specs = [
            Spec::parse(&json!({"name":"Original","roughness":0.75})).unwrap(),
            Spec::parse(&json!({"name":"Temporary"})).unwrap(),
        ];
        let targets = specs
            .each_ref()
            .map(|spec| resolve(materials, spec).unwrap());
        let mut txn = Batch::default();
        txn.stage(
            materials,
            &specs,
            &targets,
            vec![BTreeMap::new(), BTreeMap::new()],
        )
        .unwrap();
        assert!(nodes.len().unwrap() > size);
        txn.rollback(materials);
        assert_eq!(mat.boolean("use_nodes").unwrap(), mode);
        assert_eq!(nodes.len().unwrap(), size);
        assert!(original.boolean("is_active_output").unwrap());
        assert_eq!(
            nodes
                .named("BA Roughness")
                .unwrap()
                .unwrap()
                .ptr("outputs")
                .unwrap()
                .at(0)
                .unwrap()
                .num("default_value")
                .unwrap(),
            0.25
        );
        assert!(materials.named("Temporary").unwrap().is_none());
    });
}
