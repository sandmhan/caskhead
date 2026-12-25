fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(feature = "owner-ui")]
    {
        println!("cargo::rerun-if-changed=frontend/owner");
        let result = std::process::Command::new("node")
            .arg("frontend/owner/build.mjs")
            .arg(std::env::var_os("OUT_DIR").unwrap())
            .status()
            .expect("owner-ui requires build-time Node 24");
        assert!(result.success(), "owner asset verification failed");
    }
}
