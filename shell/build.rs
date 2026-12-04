fn main() {
    // include_dir! doesn't track the embedded files; rebuild when the frontend does.
    println!("cargo:rerun-if-changed=../dist");
}
