mod emit;
mod ir;
mod official;
mod parser;
mod semantic;
#[cfg(test)]
mod tests;
mod update;

use std::{env, fs, process::ExitCode};
type Result<T> = std::result::Result<T, String>;

fn read(path: &str) -> Result<parser::Template> {
    if path == "-" {
        let json = std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?;
        return official::decode(&json);
    }
    let source = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    if path.ends_with(".json") {
        official::decode(&source).map_err(|e| format!("{path}: {e}"))
    } else {
        parser::parse(&source).map_err(|e| format!("{path}:{e}"))
    }
}

fn diagnostic(path: &str, error: String) -> String {
    if path == "-" {
        error
    } else {
        format!("{path}: {error}")
    }
}

fn compile(path: &str) -> Result<ir::Program> {
    ir::lower(read(path)?).map_err(|e| diagnostic(path, e))
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => {
            let counter = compile("Counter.marko")?.emit();
            let flow = compile("ControlFlow.marko")?.emit();
            for (output, js) in [("RustCounter.js", counter), ("RustControlFlow.js", flow)] {
                fs::write(output, js).map_err(|e| format!("{output}: {e}"))?;
                println!("generated {output}");
            }
        }
        [mode, path] if mode == "--ast" => println!("{:#?}", read(path)?),
        [mode, path] if mode == "--semantic" => {
            let plan = semantic::analyze(read(path)?).map_err(|e| diagnostic(path, e))?;
            print!("{plan}");
        }
        [mode, path] if mode == "--ir" => compile(path)?.explain(),
        [mode, path] if mode == "--plan" => print!("{}", compile(path)?.explain_plan()),
        [mode, path] if mode == "--js" => print!("{}", compile(path)?.emit()),
        [mode, path, runtime] if mode == "--js" => {
            print!("{}", compile(path)?.emit_with_runtime(runtime))
        }
        _ => {
            return Err(
                "usage: cargo run -- [--ast|--semantic|--ir|--plan|--js FILE.{marko,json} [JS_RUNTIME_PATH]]".into(),
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
