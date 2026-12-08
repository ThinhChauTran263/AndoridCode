use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let proto_dir = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .join("proto");
    let proto_file = proto_dir.join("androidcode.proto");

    println!("cargo:rerun-if-changed={}", proto_file.display());

    let protoc_path = protoc_bin_vendored::protoc_bin_path()?;
    std::env::set_var("PROTOC", protoc_path);

    let mut config = prost_build::Config::new();
    config.compile_protos(&[proto_file], &[proto_dir])?;
    Ok(())
}
