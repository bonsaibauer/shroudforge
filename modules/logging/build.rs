fn main() {
    println!("cargo:rerun-if-env-changed=SHROUDFORGE_SENTRY_DSN");
}
