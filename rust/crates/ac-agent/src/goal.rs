//! ZCode Goal Mode: bounded iterative build -> verify -> fix loop emitting `GoalProgressEvent`.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::time::Duration;

use ac_backend::{CommandSpec, ExecutionBackend, ProcessLimits};
use ac_protocol::v1::{session_event, GoalProgressEvent};
use ac_sandbox::redact_secrets;
use tokio_util::sync::CancellationToken;

use crate::tools_dispatch::EventEmitter;

pub const DEFAULT_GOAL_MAX_ITERATIONS: u32 = 5;
pub const DEFAULT_GOAL_TOKEN_BUDGET: u64 = 250_000;

#[derive(Debug, Clone)]
pub struct GoalConfig {
    pub objective: String,
    pub verification_commands: Vec<String>,
    pub max_iterations: u32,
    pub max_token_budget: u64,
}

impl GoalConfig {
    pub fn normalized(mut self) -> Self {
        if self.max_iterations == 0 {
            self.max_iterations = DEFAULT_GOAL_MAX_ITERATIONS;
        }
        if self.max_token_budget == 0 {
            self.max_token_budget = DEFAULT_GOAL_TOKEN_BUDGET;
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalFinalStatus {
    Succeeded,
    MaxIterationsReached,
    BudgetExceeded,
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct GoalOutcome {
    pub status: GoalFinalStatus,
    pub iterations_run: u32,
    pub tokens_consumed: u64,
    pub last_verification_summary: String,
}

#[derive(Debug, Clone)]
pub struct VerificationReport {
    pub all_passed: bool,
    pub summary: String,
}

pub async fn run_verification_commands(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    commands: &[String],
    cancel: CancellationToken,
) -> VerificationReport {
    if commands.is_empty() {
        return VerificationReport {
            all_passed: true,
            summary: "No verification commands configured.".to_string(),
        };
    }

    let mut sections = Vec::with_capacity(commands.len());
    let mut all_passed = true;

    for cmd in commands {
        if cancel.is_cancelled() {
            return VerificationReport {
                all_passed: false,
                summary: "Verification cancelled.".to_string(),
            };
        }

        let (program, args) = if cfg!(windows) {
            ("cmd".to_string(), vec!["/C".to_string(), cmd.clone()])
        } else {
            ("sh".to_string(), vec!["-c".to_string(), cmd.clone()])
        };

        let spec = CommandSpec {
            program,
            args,
            cwd: workspace_root.to_path_buf(),
            extra_env: BTreeMap::new(),
            timeout: Duration::from_secs(180),
            limits: ProcessLimits::default(),
        };

        match backend.exec_command(spec, cancel.clone()).await {
            Ok(out) => {
                let passed = out.exit_code == 0 && !out.timed_out && !out.cancelled;
                if !passed {
                    all_passed = false;
                }
                let combined = redact_secrets(&format!("{}\n{}", out.stdout, out.stderr));
                let snippet: String = combined.trim().chars().take(1500).collect();
                sections.push(format!(
                    "$ {cmd} -> exit={} {}\n{}",
                    out.exit_code,
                    if passed { "PASS" } else { "FAIL" },
                    snippet
                ));
                if !passed {
                    break;
                }
            }
            Err(e) => {
                all_passed = false;
                sections.push(format!("$ {cmd} -> ERROR: {e}"));
                break;
            }
        }
    }

    VerificationReport {
        all_passed,
        summary: sections.join("\n\n"),
    }
}

/// Runs the ZCode iterative Goal Mode loop bounded by `max_iterations` and `max_token_budget`.
///
/// `run_iteration_turn` receives `(iteration_number, prompt_for_iteration)` and returns
/// `Result<tokens_used_in_iteration, error_string>`.
pub async fn run_goal_loop<F, Fut>(
    turn_id: &str,
    config: GoalConfig,
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    emitter: &EventEmitter,
    cancel: CancellationToken,
    mut run_iteration_turn: F,
) -> GoalOutcome
where
    F: FnMut(u32, String) -> Fut,
    Fut: Future<Output = Result<u64, String>>,
{
    let cfg = config.normalized();
    let mut tokens_consumed = 0u64;
    let mut last_verification = String::new();

    for iter in 1..=cfg.max_iterations {
        if cancel.is_cancelled() {
            emitter.emit(
                turn_id,
                "goal_progress",
                session_event::Detail::GoalProgress(GoalProgressEvent {
                    iteration: iter,
                    max_iterations: cfg.max_iterations,
                    status: "cancelled".to_string(),
                    verification_summary: last_verification.clone(),
                }),
            );
            return GoalOutcome {
                status: GoalFinalStatus::Cancelled,
                iterations_run: iter.saturating_sub(1),
                tokens_consumed,
                last_verification_summary: last_verification,
            };
        }

        if tokens_consumed >= cfg.max_token_budget {
            let msg = format!(
                "Goal token budget exhausted ({tokens_consumed} / {}).",
                cfg.max_token_budget
            );
            emitter.emit(
                turn_id,
                "goal_progress",
                session_event::Detail::GoalProgress(GoalProgressEvent {
                    iteration: iter.saturating_sub(1),
                    max_iterations: cfg.max_iterations,
                    status: "budget_exceeded".to_string(),
                    verification_summary: msg.clone(),
                }),
            );
            return GoalOutcome {
                status: GoalFinalStatus::BudgetExceeded,
                iterations_run: iter.saturating_sub(1),
                tokens_consumed,
                last_verification_summary: msg,
            };
        }

        emitter.emit(
            turn_id,
            "goal_progress",
            session_event::Detail::GoalProgress(GoalProgressEvent {
                iteration: iter,
                max_iterations: cfg.max_iterations,
                status: "running".to_string(),
                verification_summary: if iter == 1 {
                    format!("Starting objective: {}", cfg.objective)
                } else {
                    format!("Fixing failures from iteration {}", iter - 1)
                },
            }),
        );

        let prompt = if iter == 1 {
            format!(
                "Goal Mode (Iteration {iter}/{}):\nObjective: {}\n\
                 Implement the required changes cleanly. After your edits, these verification commands will run:\n{}",
                cfg.max_iterations,
                cfg.objective,
                cfg.verification_commands.join("\n")
            )
        } else {
            format!(
                "Goal Mode (Iteration {iter}/{}):\nObjective: {}\n\
                 Previous verification failed with:\n{}\n\
                 Diagnose the root cause, fix the code, and ensure verification passes.",
                cfg.max_iterations, cfg.objective, last_verification
            )
        };

        let iter_tokens = match run_iteration_turn(iter, prompt).await {
            Ok(t) => t,
            Err(err) => {
                emitter.emit(
                    turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(GoalProgressEvent {
                        iteration: iter,
                        max_iterations: cfg.max_iterations,
                        status: "failed".to_string(),
                        verification_summary: err.clone(),
                    }),
                );
                return GoalOutcome {
                    status: GoalFinalStatus::Failed(err.clone()),
                    iterations_run: iter,
                    tokens_consumed,
                    last_verification_summary: err,
                };
            }
        };
        tokens_consumed = tokens_consumed.saturating_add(iter_tokens);

        let verify = run_verification_commands(
            backend,
            workspace_root,
            &cfg.verification_commands,
            cancel.clone(),
        )
        .await;
        last_verification = verify.summary.clone();

        if verify.all_passed {
            emitter.emit(
                turn_id,
                "goal_progress",
                session_event::Detail::GoalProgress(GoalProgressEvent {
                    iteration: iter,
                    max_iterations: cfg.max_iterations,
                    status: "succeeded".to_string(),
                    verification_summary: last_verification.clone(),
                }),
            );
            return GoalOutcome {
                status: GoalFinalStatus::Succeeded,
                iterations_run: iter,
                tokens_consumed,
                last_verification_summary: last_verification,
            };
        }

        if tokens_consumed >= cfg.max_token_budget {
            emitter.emit(
                turn_id,
                "goal_progress",
                session_event::Detail::GoalProgress(GoalProgressEvent {
                    iteration: iter,
                    max_iterations: cfg.max_iterations,
                    status: "budget_exceeded".to_string(),
                    verification_summary: last_verification.clone(),
                }),
            );
            return GoalOutcome {
                status: GoalFinalStatus::BudgetExceeded,
                iterations_run: iter,
                tokens_consumed,
                last_verification_summary: last_verification,
            };
        }

        let next_status = if iter < cfg.max_iterations {
            "retrying"
        } else {
            "max_iterations_reached"
        };
        emitter.emit(
            turn_id,
            "goal_progress",
            session_event::Detail::GoalProgress(GoalProgressEvent {
                iteration: iter,
                max_iterations: cfg.max_iterations,
                status: next_status.to_string(),
                verification_summary: last_verification.clone(),
            }),
        );
    }

    GoalOutcome {
        status: GoalFinalStatus::MaxIterationsReached,
        iterations_run: cfg.max_iterations,
        tokens_consumed,
        last_verification_summary: last_verification,
    }
}
