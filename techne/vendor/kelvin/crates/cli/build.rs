fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../build/drop_pdb.rs");
    drop_the_pdb_of_debug_builds();
}

include!("../../build/drop_pdb.rs");
