use std::process::Command;

/// Compile a GLSL fragment/vertex shader to SPIR-V using glslang.
/// This is how we reuse the SEUS Renewed shader pack GLSL in our Vulkan engine.
pub fn glsl_to_spirv(glsl_path: &str, entry: &str, stage: &str, glslang_path: &str) -> Result<Vec<u32>, String> {
    let output = Command::new(glslang_path)
        .args(["-e", entry, "-S", stage, "--target-env", "vulkan1.2", "-G", "-O", glsl_path])
        .output()
        .map_err(|e| format!("Failed to run glslang: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("glslang failed: {}", stderr));
    }

    // glslang outputs SPIR-V in text format by default; we need binary.
    // Use -H to output hex SPIR-V words
    let hex_output = Command::new(glslang_path)
        .args(["-e", entry, "-S", stage, "--target-env", "vulkan1.2", "-G", "-O", "-H", glsl_path])
        .output()
        .map_err(|e| format!("Failed to run glslang -H: {}", e))?;

    if !hex_output.status.success() {
        let stderr = String::from_utf8_lossy(&hex_output.stderr);
        return Err(format!("glslang -H failed: {}", stderr));
    }

    let hex_str = String::from_utf8_lossy(&hex_output.stdout);
    let words: Vec<u32> = hex_str
        .split_whitespace()
        .filter_map(|s| u32::from_str_radix(s, 16).ok())
        .collect();

    Ok(words)
}

/// Build a full SEUS-style post-processing pipeline from the extracted GLSL.
/// In a full implementation this would load each composite pass; here we provide
/// the pipeline builder that consumes the SPIR-V binaries.
pub struct ShaderModule {
    pub name: String,
    pub spirv: Vec<u32>,
}

pub fn load_shader_module(name: &str, glsl_path: &str, entry: &str, stage: &str, glslang_path: &str) -> Result<ShaderModule, String> {
    let spirv = glsl_to_spirv(glsl_path, entry, stage, glslang_path)?;
    Ok(ShaderModule { name: name.to_string(), spirv })
}
