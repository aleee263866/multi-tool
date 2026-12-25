//! Trascinamento con risposta immediata: sappiamo cosa sta arrivando prima che venga lasciato.
use crate::win;
use std::path::PathBuf;
use windows::core::{implement, Ref};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::HDROP;

#[derive(Clone)]
pub enum Load { Files(Vec<PathBuf>), Link(String) }
pub enum Move { Enter(Load), Over, Leave, Drop }

#[implement(IDropTarget)]
struct Target { hwnd: HWND, tell: fn(HWND, Move, (i32, i32)) -> bool }

thread_local!(static OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Il trascinamento serve solo a finestra aperta: da nascosta non deve occupare memoria.
pub fn open(hwnd: HWND, tell: fn(HWND, Move, (i32, i32)) -> bool) {
    if OPEN.with(|o| o.replace(true)) { return; }
    let t: IDropTarget = Target { hwnd, tell }.into();
    unsafe {
        let _ = OleInitialize(None);
        let _ = RegisterDragDrop(hwnd, &t);
    }
}

pub fn close(hwnd: HWND) {
    if !OPEN.with(|o| o.replace(false)) { return; }
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        OleUninitialize();
    }
}

fn load(d: &IDataObject) -> Option<Load> {
    let get = |f: u16| unsafe { d.GetData(&FORMATETC { cfFormat: f, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }).ok() };
    unsafe {
        if let Some(mut m) = get(15) {
            let v = win::dropped(HDROP(m.u.hGlobal.0));
            ReleaseStgMedium(&mut m);
            if !v.is_empty() { return Some(Load::Files(v)); }
        }
        // Un link trascinato dal browser
        if let Some(mut m) = get(13) {
            let t = win::global_text(m.u.hGlobal);
            ReleaseStgMedium(&mut m);
            let t = t.unwrap_or_default().trim().to_string();
            if win::is_url(&t) { return Some(Load::Link(t)); }
        }
    }
    None
}

impl Target_Impl {
    fn at(&self, p: &POINTL) -> (i32, i32) {
        let mut q = POINT { x: p.x, y: p.y };
        unsafe { let _ = ScreenToClient(self.hwnd, &mut q); }
        (q.x, q.y)
    }
    unsafe fn answer(&self, ok: bool, e: *mut DROPEFFECT) { if let Some(e) = e.as_mut() { *e = if ok { *e & DROPEFFECT_COPY } else { DROPEFFECT_NONE }; } }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let l = d.as_ref().and_then(load);
        let ok = l.is_some_and(|l| (self.tell)(self.hwnd, Move::Enter(l), self.at(p)));
        unsafe { self.answer(ok, e) };
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let ok = (self.tell)(self.hwnd, Move::Over, self.at(p));
        unsafe { self.answer(ok, e) };
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> { (self.tell)(self.hwnd, Move::Leave, (-1, -1)); Ok(()) }
    fn Drop(&self, _: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let ok = (self.tell)(self.hwnd, Move::Drop, self.at(p));
        unsafe { self.answer(ok, e) };
        Ok(())
    }
}
