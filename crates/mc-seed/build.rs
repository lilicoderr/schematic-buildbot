fn main() {
    let dir = "vendor/cubiomes";
    let mut build = cc::Build::new();
    build.include(dir).file("csrc/shim.c").warnings(false);
    for name in ["noise", "biomes", "layers", "biomenoise", "generator", "finders", "util"] {
        build.file(format!("{dir}/{name}.c"));
    }
    // cubiomes relies on wrapping signed overflow (see its makefile). MSVC wraps already.
    build.flag_if_supported("-fwrapv");
    // the biome noise is far too slow unoptimised, also in `cargo test`
    build.opt_level(2);
    build.compile("cubiomes_shim");
    if std::env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("unix") {
        println!("cargo:rustc-link-lib=m");
    }
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=vendor");
}
