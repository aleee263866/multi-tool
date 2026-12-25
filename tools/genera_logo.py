"""Disegna l'icona del programma (assets/multi-tool.ico)."""
import cairocffi as c, io, math, pathlib
from PIL import Image
def draw(n):
    s=c.ImageSurface(c.FORMAT_ARGB32,n,n); x=c.Context(s); x.scale(n/64,n/64); x.translate(1,-3)
    def rr(a,b,w,h,r):
        x.new_sub_path(); x.arc(a+w-r,b+r,r,-math.pi/2,0); x.arc(a+w-r,b+h-r,r,0,math.pi/2); x.arc(a+r,b+h-r,r,math.pi/2,math.pi); x.arc(a+r,b+r,r,math.pi,1.5*math.pi); x.close_path()
    # lame che escono a ventaglio dal perno
    for ang,l,w,g in ((-78,34,8,.52),(-42,38,9,.66),(-8,36,9,.80)):
        x.save(); x.translate(17,45); x.rotate(math.radians(ang))
        x.move_to(0,-w/2); x.line_to(l-7,-w/2); x.curve_to(l-1,-w/2,l+1,0,l+2,w/2); x.line_to(0,w/2); x.close_path()
        x.set_source_rgb(g*.92,g*.93,g*.97); x.fill(); x.restore()
    # manico
    x.save(); x.translate(17,45); x.rotate(math.radians(24)); 
    rr(-11,-9,46,18,9); x.set_source_rgb(.83,.17,.19); x.fill()
    x.arc(0,0,3.6,0,7); x.set_source_rgb(1,.93,.92); x.fill(); x.restore()
    b=io.BytesIO(); s.write_to_png(b); return Image.open(b).convert("RGBA")
ims=[draw(n) for n in (256,64,48,40,32,24,20,16)]
p=pathlib.Path(__file__).parent.parent/"assets"
ims[0].save(p/"multi-tool.ico",sizes=[i.size for i in ims],append_images=ims[1:])
w=Image.new("RGB",(560,280),(28,27,30)); w.paste(ims[0],(10,10),ims[0]); w.paste(ims[4],(300,30),ims[4]); w.paste(ims[-1],(350,38),ims[-1])
w.paste((245,245,245),(280,140,560,280)); w.paste(ims[4],(300,170),ims[4]); w.paste(ims[-1],(350,178),ims[-1]); w.save("/tmp/logo.png")
