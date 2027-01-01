use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::{SystemTime, UNIX_EPOCH};

use tiedscript_native::compiler::{compile_source, compile_source_to_c};
use tiedscript_native::diagnostics::{Diagnostic, Severity};
use tiedscript_native::lexer::lex;
use tiedscript_native::modules::{compile_bundle, compile_bundle_to_c};
use tiedscript_native::parser::parse;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
tiedc - Standalone TiedScript native & JS compiler

Usage:
  tiedc build <file.tied> [--target native|js] [--emit-c] [-o <out>] [--deny-warnings]
  tiedc run   <file.tied> [--target native|js] [--deny-warnings] [-- <args>...]
  tiedc eval  <code> [--target native|js]
  tiedc fmt   <file.tied> [--check]
  tiedc check <file.tied> [--deny-warnings]
  tiedc --help
  tiedc --version
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Native,
    Js,
}

fn temp_path(prefix: &str, ext: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = process::id();
    env::temp_dir().join(format!("{prefix}_{pid}_{nanos}{ext}"))
}

fn collect_modules(entry_path: &Path) -> Result<(String, HashMap<String, String>, bool), String> {
    let entry_abs = fs::canonicalize(entry_path)
        .map_err(|e| format!("cannot read `{}`: {e}", entry_path.display()))?;
    let entry_dir = entry_abs.parent().unwrap_or_else(|| Path::new("."));
    let entry_key = entry_abs
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "main.tied".to_string());

    let entry_src = fs::read_to_string(&entry_abs)
        .map_err(|e| format!("cannot read `{}`: {e}", entry_path.display()))?;

    let mut modules = HashMap::new();
    modules.insert(entry_key.clone(), entry_src.clone());

    let mut queue = VecDeque::new();
    queue.push_back((entry_abs.clone(), entry_src));
    let mut visited = HashSet::new();
    let mut has_imports = false;

    while let Some((cur_abs, cur_text)) = queue.pop_front() {
        if !visited.insert(cur_abs.clone()) {
            continue;
        }
        let lexed = lex(&cur_text);
        let Ok(program) = parse(lexed.tokens) else {
            continue;
        };
        for imp in program.imports {
            has_imports = true;
            if imp.source.starts_with("std/")
                || (!imp.source.starts_with("./") && !imp.source.starts_with("../"))
            {
                continue;
            }
            let rel_spec = if imp.source.ends_with(".tied") {
                imp.source.clone()
            } else {
                format!("{}.tied", imp.source)
            };
            let target_abs = cur_abs
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(&rel_spec);
            if let Ok(canon) = fs::canonicalize(&target_abs) {
                let key = match canon.strip_prefix(entry_dir) {
                    Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                    Err(_) => relative_posix_path(entry_dir, &canon),
                };
                if !modules.contains_key(&key) {
                    if let Ok(text) = fs::read_to_string(&canon) {
                        modules.insert(key, text.clone());
                        queue.push_back((canon, text));
                    }
                }
            }
        }
    }

    Ok((entry_key, modules, has_imports))
}

fn relative_posix_path(from_dir: &Path, to: &Path) -> String {
    let from_parts: Vec<_> = from_dir.components().collect();
    let to_parts: Vec<_> = to.components().collect();
    let mut common = 0usize;
    while common < from_parts.len() && common < to_parts.len() && from_parts[common] == to_parts[common] {
        common += 1;
    }
    let mut rel_parts: Vec<String> = Vec::new();
    for _ in common..from_parts.len() {
        rel_parts.push("..".to_string());
    }
    for comp in &to_parts[common..] {
        rel_parts.push(comp.as_os_str().to_string_lossy().into_owned());
    }
    if rel_parts.is_empty() {
        ".".to_string()
    } else {
        rel_parts.join("/")
    }
}

fn format_diag(file: &str, source: &str, d: &Diagnostic) -> String {
    let sev = match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    let utf16: Vec<u16> = source.encode_utf16().collect();
    let mut line = 1usize;
    let mut col = 1usize;
    for &u in utf16.iter().take(d.span.start) {
        if u == b'\n' as u16 {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    let mut out = format!("{sev}[{}]: {}\n  --> {file}:{line}:{col}\n", d.code, d.message);
    if let Some(notes) = &d.notes {
        for n in notes {
            out.push_str(&format!("  = note: {n}\n"));
        }
    }
    out
}

fn compile_c_to_binary(c_code: &str, out_bin: &Path) -> Result<(), String> {
    let c_file = temp_path("tiedc_src", ".c");
    fs::write(&c_file, c_code).map_err(|e| format!("failed to write temp C file: {e}"))?;
    let cc = env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let status = Command::new(&cc)
        .arg("-O2")
        .arg("-std=c11")
        .arg(&c_file)
        .arg("-lm")
        .arg("-o")
        .arg(out_bin)
        .output();
    let _ = fs::remove_file(&c_file);
    match status {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(format!(
            "C compiler `{cc}` failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        )),
        Err(e) => Err(format!("failed to invoke C compiler `{cc}`: {e}")),
    }
}

fn default_out_path(input: &Path, target: Target, emit_c: bool) -> PathBuf {
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    if emit_c {
        parent.join(format!("{stem}.c"))
    } else if target == Target::Js {
        parent.join(format!("{stem}.js"))
    } else {
        parent.join(stem.as_ref())
    }
}

fn format_tied_source(source: &str) -> String {
    let normalized = source.replace("\r\n", "\n");
    let mut out = Vec::new();
    let mut indent: usize = 0;
    for raw in normalized.split('\n') {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if out.last().is_some_and(|l: &String| !l.is_empty()) {
                out.push(String::new());
            }
            continue;
        }
        let leading_closes = trimmed
            .chars()
            .take_while(|&c| c == '}' || c == ')' || c == ']')
            .count();
        let line_indent = indent.saturating_sub(leading_closes);
        out.push(format!("{}{}", "  ".repeat(line_indent), trimmed));

        let mut in_str = false;
        let mut prev_bs = false;
        let mut opens = 0usize;
        let mut closes = 0usize;
        let chars: Vec<char> = trimmed.chars().collect();
        let mut ci = 0;
        while ci < chars.len() {
            let c = chars[ci];
            if in_str {
                if prev_bs {
                    prev_bs = false;
                } else if c == '\\' {
                    prev_bs = true;
                } else if c == '"' {
                    in_str = false;
                }
                ci += 1;
                continue;
            }
            if c == '/' && ci + 1 < chars.len() && chars[ci + 1] == '/' {
                break;
            }
            if c == '"' {
                in_str = true;
            } else if c == '{' {
                opens += 1;
            } else if c == '}' {
                closes += 1;
            }
            ci += 1;
        }
        indent = indent.saturating_add(opens).saturating_sub(closes);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    if out.is_empty() {
        String::new()
    } else {
        format!("{}\n", out.join("\n"))
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print!("{HELP}");
        return;
    }
    let cmd = args[0].as_str();
    if cmd == "--help" || cmd == "-h" || cmd == "help" {
        print!("{HELP}");
        return;
    }
    if cmd == "--version" || cmd == "-V" {
        println!("tiedc {VERSION}");
        return;
    }
    if cmd == "guide" {
        std::process::exit(cmd_guide(&args[1..]));
    }
    if cmd == "fmt" {
        let mut check_only = false;
        let mut file_arg: Option<String> = None;
        for a in args.iter().skip(1) {
            if a == "--check" {
                check_only = true;
            } else if a.starts_with('-') {
                eprintln!("tiedc: unknown option `{a}`");
                process::exit(2);
            } else if file_arg.is_none() {
                file_arg = Some(a.clone());
            } else {
                eprintln!("tiedc: unexpected extra argument `{a}`");
                process::exit(2);
            }
        }
        let Some(file_str) = file_arg else {
            eprintln!("tiedc: `fmt` requires an input file");
            process::exit(2);
        };
        let raw = fs::read_to_string(&file_str).unwrap_or_else(|e| {
            eprintln!("tiedc: cannot read `{file_str}`: {e}");
            process::exit(1);
        });
        let normalized = raw.replace("\r\n", "\n");
        let formatted = format_tied_source(&normalized);
        if check_only {
            if formatted != normalized {
                eprintln!("tiedc: {file_str} is not formatted");
                process::exit(1);
            }
            return;
        }
        if formatted != raw {
            if let Err(e) = fs::write(&file_str, formatted) {
                eprintln!("tiedc: cannot write `{file_str}`: {e}");
                process::exit(1);
            }
        }
        return;
    }
    if cmd == "eval" {
        let mut eval_target = Target::Native;
        let mut snippet: Option<String> = None;
        let mut i = 1;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--target" {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("tiedc: `--target` requires `native` or `js`");
                    process::exit(2);
                };
                eval_target = match v.as_str() {
                    "native" => Target::Native,
                    "js" => Target::Js,
                    other => {
                        eprintln!("tiedc: unknown target `{other}` (expected `native` or `js`)");
                        process::exit(2);
                    }
                };
            } else if a.starts_with('-') {
                eprintln!("tiedc: unknown option `{a}`");
                process::exit(2);
            } else if snippet.is_none() {
                snippet = Some(a.to_string());
            } else {
                eprintln!("tiedc: unexpected extra argument `{a}`");
                process::exit(2);
            }
            i += 1;
        }
        let Some(code) = snippet else {
            eprintln!("tiedc: `eval` requires a code snippet");
            process::exit(2);
        };
        let wrapped = if code.contains("function main(") {
            code
        } else {
            format!("function main(): void {{\n{code}\n}}\n")
        };
        let tmp = temp_path("tiedc_eval", ".tied");
        if let Err(e) = fs::write(&tmp, wrapped) {
            eprintln!("tiedc: cannot write temp file: {e}");
            process::exit(1);
        }
        let self_exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("tiedc"));
        let status = Command::new(self_exe)
            .arg("run")
            .arg(&tmp)
            .arg("--target")
            .arg(if eval_target == Target::Native { "native" } else { "js" })
            .status();
        let _ = fs::remove_file(&tmp);
        match status {
            Ok(s) => process::exit(s.code().unwrap_or(1)),
            Err(e) => {
                eprintln!("tiedc: eval failed: {e}");
                process::exit(1);
            }
        }
    }
    if !matches!(cmd, "build" | "run" | "check") {
        eprintln!("tiedc: unknown command `{cmd}`");
        process::exit(2);
    }

    let mut target = Target::Native;
    let mut emit_c = false;
    let mut deny_warnings = false;
    let mut output_arg: Option<String> = None;
    let mut file_arg: Option<String> = None;
    let mut prog_args: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if cmd == "run" && a == "--" {
            prog_args = args[i + 1..].to_vec();
            break;
        }
        match a {
            "--deny-warnings" => deny_warnings = true,
            "--emit-c" => emit_c = true,
            "--target" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("tiedc: `--target` requires `native` or `js`");
                    process::exit(2);
                };
                target = match val.as_str() {
                    "native" => Target::Native,
                    "js" => Target::Js,
                    other => {
                        eprintln!("tiedc: unknown target `{other}` (expected `native` or `js`)");
                        process::exit(2);
                    }
                };
            }
            "-o" | "--output" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!("tiedc: `{a}` requires an output path");
                    process::exit(2);
                };
                output_arg = Some(val.clone());
            }
            _ if a.starts_with('-') => {
                eprintln!("tiedc: unknown option `{a}`");
                process::exit(2);
            }
            _ => {
                if file_arg.is_none() {
                    file_arg = Some(a.to_string());
                } else {
                    eprintln!("tiedc: unexpected extra argument `{a}`");
                    process::exit(2);
                }
            }
        }
        i += 1;
    }

    let Some(file_str) = file_arg else {
        eprintln!("tiedc: `{cmd}` requires an input file");
        process::exit(2);
    };
    let input_path = PathBuf::from(&file_str);
    let (entry_key, modules, has_imports) = match collect_modules(&input_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("tiedc: {e}");
            process::exit(1);
        }
    };

    let code_opt: Option<String> = if has_imports {
        let res = if target == Target::Native && cmd != "check" {
            compile_bundle_to_c(&entry_key, &modules, deny_warnings)
        } else {
            compile_bundle(&entry_key, &modules, deny_warnings)
        };
        for d in &res.diagnostics {
            let src = modules.get(&d.file).map(|s| s.as_str()).unwrap_or("");
            eprint!("{}", format_diag(&d.file, src, &d.diagnostic));
        }
        res.code
    } else {
        let src = &modules[&entry_key];
        let res = if target == Target::Native && cmd != "check" {
            compile_source_to_c(src, deny_warnings)
        } else {
            compile_source(src, deny_warnings)
        };
        for d in &res.diagnostics {
            eprint!("{}", format_diag(&file_str, src, d));
        }
        res.code
    };

    let Some(generated) = code_opt else {
        process::exit(1);
    };

    if cmd == "check" {
        return;
    }

    if cmd == "build" {
        if target == Target::Js || emit_c {
            let out_path = output_arg
                .map(PathBuf::from)
                .unwrap_or_else(|| default_out_path(&input_path, target, emit_c));
            if out_path.to_str() == Some("-") {
                print!("{generated}");
            } else if let Err(e) = fs::write(&out_path, generated) {
                eprintln!("tiedc: cannot write `{}`: {e}", out_path.display());
                process::exit(1);
            }
            return;
        }
        let out_bin = output_arg
            .map(PathBuf::from)
            .unwrap_or_else(|| default_out_path(&input_path, Target::Native, false));
        if let Err(e) = compile_c_to_binary(&generated, &out_bin) {
            eprintln!("tiedc: {e}");
            process::exit(1);
        }
        return;
    }

    // cmd == "run"
    if target == Target::Js {
        let js_file = temp_path("tiedc_run", ".js");
        let _ = fs::write(&js_file, generated);
        let status = Command::new("node").arg(&js_file).args(&prog_args).status();
        let _ = fs::remove_file(&js_file);
        match status {
            Ok(s) => process::exit(s.code().unwrap_or(1)),
            Err(e) => {
                eprintln!("tiedc: failed to run node: {e}");
                process::exit(1);
            }
        }
    } else {
        let bin_file = temp_path("tiedc_run", "");
        if let Err(e) = compile_c_to_binary(&generated, &bin_file) {
            eprintln!("tiedc: {e}");
            process::exit(1);
        }
        let status = Command::new(&bin_file).args(&prog_args).status();
        let _ = fs::remove_file(&bin_file);
        match status {
            Ok(s) => process::exit(s.code().unwrap_or(1)),
            Err(e) => {
                eprintln!("tiedc: failed to run native binary: {e}");
                process::exit(1);
            }
        }
    }
}

fn cmd_guide(args: &[String]) -> i32 {
    let topic = args.first().map(|s| s.as_str()).unwrap_or("overview");
    let text = match topic {
        "syntax" => "TiedScript Syntax:\n- JS-shaped functions, const/let, if/else, for/for..of, match\n- Error propagation: expr? (Result/Option), fallback: expr ?? default\n- Pipe chaining: xs |> filter(...) |> map(...) |> sum\n",
        "numerics" => "TiedScript Numerics (E0243):\n- Types: number (f64), i32, i64, u32, u64\n- No implicit mixing; convert via i32(x), i64(x), u32(x), u64(x), f64(x)\n- Checked overflow and integer division-by-zero panic on both JS & C11\n",
        "ownership" => "TiedScript Ownership (E0250):\n- Deep const + sound readonly (E0242)\n- Explicit move: f(move x); use-after-move rejected with E0250\n- LIFO cleanup: defer { ... } runs on block exit, return, and `?`\n",
        "effects" => "TiedScript Typed Effects (E0260, W0306):\n- Declare capabilities: function load(): string needs { Fs } { ... }\n- Calling an effectful function without declaring its effect fails with E0260\n",
        "refinements" => "TiedScript Refinement Types (E0270, E0271):\n- Constrain domains: type Port = i32 where self >= 1 && self <= 65535;\n- Out-of-range literals rejected at compile time (E0270)\n- Unvalidated raw values rejected without check (E0271)\n",
        _ => "TiedScript Offline Guide — Topics: syntax, numerics, ownership, effects, refinements\nRun: tiedc guide <topic>\n",
    };
    print!("{text}");
    0
}
