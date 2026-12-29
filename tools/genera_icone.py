"""Converte le icone SVG di Lucide in tabelle Rust (src/icons.rs). Uso: genera_icone.py <cartella svg>"""
import sys, pathlib
from fontTools.svgLib.path import SVGPath
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.basePen import decomposeQuadraticSegment
NAMES = """circle-play pipette arrow-left-right shrink file-stack lock-keyhole pin qr-code hard-drive scan-text
settings download x check copy folder-open plus trash-2 arrow-up arrow-down file image folder
clipboard-paste external-link rotate-ccw smartphone scissors house play eye eye-off undo-2 link key-round log-out save chevron-right film music arrow-left search triangle-alert pencil sliders-horizontal sun refresh-cw captions history moon power package-check pause rewind fast-forward arrow-left-to-line arrow-right-to-line""".split()
src = pathlib.Path(sys.argv[1]); out = ["// Generato da tools/genera_icone.py a partire dalle icone Lucide (licenza ISC).",
"pub enum P { M(f32, f32), L(f32, f32), C(f32, f32, f32, f32, f32, f32), Z }", "use P::*;", ""]
for n in NAMES:
    pen = RecordingPen(); SVGPath(str(src/f"{n}.svg")).draw(pen); ops=[]; cur=(0,0)
    f=lambda *a: ", ".join(f"{v:.2f}" for v in a)
    for op,a in pen.value:
        if op=="moveTo": ops.append(f"M({f(*a[0])})"); cur=a[0]
        elif op=="lineTo": ops.append(f"L({f(*a[0])})"); cur=a[0]
        elif op=="curveTo": ops.append(f"C({f(*a[0],*a[1],*a[2])})"); cur=a[2]
        elif op=="qCurveTo":
            for c,e in decomposeQuadraticSegment(a):
                c1=[cur[i]+2/3*(c[i]-cur[i]) for i in (0,1)]; c2=[e[i]+2/3*(c[i]-e[i]) for i in (0,1)]
                ops.append(f"C({f(*c1,*c2,*e)})"); cur=e
        elif op=="closePath": ops.append("Z")
    out.append(f"pub static {n.upper().replace('-','_')}: &[P] = &[{', '.join(ops)}];")
pathlib.Path(__file__).parent.parent.joinpath("src/icons.rs").write_text("\n".join(out)+"\n")
