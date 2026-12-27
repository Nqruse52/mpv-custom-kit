use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookStage {
    Main,
    Prekernel,
    Other(String),
}

#[derive(Debug, Clone)]
pub struct ShaderPass {
    pub desc: String,
    pub hook: HookStage,
    pub binds: Vec<String>,
    pub save: Option<String>,
    pub width_expr: Option<String>,
    pub height_expr: Option<String>,
    pub components: u32,
    pub when_expr: Option<String>,
    pub glsl_source: String,
    pub bind_alias_main_to_hooked: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedShaderChain {
    pub main_passes: Vec<ShaderPass>,
    pub prekernel_passes: Vec<ShaderPass>,
}

pub fn parse_shader_list(shader_list: &str) -> Result<ParsedShaderChain, String> {
    let mut main_passes = Vec::new();
    let mut prekernel_passes = Vec::new();

    for raw_path in shader_list.split(';') {
        let trimmed = raw_path.trim().trim_matches('"');
        if trimmed.is_empty() {
            continue;
        }
        let path = Path::new(trimmed);
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read shader '{}': {}", trimmed, e))?;
        let passes = parse_single_shader_file(&content, trimmed)?;
        for pass in passes {
            match pass.hook {
                HookStage::Main => main_passes.push(pass),
                HookStage::Prekernel => prekernel_passes.push(pass),
                HookStage::Other(_) => {}
            }
        }
    }

    Ok(ParsedShaderChain {
        main_passes,
        prekernel_passes,
    })
}

fn parse_single_shader_file(content: &str, filename: &str) -> Result<Vec<ShaderPass>, String> {
    let mut raw_sections: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut cur_directives: Vec<String> = Vec::new();
    let mut cur_body: Vec<String> = Vec::new();
    let mut in_pass = false;

    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if let Some(dir) = trimmed.strip_prefix("//!") {
            let dir_trimmed = dir.trim();
            if in_pass && !cur_body.is_empty() {
                raw_sections.push((
                    std::mem::take(&mut cur_directives),
                    std::mem::take(&mut cur_body),
                ));
            }
            in_pass = true;
            cur_directives.push(dir_trimmed.to_string());
        } else if in_pass {
            cur_body.push(line.to_string());
        }
    }
    if in_pass && (!cur_directives.is_empty() || !cur_body.is_empty()) {
        raw_sections.push((cur_directives, cur_body));
    }

    let mut passes = Vec::with_capacity(raw_sections.len());
    for (idx, (dirs, body_lines)) in raw_sections.into_iter().enumerate() {
        let body = body_lines.join("\n");
        if body.trim().is_empty() {
            continue;
        }

        let mut desc = format!("{}#{}", filename, idx);
        let mut hook = HookStage::Main;
        let mut binds: Vec<String> = Vec::new();
        let mut save: Option<String> = None;
        let mut width_expr: Option<String> = None;
        let mut height_expr: Option<String> = None;
        let mut components: u32 = 4;
        let mut when_expr: Option<String> = None;

        for d in dirs {
            let mut parts = d.splitn(2, char::is_whitespace);
            let key = parts.next().unwrap_or("").trim();
            let val = parts.next().unwrap_or("").trim();
            match key {
                "DESC" => {
                    if !val.is_empty() {
                        desc = val.to_string();
                    }
                }
                "HOOK" => {
                    hook = match val {
                        "MAIN" | "NATIVE" => HookStage::Main,
                        "PREKERNEL" => HookStage::Prekernel,
                        other => HookStage::Other(other.to_string()),
                    };
                }
                "BIND" => {
                    if !val.is_empty() && !binds.iter().any(|b| b == val) {
                        binds.push(val.to_string());
                    }
                }
                "SAVE" => {
                    if !val.is_empty() {
                        save = Some(val.to_string());
                    }
                }
                "WIDTH" => {
                    if !val.is_empty() {
                        width_expr = Some(val.to_string());
                    }
                }
                "HEIGHT" => {
                    if !val.is_empty() {
                        height_expr = Some(val.to_string());
                    }
                }
                "COMPONENTS" => {
                    if let Ok(c) = val.parse::<u32>() {
                        components = c.clamp(1, 4);
                    }
                }
                "WHEN" => {
                    if !val.is_empty() {
                        when_expr = Some(val.to_string());
                    }
                }
                _ => {}
            }
        }

        if binds.is_empty() {
            binds.push("HOOKED".to_string());
        }

        let has_hooked = binds.iter().any(|b| b == "HOOKED");
        let has_main = binds.iter().any(|b| b == "MAIN");
        let bind_alias_main_to_hooked = has_hooked && !has_main;

        let glsl_source = build_glsl450_fragment(&binds, bind_alias_main_to_hooked, &body);

        passes.push(ShaderPass {
            desc,
            hook,
            binds,
            save,
            width_expr,
            height_expr,
            components,
            when_expr,
            glsl_source,
            bind_alias_main_to_hooked,
        });
    }

    Ok(passes)
}

fn build_glsl450_fragment(
    binds: &[String],
    alias_main_to_hooked: bool,
    body: &str,
) -> String {
    let mut out = String::with_capacity(body.len() + 2048);
    out.push_str("#version 450\n");
    out.push_str("layout(location = 0) in vec2 v_uv;\n");
    out.push_str("layout(location = 0) out vec4 f_color;\n");
    out.push_str("layout(set = 0, binding = 0) uniform sampler s_linear;\n");
    out.push_str("layout(set = 0, binding = 1) uniform TexParams {\n");
    out.push_str("    vec4 params[16];\n");
    out.push_str("} u_tex;\n");

    let mut hooked_idx: Option<usize> = None;
    for (i, name) in binds.iter().enumerate() {
        let binding = i + 2;
        if name == "HOOKED" {
            hooked_idx = Some(i);
        }
        out.push_str(&format!(
            "layout(set = 0, binding = {}) uniform texture2D t_tex_{};\n",
            binding, i
        ));
    }

    for (i, name) in binds.iter().enumerate() {
        emit_tex_helpers(&mut out, name, i);
    }
    if alias_main_to_hooked {
        if let Some(idx) = hooked_idx {
            emit_tex_helpers(&mut out, "MAIN", idx);
        }
    }

    out.push('\n');
    out.push_str(body);
    out.push_str("\n\nvoid main() {\n    f_color = hook();\n}\n");
    out
}

fn emit_tex_helpers(out: &mut String, name: &str, idx: usize) {
    out.push_str(&format!("#define {name}_pos v_uv\n"));
    out.push_str(&format!("#define {name}_size (u_tex.params[{idx}].xy)\n"));
    out.push_str(&format!("#define {name}_pt (u_tex.params[{idx}].zw)\n"));
    out.push_str(&format!(
        "vec4 {name}_tex(vec2 pos) {{ return texture(sampler2D(t_tex_{idx}, s_linear), pos); }}\n"
    ));
    out.push_str(&format!(
        "vec4 {name}_texOff(vec2 off) {{ return texture(sampler2D(t_tex_{idx}, s_linear), v_uv + off * u_tex.params[{idx}].zw); }}\n"
    ));
}

pub fn eval_rpn(expr: &str, sizes: &HashMap<String, (u32, u32)>) -> Result<f64, String> {
    let mut stack: Vec<f64> = Vec::with_capacity(16);

    for token in expr.split_whitespace() {
        match token {
            "+" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(a + b);
            }
            "-" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(a - b);
            }
            "*" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(a * b);
            }
            "/" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if b == 0.0 { 0.0 } else { a / b });
            }
            ">" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if a > b { 1.0 } else { 0.0 });
            }
            "<" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if a < b { 1.0 } else { 0.0 });
            }
            ">=" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if a >= b { 1.0 } else { 0.0 });
            }
            "<=" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if a <= b { 1.0 } else { 0.0 });
            }
            "=" | "==" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if (a - b).abs() < 1e-6 { 1.0 } else { 0.0 });
            }
            "!=" => {
                let (a, b) = pop2(&mut stack, expr)?;
                stack.push(if (a - b).abs() >= 1e-6 { 1.0 } else { 0.0 });
            }
            "!" => {
                let a = stack
                    .pop()
                    .ok_or_else(|| format!("RPN stack underflow in '{}'", expr))?;
                stack.push(if a == 0.0 { 1.0 } else { 0.0 });
            }
            "ceil" => {
                let a = stack
                    .pop()
                    .ok_or_else(|| format!("RPN stack underflow in '{}'", expr))?;
                stack.push(a.ceil());
            }
            "floor" => {
                let a = stack
                    .pop()
                    .ok_or_else(|| format!("RPN stack underflow in '{}'", expr))?;
                stack.push(a.floor());
            }
            _ => {
                if let Ok(num) = token.parse::<f64>() {
                    stack.push(num);
                } else if let Some((name, field)) = token.rsplit_once('.') {
                    let &(w, h) = sizes.get(name).ok_or_else(|| {
                        format!("Unknown texture '{}' in RPN '{}'", name, expr)
                    })?;
                    match field {
                        "w" | "width" => stack.push(w as f64),
                        "h" | "height" => stack.push(h as f64),
                        _ => {
                            return Err(format!(
                                "Unknown field '{}' in RPN '{}'",
                                token, expr
                            ));
                        }
                    }
                } else {
                    return Err(format!("Unknown token '{}' in RPN '{}'", token, expr));
                }
            }
        }
    }

    stack
        .pop()
        .ok_or_else(|| format!("Empty RPN expression '{}'", expr))
}

fn pop2(stack: &mut Vec<f64>, expr: &str) -> Result<(f64, f64), String> {
    let b = stack
        .pop()
        .ok_or_else(|| format!("RPN stack underflow in '{}'", expr))?;
    let a = stack
        .pop()
        .ok_or_else(|| format!("RPN stack underflow in '{}'", expr))?;
    Ok((a, b))
}
