fn drop_the_pdb_of_debug_builds() {
    println!("cargo:rerun-if-env-changed=KELVIN_PDB");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if msvc && std::env::var("PROFILE").as_deref() == Ok("debug") && std::env::var_os("KELVIN_PDB").is_none() {
        println!("cargo:rustc-link-arg=/DEBUG:NONE");
    }
}
