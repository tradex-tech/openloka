fn main() {
    println!("cargo:rerun-if-env-changed=OPENLOKA_EMBEDDED_BRAND_JSON");
}
