fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=cuty.rc");
        println!("cargo:rerun-if-changed=../../assets/cuty.ico");
        let _ = embed_resource::compile("cuty.rc", embed_resource::NONE);
    }
}
