fn main() {
    println!("cargo:rerun-if-env-changed=NAGI_WIN_RES_OBJ");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Ok(obj) = std::env::var("NAGI_WIN_RES_OBJ") {
            if !obj.is_empty() {
                println!("cargo:rerun-if-changed={obj}");
                println!("cargo:rustc-link-arg={obj}");
            }
        }
    }
}
