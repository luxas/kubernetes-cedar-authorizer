//! The solver process: cvc5, spawned per request that is decided from its selectors.

use crate::check::{SolverFactory, SolverFactoryError};
use cedar_policy_symcc::{
    err::SolverError,
    solver::{Decision, DecisionWithModel, Solver},
    SmtLibScript,
};
use std::{path::Path, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter},
    process::{Child, ChildStdin, ChildStdout, Command},
};

/// Implements `Solver` by launching an SMT solver in a new process and
/// communicating with it
///
/// Note: This is a modified copy of the original struct in cedar-policy-symcc.
/// Filename: cedar/cedar-policy-symcc/src/symcc/solver.rs
/// The code is Apache-2.0 licensed by the Cedar contributors.
///
/// This LocalSolver is slightly modified to drop the solver process when the
/// LocalSolver is dropped. I'm not sure if that happens with the original
/// LocalSolver. In any case, once it is made sure that the Cedar upstream
/// LocalSolver kills the solver process when it is dropped, we can remove this.
#[derive(Debug)]
pub struct LocalSolver {
    solver_stdin: BufWriter<ChildStdin>,
    solver_stdout: BufReader<ChildStdout>,
    child: Child,
}

impl LocalSolver {
    fn new<'a>(
        path: impl AsRef<Path>,
        args: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, SolverError> {
        let mut child = Command::new(path.as_ref())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        tracing::debug!("Spawned solver instance with PID: {:?}", child.id());
        let (stdin, stdout) = match (child.stdin.take(), child.stdout.take()) {
            (Some(stdin), Some(stdout)) => (stdin, stdout),
            _ => {
                return Err(SolverError::Solver(
                    "Failed to fetch IO pipes for solver process".into(),
                ))
            }
        };
        Ok(Self {
            solver_stdin: BufWriter::new(stdin),
            solver_stdout: BufReader::new(stdout),
            child,
        })
    }

    pub fn cvc5() -> Result<Self, SolverError> {
        Self::new(
            std::env::var("CVC5").unwrap_or_else(|_| "cvc5".into()),
            ["--lang", "smt", "--tlimit=60000"], // limit of 60000ms = 1 min of wall time for local solves, for now
        )
    }
}

impl Solver for LocalSolver {
    fn smtlib_input(&mut self) -> &mut (dyn tokio::io::AsyncWrite + Unpin + Send) {
        &mut self.solver_stdin
    }

    async fn check_sat(&mut self) -> Result<Decision, SolverError> {
        self.smtlib_input().check_sat().await?;
        self.solver_stdin.flush().await?;
        let mut output = String::new();
        self.solver_stdout.read_line(&mut output).await?;
        match output.as_str() {
            "sat\n" => Ok(Decision::Sat),
            "unsat\n" => Ok(Decision::Unsat),
            "unknown\n" => Ok(Decision::Unknown),
            s => match s
                .strip_prefix("(error \"")
                .and_then(|s| s.strip_suffix("\")\n"))
            {
                Some(e) => Err(SolverError::Solver(e.to_string())),
                _ => Err(SolverError::UnrecognizedSolverOutput(output)),
            },
        }
    }

    async fn enable_models(&mut self) -> Result<(), SolverError> {
        self.smtlib_input()
            .set_option("produce-models", "true")
            .await
            .map_err(Into::into)
    }

    async fn check_sat_with_model(&mut self) -> Result<DecisionWithModel, SolverError> {
        match self.check_sat().await? {
            Decision::Sat => {
                self.smtlib_input().get_model().await?;
                self.solver_stdin.flush().await?;
                let mut output = String::new();

                // We assume that the output is one of the following forms:
                // 1. "(\n<the actual model>\n)\n"
                // 2. "(error ...)\n"

                // Read the first line
                self.solver_stdout.read_line(&mut output).await?;
                match output.as_str() {
                    "(\n" => {
                        // Read until a line ")\n"
                        loop {
                            let len: usize = self.solver_stdout.read_line(&mut output).await?;
                            if &output[output.len() - len..] == ")\n" {
                                break;
                            }
                        }
                        Ok(DecisionWithModel::Sat { model: output })
                    }
                    s => match s
                        .strip_prefix("(error \"")
                        .and_then(|s| s.strip_suffix("\")\n"))
                    {
                        Some(e) => Err(SolverError::Solver(e.to_string())),
                        _ => Err(SolverError::UnrecognizedSolverOutput(output)),
                    },
                }
            }
            Decision::Unsat => Ok(DecisionWithModel::Unsat),
            Decision::Unknown => Ok(DecisionWithModel::Unknown),
        }
    }
}

impl Drop for LocalSolver {
    fn drop(&mut self) {
        if let Some(id) = self.child.id() {
            tracing::debug!("Dropping solver instance with PID: {}", id);
        } else {
            tracing::debug!("Dropping solver instance (process already terminated)");
        }
    }
}

/// Starts a cvc5 process (`$CVC5`, default `cvc5` on `PATH`) for each solver.
pub struct LocalSolverFactory;

impl SolverFactory<LocalSolver> for LocalSolverFactory {
    fn new_solver(&self) -> Result<LocalSolver, SolverFactoryError> {
        Ok(LocalSolver::cvc5()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cvc5_answers_sat_and_unsat() {
        crate::cvc5::require_cvc5();
        for (assertion, expected) in [("true", Decision::Sat), ("false", Decision::Unsat)] {
            let mut solver = LocalSolver::cvc5().unwrap();
            solver
                .smtlib_input()
                .write_all(format!("(set-logic ALL)\n(assert {assertion})\n").as_bytes())
                .await
                .unwrap();
            assert_eq!(
                solver.check_sat().await.unwrap(),
                expected,
                "(assert {assertion})"
            );
        }
    }
}
