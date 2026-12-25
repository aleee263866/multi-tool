// Inserisce nell'exe icona, versione e manifest (aspetto moderno, schermi ad alta risoluzione).
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/multi-tool.ico");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
}
