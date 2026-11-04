//! Gives the Windows program its icon. Other systems take the icon from their packaging.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/shotcraft.ico");
    #[cfg(target_os = "windows")]
    {
        let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets this");
        let output = std::env::var("OUT_DIR").expect("cargo sets this");
        let icon = format!("{manifest}/packaging/windows/shotcraft.ico").replace('\\', "/");
        let resource = std::path::Path::new(&output).join("shotcraft.rc");
        std::fs::write(&resource, format!("1 ICON \"{icon}\"\n")).expect("write the icon resource");
        embed_resource::compile_for(&resource, ["shotcraft"], embed_resource::NONE)
            .manifest_required()
            .expect("compile the application icon");
    }
}
