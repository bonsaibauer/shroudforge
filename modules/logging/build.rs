fn main() {
    println!("cargo:rerun-if-env-changed=SHROUDFORGE_SENTRY_DSN");
    println!("cargo:rerun-if-env-changed=SHROUDFORGE_BUILD_NUMBER");
}
