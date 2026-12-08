//! Validates every `*.cedar` file in a directory against a Cedar schema, in strict mode.
//! Usage: kca-e2e-validate <schema.cedarschema> <policy-dir>
use cedar_policy::{PolicySet, Schema, ValidationMode, Validator};
use std::str::FromStr;
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: {} <schema.cedarschema> <policy-dir>", args[0]);
        return ExitCode::from(2);
    }
    let text = fs::read_to_string(&args[1]).expect("read schema");
    let (schema, warnings) = match Schema::from_cedarschema_str(&text) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("schema: {e:?}");
            return ExitCode::FAILURE;
        }
    };
    for w in warnings {
        eprintln!("schema warning: {w}");
    }
    let validator = Validator::new(schema);
    let mut files: Vec<_> = fs::read_dir(&args[2])
        .expect("read dir")
        .map(|e| e.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "cedar"))
        .collect();
    files.sort();
    let (mut ok, mut bad, mut policies) = (0, 0, 0);
    for f in &files {
        let set = match PolicySet::from_str(&fs::read_to_string(f).expect("read policy")) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{}: parse error: {e:?}", f.display());
                bad += 1;
                continue;
            }
        };
        policies += set.policies().count();
        let res = validator.validate(&set, ValidationMode::Strict);
        for w in res.validation_warnings() {
            eprintln!("{}: warning: {w}", f.display());
        }
        if res.validation_passed() {
            ok += 1;
        } else {
            bad += 1;
            for e in res.validation_errors() {
                eprintln!("{}: {e}", f.display());
            }
        }
    }
    println!("validated {} files ({policies} policies): {ok} ok, {bad} failed", ok + bad);
    if bad > 0 || ok == 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
