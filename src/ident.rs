//! Chi è questo programma. La beta ha nome, cartella e finestra suoi: si usa accanto al Multi-Tool installato,
//! senza toccarne le impostazioni, e non si installa né si aggiorna.
use windows::core::{w, PCWSTR};

pub const BETA: bool = cfg!(feature = "beta");
pub const NAME: &str = if BETA { "Multi-Tool Beta" } else { "Multi-Tool" };
pub const TITLE: PCWSTR = if BETA { w!("Multi-Tool Beta") } else { w!("Multi-Tool") };
pub const WINDOW: PCWSTR = if BETA { w!("MultiToolBeta") } else { w!("MultiTool") };
pub const ONLY: PCWSTR = if BETA { w!("Local\\Multi-Tool-Beta-unica-istanza") } else { w!("Local\\Multi-Tool-unica-istanza") };

/// La beta usa i componenti già scaricati dal Multi-Tool vero, senza rifarli: sono collegamenti, non copie, quindi non
/// occupano spazio e toglierli da una parte non li toglie dall'altra.
pub fn borrow_parts() {
    if !BETA { return; }
    let mine = crate::job::tools_dir();
    let theirs = crate::win::local_data().with_file_name("Multi-Tool").join("componenti");
    if !mine.exists() && theirs.is_dir() { link(&theirs, &mine); }
}

fn link(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::fs::create_dir_all(to);
    for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        match e.file_type() {
            Ok(t) if t.is_dir() => if e.file_name() != "appunti" { link(&p, &q) },
            Ok(t) if t.is_file() => { let _ = std::fs::hard_link(&p, &q); }
            _ => {}
        }
    }
}
