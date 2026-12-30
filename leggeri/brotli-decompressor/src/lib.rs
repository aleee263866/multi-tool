//! Al posto di `brotli-decompressor` per `lopdf`: la compressione Brotli nei PDF è nuova e quasi nessun programma
//! la scrive, e da sola peserebbe quasi 200 KB. Un pezzo compresso così dà un errore chiaro.
use std::io::{Error, ErrorKind, Read, Result};

pub struct Decompressor<R>(#[allow(dead_code)] R);
impl<R: Read> Decompressor<R> { pub fn new(r: R, _buffer: usize) -> Self { Decompressor(r) } }
impl<R: Read> Read for Decompressor<R> { fn read(&mut self, _: &mut [u8]) -> Result<usize> { Err(Error::new(ErrorKind::Unsupported, "Brotli")) } }
