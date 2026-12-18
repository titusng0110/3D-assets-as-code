//! Exercise the public runtime path without starting Blender or touching a file.
use static_assets::assets::{barrel, hunters_hut, jedi_knight, saphira, siumai, woolly_mammoth};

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
        hunters_hut::create,
        jedi_knight::create,
        saphira::create,
        siumai::create,
        woolly_mammoth::create,
    ] {
        assert!(create(5).is_err());
    }
}
