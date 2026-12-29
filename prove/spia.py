# Solo per la prova: ridisegna anche quando si sarebbe saltato e conta se i pixel cambiano.
def sub(p, a, b):
    s = open(p, encoding='utf-8').read(); assert s.count(a) == 1, (p, a); open(p, 'w', encoding='utf-8', newline='').write(s.replace(a, b))
sub('src/ui.rs', "    pub fn mouse(&self) -> (f32, f32) { self.mouse }\n", "    pub fn mouse(&self) -> (f32, f32) { self.mouse }\n    pub fn pixels(&mut self) -> Vec<u32> { self.ready(); self.paint.copy() }\n")
sub('src/main.rs', "        let moved = MOVED.with(|c| c.take()) && with(", """        let raw = MOVED.with(|c| c.get());
        if raw && !with(|a| a.ui.busy || a.carry.is_some() || a.simba.is_some() || a.ui.mouse_changes()).unwrap_or(true) && IsWindowVisible(h).as_bool() {
            use std::io::Write;
            let before = with(|a| a.ui.pixels()).unwrap_or_default();
            draw(h, Input { mouse: with(|a| a.ui.mouse_at()), ..Default::default() });
            let (after, busy, at, page) = with(|a| (a.ui.pixels(), a.ui.busy, a.ui.mouse_at(), a.page)).unwrap();
            let n = before.iter().zip(&after).filter(|(x, y)| x != y).count();
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::var("MT_CHECK").unwrap_or_default()) { let _ = writeln!(f, "{n} {} {page} {:.0} {:.0}", busy as u8, at.0, at.1); }
        }
        let moved = MOVED.with(|c| c.take()) && with(""")
