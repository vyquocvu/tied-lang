use crate::ast::{Decl, Program};
use crate::compiler::{compile_source, CompileOutput};
use crate::lexer::lex;
use crate::parser::parse_recovering;
use std::collections::HashMap;

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleFingerprints {
    pub interface_hash: u64,
    pub body_hash: u64,
}

/// Computes separate `interface_hash` (signatures, types, refinements, enums,
/// `needs` clauses) and `body_hash` (function bodies) so callers do not need to
/// be re-checked when only a function body changes.
pub fn compute_fingerprints(program: &Program) -> ModuleFingerprints {
    let mut iface_buf = String::new();
    let mut body_buf = String::new();
    for decl in &program.decls {
        match decl {
            Decl::Function(f) => {
                iface_buf.push_str(&format!(
                    "fn:{}:{}:{:?}:{:?}:{:?};",
                    f.exported, f.is_async, f.name, f.params, f.return_type
                ));
                iface_buf.push_str(&format!("needs:{:?};", f.needs));
                body_buf.push_str(&format!("body:{}:{:?};", f.name, f.body));
            }
            Decl::Extern(e) => {
                iface_buf.push_str(&format!(
                    "ext:{}:{}:{:?}:{:?};",
                    e.exported, e.name, e.params, e.return_type
                ));
            }
            Decl::TypeAlias(t) => {
                iface_buf.push_str(&format!("type:{}:{}:{:?};", t.exported, t.name, t.fields));
            }
            Decl::Refinement(r) => {
                iface_buf.push_str(&format!(
                    "ref:{}:{}:{:?}:{:?};",
                    r.exported, r.name, r.base_type, r.predicate
                ));
            }
            Decl::Enum(e) => {
                iface_buf.push_str(&format!("enum:{}:{}:{:?};", e.exported, e.name, e.variants));
            }
        }
    }
    ModuleFingerprints {
        interface_hash: fnv1a_64(iface_buf.as_bytes()),
        body_hash: fnv1a_64(body_buf.as_bytes()),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CacheStatus {
    Fresh,
    BodyOnlyChanged,
    InterfaceChanged,
    CacheHit,
}

#[derive(Default)]
pub struct IncrementalEngine {
    entries: HashMap<String, (ModuleFingerprints, bool)>,
}

impl IncrementalEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check_incremental(&mut self, file: &str, source: &str) -> (CacheStatus, CompileOutput) {
        let lexed = lex(source);
        let (program, _) = parse_recovering(lexed.tokens);
        let fp = compute_fingerprints(&program);

        let status = match self.entries.get(file) {
            None => CacheStatus::Fresh,
            Some((prev, _)) if *prev == fp => CacheStatus::CacheHit,
            Some((prev, _)) if prev.interface_hash == fp.interface_hash => {
                CacheStatus::BodyOnlyChanged
            }
            Some(_) => CacheStatus::InterfaceChanged,
        };

        let output = compile_source(source, false);
        let ok = output.diagnostics.is_empty();
        self.entries.insert(file.to_string(), (fp, ok));
        (status, output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_body_only_changes_from_interface_changes() {
        let mut engine = IncrementalEngine::new();
        let v1 = "function add(a: number, b: number): number { return a + b; }\nfunction main(): void { console.log(add(1, 2)); }";
        let v2 = "function add(a: number, b: number): number { return b + a; }\nfunction main(): void { console.log(add(1, 2)); }";
        let v3 = "function add(a: i32, b: i32): i32 { return a + b; }\nfunction main(): void { console.log(add(1, 2)); }";

        let (s1, _) = engine.check_incremental("a.tied", v1);
        assert_eq!(s1, CacheStatus::Fresh);

        let (s1_hit, _) = engine.check_incremental("a.tied", v1);
        assert_eq!(s1_hit, CacheStatus::CacheHit);

        let (s2, _) = engine.check_incremental("a.tied", v2);
        assert_eq!(s2, CacheStatus::BodyOnlyChanged);

        let (s3, _) = engine.check_incremental("a.tied", v3);
        assert_eq!(s3, CacheStatus::InterfaceChanged);
    }
}
