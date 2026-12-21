//! Explicit console evaluations only; no automatic site scripts or native bindings.
use boa_engine::{Context, Source};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
pub const MAX_SCRIPT: usize = 4096;
pub fn evaluate(source: &str) -> Result<String, String> {
    if source.len() > MAX_SCRIPT {
        return Err("Expression too large.".into());
    }
    let mut context = Context::default();
    context
        .runtime_limits_mut()
        .set_loop_iteration_limit(10_000);
    context.runtime_limits_mut().set_recursion_limit(64);
    context.runtime_limits_mut().set_stack_size_limit(2048);
    let value = context
        .eval(Source::from_bytes(source))
        .map_err(|e| e.to_string())?;
    let string = value
        .to_string(&mut context)
        .map_err(|e| e.to_string())?
        .to_std_string_escaped();
    Ok(string.chars().take(512).collect())
}
pub fn worker() -> i32 {
    let mut s = String::new();
    if std::io::stdin()
        .take((MAX_SCRIPT + 1) as u64)
        .read_to_string(&mut s)
        .is_err()
    {
        return 1;
    }
    let result = evaluate(&s)
        .unwrap_or_else(|e| format!("Error: {}", e.chars().take(512).collect::<String>()));
    println!("{result}");
    0
}
pub fn isolated(source: &str) -> Result<String, String> {
    if source.len() > MAX_SCRIPT {
        return Err("Expression too large.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("--js-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let Some(mut input) = child.stdin.take() {
        if input.write_all(source.as_bytes()).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Console worker input failed.".into());
        }
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err("JavaScript worker failed.".into());
                }
                break;
            }
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
        if start.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("JavaScript evaluation timed out.".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut out = String::new();
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take(8192)
            .read_to_string(&mut out)
            .map_err(|e| e.to_string())?;
    }
    Ok(out.trim().to_owned())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn javascript_execution_and_limits() {
        assert_eq!(evaluate("[1,2,3].map(x=>x*2).join(',')").unwrap(), "2,4,6");
        assert!(evaluate("while(true){}").is_err());
        assert_eq!(
            evaluate("typeof fetch + ':' + typeof document").unwrap(),
            "undefined:undefined"
        );
    }
}
