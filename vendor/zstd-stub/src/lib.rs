//! Identity stub of the `zstd` crate's `bulk` API for wasm32-unknown-unknown.
//! The real crate builds C code through zstd-sys (needs clang); on the web
//! the only caller (`soulshale-chunk`'s cold-chunk `Zstd` codec) falls back to
//! identity, so this provides the same `Compressor`/`Decompressor` surface
//! with identity (de)compression.

pub mod bulk {
    use std::io;

    #[derive(Debug, Default)]
    pub struct Compressor<'a> {
        _marker: std::marker::PhantomData<&'a ()>,
    }

    impl<'a> Compressor<'a> {
        pub fn new(_level: i32) -> Result<Self, io::Error> {
            Ok(Self::default())
        }

        /// Identity: returns the input unchanged.
        pub fn compress(&self, input: &[u8]) -> Result<Vec<u8>, io::Error> {
            Ok(input.to_vec())
        }
    }

    #[derive(Debug, Default)]
    pub struct Decompressor<'a> {
        _marker: std::marker::PhantomData<&'a ()>,
    }

    impl<'a> Decompressor<'a> {
        pub fn new() -> Result<Self, io::Error> {
            Ok(Self::default())
        }

        /// Identity: returns the input unchanged.
        pub fn decompress(&self, input: &[u8], _capacity: usize) -> Result<Vec<u8>, io::Error> {
            Ok(input.to_vec())
        }
    }
}
