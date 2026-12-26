use std::path::PathBuf;
use std::process::Command;

fn main() {
    // On wasm32 the native build.rs SPIR-V path is not needed (the renderer
    // loads the shaders via wgpu's native GLSL frontend, and glslang is a
    // native binary). Skip it entirely.
    if std::env::var("TARGET").map(|t| t.contains("wasm32")).unwrap_or(false) {
        return;
    }
    // Compile the SEUS-derived GLSL shaders to SPIR-V using glslang.
    // This is the "reuse the shader" path: the same GLSL that ships in the
    // Minecraft shader pack is compiled here into SPIR-V for the Vulkan engine.
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let glslang = find_glslang();

    let shaders_dir = manifest_dir.join("shaders");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    for (name, entry, stage, out_name) in [
        ("post_process.vert", "main", "vert", "post_process_vert.spv"),
        ("post_process.fsh", "main", "frag", "post_process.spv"),
    ] {
        let glsl_path = shaders_dir.join(name);
        let spirv_path = out_dir.join(out_name);

        // -V = Vulkan semantics (required for gl_VertexIndex), -o = binary output.
        // No -O: naga's SPIR-V frontend is stricter than drivers and can reject
        // optimized output, so we keep the unoptimized form.
        let status = Command::new(&glslang)
            .args([
                "-e", entry,
                "-S", stage,
                "--target-env", "vulkan1.2",
                "-V",
                "-o", spirv_path.to_str().unwrap(),
                glsl_path.to_str().unwrap(),
            ])
            .output()
            .expect("failed to run glslang");

        if status.status.success() {
            let size = std::fs::metadata(&spirv_path).map(|m| m.len()).unwrap_or(0);
            println!("cargo:warning=Compiled {} -> SPIR-V ({} bytes)", name, size);
        } else {
            let stderr = String::from_utf8_lossy(&status.stderr);
            let stdout = String::from_utf8_lossy(&status.stdout);
            println!("cargo:warning=glslang failed for {}: {}{}", name, stdout, stderr);
        }
    }

    println!("cargo:rerun-if-changed=shaders/post_process.vert");
    println!("cargo:rerun-if-changed=shaders/post_process.fsh");
}

fn find_glslang() -> PathBuf {
    // Prefer the system-installed glslang from the temp download, else PATH.
    let candidates = [
        PathBuf::from(std::env::var("TEMP").unwrap_or_default()).join("glslang").join("bin").join("glslang.exe"),
        PathBuf::from("glslang"),
    ];
    candidates.into_iter().find(|p| p.exists()).unwrap_or_else(|| PathBuf::from("glslang"))
}