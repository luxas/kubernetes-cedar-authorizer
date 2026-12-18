//! Writes the schema of the case files that set `namespace_metadata: true`: the generated schema
//! (`localdev/mount/e2e.cedarschema`) with `"namespaceMetadata"?: meta::V1ObjectMeta` on every resource type that
//! has a namespace, as a schema written for the Namespace lookup declares it.

use std::path::Path;

fn main() {
    let generated =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../localdev/mount/e2e.cedarschema");
    println!("cargo:rerun-if-changed={}", generated.display());
    let text = std::fs::read_to_string(&generated).expect("the generated schema");
    let mut out = String::with_capacity(text.len() * 2);
    let mut entity = "";
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("  entity ") {
            entity = name.split([' ', ';']).next().unwrap_or_default();
        }
        out.push_str(line);
        out.push('\n');
        // The principal ServiceAccount has a namespace too; only resources get the metadata of theirs.
        if line == r#"    "namespace": k8s::Namespace,"# && entity != "ServiceAccount" {
            out.push_str("    \"namespaceMetadata\"?: meta::V1ObjectMeta,\n");
        }
    }
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("namespace-metadata.cedarschema");
    std::fs::write(dest, out).expect("the schema with namespaceMetadata");
}
