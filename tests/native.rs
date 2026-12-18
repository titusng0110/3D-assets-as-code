//! Exercise the public runtime path without starting Blender or touching a file.
use static_assets::assets::{
    barrel, bicycle, hunters_hut, jedi_knight, saphira, siumai, woolly_mammoth,
};

#[test]
fn parallel_builds_are_independent() {
    let build = || {
        let asset = barrel::create(0).unwrap();
        let mesh = &asset.objects[0].data;
        assert!(!mesh.validate());
        assert_eq!(mesh.corner_normals.len(), mesh.loops.len());
        assert_eq!(mesh.detail.len(), mesh.vertices.len());
        (
            mesh.vertices.iter().map(|v| v.co).collect::<Vec<_>>(),
            mesh.loop_triangles
                .iter()
                .map(|t| t.vertices)
                .collect::<Vec<_>>(),
            mesh.materials.clone(),
            mesh.detail.clone(),
        )
    };
    let other = std::thread::spawn(build);
    assert_eq!(build(), other.join().unwrap());
}

#[test]
fn unused_levels_are_rejected() {
    for create in [
        barrel::create,
        bicycle::create,
        hunters_hut::create,
        jedi_knight::create,
        saphira::create,
        siumai::create,
        woolly_mammoth::create,
    ] {
        assert!(create(5).is_err());
    }
}

#[test]
fn skipping_ao_preserves_geometry_materials_and_wear() {
    use static_assets::BuildOptions;
    let full = barrel::create(0).unwrap();
    let fast = barrel::create(BuildOptions {
        lod: 0,
        bake_ao: false,
    })
    .unwrap();
    assert_eq!(full.objects.len(), fast.objects.len());
    let mut occluded = false;
    let mut worn = false;
    for (a, b) in full.objects.iter().zip(&fast.objects) {
        let (a, b) = (&a.data, &b.data);
        assert_eq!(a.materials, b.materials);
        assert!(
            a.vertices
                .iter()
                .map(|v| v.co)
                .eq(b.vertices.iter().map(|v| v.co))
        );
        assert!(
            a.loop_triangles
                .iter()
                .map(|t| t.vertices)
                .eq(b.loop_triangles.iter().map(|t| t.vertices))
        );
        assert_eq!(a.detail.len(), b.detail.len());
        for (before, after) in a.detail.iter().zip(&b.detail) {
            occluded |= before[0] < 255;
            worn |= after[1] > 0;
            assert_eq!(after, &[255, before[1], 0, 255]);
        }
    }
    assert!(occluded && worn);
    let mammoth = woolly_mammoth::create(BuildOptions {
        lod: 4,
        bake_ao: false,
    })
    .unwrap();
    assert!(mammoth.objects.iter().all(|o| o.data.detail.is_empty()));
}
