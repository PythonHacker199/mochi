//! Translates `shaders/solid.hlsl` into the files that the program carries with it, so
//! that nothing has to be translated on somebody's PC.
//!
//! cargo run -p mochi-paint --example shaders

use std::path::Path;

use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::{HSTRING, PCSTR, s};

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob says how long it is, and lives as long as the slice.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn main() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let source = HSTRING::from(folder.join("solid.hlsl").as_os_str());
    let parts: [(&str, PCSTR, PCSTR); 3] = [
        ("corner", s!("corner"), s!("vs_4_1")),
        ("corner_lamp", s!("corner_lamp"), s!("vs_4_1")),
        ("paint", s!("paint"), s!("ps_4_1")),
    ];
    for (name, entry, target) in parts {
        let (mut code, mut errors) = (None, None);
        // SAFETY: strings are static or live; out pointers are to locals.
        let made = unsafe {
            D3DCompileFromFile(
                &source,
                None,
                None,
                entry,
                target,
                D3DCOMPILE_OPTIMIZATION_LEVEL3,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        if let Some(errors) = errors {
            println!("{}", String::from_utf8_lossy(bytes(&errors)));
        }
        made.expect("the shader is not right");
        let code = code.expect("there is code");
        std::fs::write(folder.join(format!("{name}.cso")), bytes(&code)).expect("can be written");
        println!("{name}: {} bytes", bytes(&code).len());
    }
}
