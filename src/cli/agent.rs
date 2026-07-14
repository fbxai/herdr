use std::collections::HashMap;

use unicode_width::UnicodeWidthStr;

use crate::api::schema::{
    AgentReadParams, AgentRenameParams, AgentSendParams, AgentStartParams, AgentStatus,
    AgentTarget, EmptyParams, Method, ReadFormat, ReadSource, Request, Subscription,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentListOutput {
    Table,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentInfoOutput {
    Table,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentReadOutput {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentOkOutput {
    Quiet,
    Json,
}

pub(super) fn run_agent_command(args: &[String]) -> std::io::Result<i32> {
    let Some(subcommand) = args.first().map(|arg| arg.as_str()) else {
        print_agent_help();
        return Ok(2);
    };

    match subcommand {
        "list" => agent_list(&args[1..]),
        "get" => agent_get(&args[1..]),
        "read" => agent_read(&args[1..]),
        "send" => agent_send(&args[1..]),
        "rename" => agent_rename(&args[1..]),
        "focus" => agent_focus(&args[1..]),
        "wait" => agent_wait(&args[1..]),
        "attach" => agent_attach(&args[1..]),
        "start" => agent_start(&args[1..]),
        "explain" => agent_explain(&args[1..]),
        "help" | "--help" | "-h" => {
            print_agent_help();
            Ok(0)
        }
        _ => {
            print_agent_help();
            Ok(2)
        }
    }
}

fn agent_explain(args: &[String]) -> std::io::Result<i32> {
    let mut file = None;
    let mut agent = None;
    let mut json = false;
    let mut verbose = false;
    let mut target = None;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--file" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --file");
                    return Ok(2);
                };
                file = Some(value.clone());
                index += 2;
            }
            "--agent" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --agent");
                    return Ok(2);
                };
                agent = Some(value.clone());
                index += 2;
            }
            "--json" => {
                json = true;
                index += 1;
            }
            "--format" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --format");
                    return Ok(2);
                };
                match value.as_str() {
                    "json" => json = true,
                    "text" => json = false,
                    other => {
                        eprintln!("invalid --format: {other} (expected text or json)");
                        return Ok(2);
                    }
                }
                index += 2;
            }
            "--verbose" | "-v" => {
                verbose = true;
                index += 1;
            }
            "help" | "--help" | "-h" => {
                eprintln!("usage: herdr agent explain <target> [--json|--verbose]");
                eprintln!(
                    "usage: herdr agent explain --file PATH --agent LABEL [--json|--verbose]"
                );
                super::print_session_targeting_help();
                return Ok(0);
            }
            value if value.starts_with('-') => {
                eprintln!("unknown option: {value}");
                return Ok(2);
            }
            value => {
                if target.is_some() {
                    eprintln!("usage: herdr agent explain <target> [--json]");
                    return Ok(2);
                }
                target = Some(value.to_string());
                index += 1;
            }
        }
    }

    let explain = if let Some(path) = file {
        if target.is_some() {
            eprintln!("usage: herdr agent explain --file PATH --agent LABEL [--json]");
            return Ok(2);
        }
        let Some(agent_label) = agent else {
            eprintln!("herdr agent explain --file requires --agent LABEL");
            return Ok(2);
        };
        let content = std::fs::read_to_string(path)?;
        crate::detect::manifest::explain_to_json_value(&crate::detect::manifest::explain_for_label(
            &agent_label,
            &content,
        ))
    } else {
        let Some(target) = target else {
            eprintln!("usage: herdr agent explain <target> [--json]");
            eprintln!("usage: herdr agent explain --file PATH --agent LABEL [--json]");
            return Ok(2);
        };
        if agent.is_some() {
            eprintln!("--agent is only valid with --file");
            return Ok(2);
        }

        let response = super::send_request(&Request {
            id: "cli:agent:explain".into(),
            method: Method::AgentExplain(AgentTarget {
                target: target.to_owned(),
            }),
        })?;
        if response.get("error").is_some() {
            eprintln!("{}", serde_json::to_string(&response).unwrap());
            return Ok(1);
        }
        response["result"]["explain"].clone()
    };

    if json {
        println!("{explain}");
    } else {
        print_agent_explain_text(&explain, verbose);
    }
    Ok(0)
}

fn print_agent_explain_text(explain: &serde_json::Value, verbose: bool) {
    println!("agent: {}", explain["agent"].as_str().unwrap_or("unknown"));
    println!("state: {}", explain["state"].as_str().unwrap_or("unknown"));
    println!(
        "manifest: {} {}",
        explain["manifest_source"].as_str().unwrap_or("none"),
        explain["manifest_version"].as_str().unwrap_or("unknown")
    );
    if let Some(rule) = explain["matched_rule"].as_object() {
        let rule_id = rule
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("-");
        println!(
            "rule: {} (region={} priority={})",
            rule_id,
            rule.get("region")
                .and_then(|value| value.as_str())
                .unwrap_or("-"),
            rule.get("priority")
                .and_then(|value| value.as_i64())
                .unwrap_or(0),
        );
        if let Some(preview) = matched_rule_region_preview(explain, rule_id) {
            println!("evidence: {preview:?}");
        }
    } else {
        println!("rule: none");
    }
    if let Some(reason) = explain["fallback_reason"].as_str() {
        println!("fallback_reason: {reason}");
    }
    if let Some(reason) = explain["screen_detection_skip_reason"].as_str() {
        println!("screen_detection_skip_reason: {reason}");
    }
    if let Some(reason) = explain["skipped_update_reason"].as_str() {
        println!("skipped_update_reason: {reason}");
    }
    if let Some(warning) = explain["warning"].as_str() {
        println!("warning: {warning}");
    }

    if !verbose {
        return;
    }

    println!(
        "visible: idle={} blocker={} working={}",
        explain["visible_idle"].as_bool().unwrap_or(false),
        explain["visible_blocker"].as_bool().unwrap_or(false),
        explain["visible_working"].as_bool().unwrap_or(false)
    );
    println!(
        "cached_remote_version: {}",
        explain["cached_remote_version"].as_str().unwrap_or("none")
    );
    println!(
        "local_override_shadowing_remote: {}",
        explain["local_override_shadowing_remote"]
            .as_bool()
            .unwrap_or(false)
    );
    if let Some(status) = explain["remote_update_status"].as_str() {
        println!("remote_update_status: {status}");
    }
    if let Some(error) = explain["remote_update_error"].as_str() {
        println!("remote_update_error: {error}");
    }
    if let Some(evaluated_rules) = explain["evaluated_rules"]
        .as_array()
        .filter(|rules| !rules.is_empty())
    {
        println!("evaluated_rules:");
        for rule in evaluated_rules {
            println!(
                "  {} {} priority={} region={} state={}",
                if rule["matched"].as_bool().unwrap_or(false) {
                    "✓"
                } else {
                    "✗"
                },
                rule["id"].as_str().unwrap_or("-"),
                rule["priority"].as_i64().unwrap_or(0),
                rule["region"].as_str().unwrap_or("-"),
                rule["state"].as_str().unwrap_or("unknown")
            );
            let evidence = &rule["evidence"];
            println!(
                "    matchers: contains={:?} regex={:?} line_regex={:?} all={} any={} not={}",
                evidence["contains"],
                evidence["regex"],
                evidence["line_regex"],
                evidence["all_count"].as_u64().unwrap_or(0),
                evidence["any_count"].as_u64().unwrap_or(0),
                evidence["not_count"].as_u64().unwrap_or(0)
            );
            println!(
                "    region: bytes={} preview={:?}",
                evidence["region_bytes"].as_u64().unwrap_or(0),
                evidence["region_preview"].as_str().unwrap_or("")
            );
        }
    }
}

fn matched_rule_region_preview<'a>(
    explain: &'a serde_json::Value,
    rule_id: &str,
) -> Option<&'a str> {
    explain["evaluated_rules"]
        .as_array()?
        .iter()
        .find(|rule| rule["id"].as_str() == Some(rule_id))?["evidence"]["region_preview"]
        .as_str()
        .filter(|preview| !preview.is_empty())
}

fn agent_start(args: &[String]) -> std::io::Result<i32> {
    let Some(name) = args.first() else {
        eprintln!("usage: herdr agent start <name> [--cwd PATH] [--workspace ID] [--tab ID] [--split right|down] [--env KEY=VALUE] [--focus|--no-focus] [--output table|json] -- <argv...>");
        return Ok(2);
    };

    let Some(separator) = args.iter().position(|arg| arg == "--") else {
        eprintln!("usage: herdr agent start <name> [--cwd PATH] [--workspace ID] [--tab ID] [--split right|down] [--env KEY=VALUE] [--focus|--no-focus] [--output table|json] -- <argv...>");
        return Ok(2);
    };
    if separator == args.len() - 1 {
        eprintln!("agent start requires argv after --");
        return Ok(2);
    }

    let mut cwd = None;
    let mut workspace_id = None;
    let mut tab_id = None;
    let mut split = None;
    let mut focus = false;
    let mut env = HashMap::new();
    let mut output = AgentInfoOutput::Table;

    let mut index = 1;
    while index < separator {
        match args[index].as_str() {
            "--cwd" => {
                let Some(value) = args.get(index + 1).filter(|_| index + 1 < separator) else {
                    eprintln!("missing value for --cwd");
                    return Ok(2);
                };
                cwd = Some(value.clone());
                index += 2;
            }
            "--workspace" => {
                let Some(value) = args.get(index + 1).filter(|_| index + 1 < separator) else {
                    eprintln!("missing value for --workspace");
                    return Ok(2);
                };
                workspace_id = Some(super::normalize_workspace_id(value));
                index += 2;
            }
            "--tab" => {
                let Some(value) = args.get(index + 1).filter(|_| index + 1 < separator) else {
                    eprintln!("missing value for --tab");
                    return Ok(2);
                };
                tab_id = Some(super::normalize_tab_id(value));
                index += 2;
            }
            "--split" => {
                let Some(value) = args.get(index + 1).filter(|_| index + 1 < separator) else {
                    eprintln!("missing value for --split");
                    return Ok(2);
                };
                split = Some(super::parse_split_direction(value)?);
                index += 2;
            }
            "--focus" => {
                focus = true;
                index += 1;
            }
            "--no-focus" => {
                focus = false;
                index += 1;
            }
            "--env" => {
                let Some(value) = args.get(index + 1).filter(|_| index + 1 < separator) else {
                    eprintln!("missing value for --env");
                    return Ok(2);
                };
                let (key, value) = match super::parse_env_assignment(value) {
                    Ok(pair) => pair,
                    Err(err) => {
                        eprintln!("{err}");
                        return Ok(2);
                    }
                };
                env.insert(key, value);
                index += 2;
            }
            "--output" => {
                let Some(value) = args.get(index + 1).filter(|_| index + 1 < separator) else {
                    eprintln!("missing value for --output");
                    return Ok(2);
                };
                output = match parse_agent_info_output(value) {
                    Ok(output) => output,
                    Err(message) => {
                        eprintln!("{message}");
                        return Ok(2);
                    }
                };
                index += 2;
            }
            other => {
                eprintln!("unknown option: {other}");
                return Ok(2);
            }
        }
    }

    let response = super::send_request(&Request {
        id: "cli:agent:start".into(),
        method: Method::AgentStart(AgentStartParams {
            name: name.clone(),
            cwd,
            workspace_id,
            tab_id,
            split,
            focus,
            argv: args[separator + 1..].to_vec(),
            env,
        }),
    })?;
    print_agent_info_response(&response, "agent start failed", output)
}

fn agent_list(args: &[String]) -> std::io::Result<i32> {
    let output = match parse_agent_list_output(args) {
        Ok(output) => output,
        Err(code) => return Ok(code),
    };

    let response = super::send_request(&Request {
        id: "cli:agent:list".into(),
        method: Method::AgentList(EmptyParams::default()),
    })?;
    if matches!(output, AgentListOutput::Json) {
        return super::print_response(&response);
    }
    print_agent_list_table_response(&response)
}

fn agent_get(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = args.first() else {
        eprintln!("usage: herdr agent get <target> [--output table|json]");
        return Ok(2);
    };
    let output = match parse_agent_info_output_args(
        &args[1..],
        "usage: herdr agent get <target> [--output table|json]",
    ) {
        Ok(output) => output,
        Err(code) => return Ok(code),
    };

    let response = super::send_request(&Request {
        id: "cli:agent:get".into(),
        method: Method::AgentGet(AgentTarget {
            target: target.clone(),
        }),
    })?;
    print_agent_info_response(&response, "agent get failed", output)
}

fn agent_focus(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = args.first() else {
        eprintln!("usage: herdr agent focus <target> [--output table|json]");
        return Ok(2);
    };
    let output = match parse_agent_info_output_args(
        &args[1..],
        "usage: herdr agent focus <target> [--output table|json]",
    ) {
        Ok(output) => output,
        Err(code) => return Ok(code),
    };

    let response = super::send_request(&Request {
        id: "cli:agent:focus".into(),
        method: Method::AgentFocus(AgentTarget {
            target: target.clone(),
        }),
    })?;
    print_agent_info_response(&response, "agent focus failed", output)
}

fn agent_attach(args: &[String]) -> std::io::Result<i32> {
    let (target, takeover) =
        match super::parse_attach_target(args, "usage: herdr agent attach <target> [--takeover]") {
            Ok(parsed) => parsed,
            Err(code) => return Ok(code),
        };

    let response = resolve_agent_target(&target, "cli:agent:attach:resolve")?;
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(&response).unwrap());
        return Ok(1);
    }
    let Some(terminal_id) = response["result"]["agent"]["terminal_id"].as_str() else {
        eprintln!("agent attach failed: response did not include terminal_id");
        return Ok(1);
    };
    crate::client::run_terminal_attach(terminal_id.to_owned(), takeover)?;
    Ok(0)
}

fn agent_wait(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = args.first() else {
        eprintln!("usage: herdr agent wait <target> --status <idle|working|blocked|unknown> [--timeout MS]");
        return Ok(2);
    };

    let mut timeout_ms = None;
    let mut desired_status = None;

    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--status" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --status");
                    return Ok(2);
                };
                desired_status = Some(parse_agent_wait_status(value)?);
                index += 2;
            }
            "--timeout" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --timeout");
                    return Ok(2);
                };
                timeout_ms = Some(super::parse_u64_flag("--timeout", value)?);
                index += 2;
            }
            "help" | "--help" | "-h" => {
                eprintln!("usage: herdr agent wait <target> --status <idle|working|blocked|unknown> [--timeout MS]");
                super::print_session_targeting_help();
                return Ok(0);
            }
            other => {
                eprintln!("unknown option: {other}");
                return Ok(2);
            }
        }
    }

    let Some(agent_status) = desired_status else {
        eprintln!("missing required --status");
        return Ok(2);
    };

    let response = resolve_agent_target(target, "cli:agent:wait:resolve")?;
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(&response).unwrap());
        return Ok(1);
    }
    if response["result"]["agent"]["agent_status"]
        .as_str()
        .is_some_and(|current| agent_wait_status_satisfied(agent_status, current))
    {
        println!("{}", serde_json::to_string(&response).unwrap());
        return Ok(0);
    }

    let Some(pane_id) = response["result"]["agent"]["pane_id"].as_str() else {
        eprintln!("agent wait failed: response did not include pane_id");
        return Ok(1);
    };

    let subscriptions = if agent_status == AgentStatus::Idle {
        vec![
            Subscription::PaneAgentStatusChanged {
                pane_id: pane_id.to_owned(),
                agent_status: Some(AgentStatus::Idle),
            },
            Subscription::PaneAgentStatusChanged {
                pane_id: pane_id.to_owned(),
                agent_status: Some(AgentStatus::Done),
            },
        ]
    } else {
        vec![Subscription::PaneAgentStatusChanged {
            pane_id: pane_id.to_owned(),
            agent_status: Some(agent_status),
        }]
    };

    super::wait_for_agent_change(
        Request {
            id: "cli:agent:wait".into(),
            method: Method::EventsSubscribe(crate::api::schema::EventsSubscribeParams {
                subscriptions,
            }),
        },
        timeout_ms,
        "timed out waiting for agent status change",
    )
}

fn resolve_agent_target(target: &str, request_id: &str) -> std::io::Result<serde_json::Value> {
    super::send_request(&Request {
        id: request_id.into(),
        method: Method::AgentGet(AgentTarget {
            target: target.to_owned(),
        }),
    })
}

fn agent_rename(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = args.first() else {
        eprintln!("usage: herdr agent rename <target> <name>|--clear [--output table|json]");
        return Ok(2);
    };
    if args.len() < 2 {
        eprintln!("usage: herdr agent rename <target> <name>|--clear [--output table|json]");
        return Ok(2);
    }
    let (name, output) = match parse_agent_rename_args(&args[1..]) {
        Ok(parsed) => parsed,
        Err(code) => return Ok(code),
    };

    let response = super::send_request(&Request {
        id: "cli:agent:rename".into(),
        method: Method::AgentRename(AgentRenameParams {
            target: target.clone(),
            name,
        }),
    })?;
    print_agent_info_response(&response, "agent rename failed", output)
}

fn agent_send(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = args.first() else {
        eprintln!("usage: herdr agent send <target> <text> [--output json]");
        return Ok(2);
    };
    let (text, output) = match parse_agent_send_args(&args[1..]) {
        Ok(parsed) => parsed,
        Err(code) => return Ok(code),
    };

    let response = super::send_request(&Request {
        id: "cli:agent:send".into(),
        method: Method::AgentSend(AgentSendParams {
            target: target.clone(),
            text,
        }),
    })?;
    if matches!(output, AgentOkOutput::Json) {
        return super::print_response(&response);
    }
    print_ok_response(&response)
}

fn agent_read(args: &[String]) -> std::io::Result<i32> {
    let Some(target) = args.first() else {
        eprintln!("usage: herdr agent read <target> [--source visible|recent|recent-unwrapped] [--lines N] [--format text|ansi] [--ansi] [--output text|json]");
        return Ok(2);
    };

    let mut source = ReadSource::Recent;
    let mut lines = None;
    let mut format = ReadFormat::Text;
    let mut strip_ansi = true;
    let mut output = AgentReadOutput::Text;

    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--source" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --source");
                    return Ok(2);
                };
                source = super::parse_read_source(value)?;
                index += 2;
            }
            "--lines" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --lines");
                    return Ok(2);
                };
                lines = Some(super::parse_u32_flag("--lines", value)?);
                index += 2;
            }
            "--format" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --format");
                    return Ok(2);
                };
                format = super::parse_read_format(value)?;
                strip_ansi = !matches!(format, ReadFormat::Ansi);
                index += 2;
            }
            "--ansi" => {
                format = ReadFormat::Ansi;
                strip_ansi = false;
                index += 1;
            }
            "--output" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --output");
                    return Ok(2);
                };
                output = match parse_agent_read_output(value) {
                    Ok(output) => output,
                    Err(message) => {
                        eprintln!("{message}");
                        return Ok(2);
                    }
                };
                index += 2;
            }
            other => {
                eprintln!("unknown option: {other}");
                return Ok(2);
            }
        }
    }

    let response = super::send_request(&Request {
        id: "cli:agent:read".into(),
        method: Method::AgentRead(AgentReadParams {
            target: target.clone(),
            source,
            lines,
            format,
            strip_ansi,
        }),
    })?;
    if matches!(output, AgentReadOutput::Json) {
        return super::print_response(&response);
    }
    print_agent_read_text_response(&response)
}

fn agent_wait_status_satisfied(desired: AgentStatus, current: &str) -> bool {
    match desired {
        AgentStatus::Idle => matches!(current, "idle" | "done"),
        AgentStatus::Working => current == "working",
        AgentStatus::Blocked => current == "blocked",
        AgentStatus::Unknown => current == "unknown",
        AgentStatus::Done => false,
    }
}

fn parse_agent_wait_status(value: &str) -> std::io::Result<AgentStatus> {
    match value {
        "idle" => Ok(AgentStatus::Idle),
        "working" => Ok(AgentStatus::Working),
        "blocked" => Ok(AgentStatus::Blocked),
        "unknown" => Ok(AgentStatus::Unknown),
        "done" => Err(std::io::Error::other(
            "done is a UI attention state; use idle for CLI agent completion waits",
        )),
        _ => Err(std::io::Error::other(format!(
            "invalid agent status: {value} (expected idle, working, blocked, or unknown)"
        ))),
    }
}

fn print_agent_help() {
    eprintln!("herdr agent commands:");
    eprintln!("  herdr agent list [--output table|json]");
    eprintln!("  herdr agent get <target> [--output table|json]");
    eprintln!("  herdr agent read <target> [--source visible|recent|recent-unwrapped] [--lines N] [--format text|ansi] [--ansi] [--output text|json]");
    eprintln!("  herdr agent send <target> <text> [--output json]");
    eprintln!("  herdr agent rename <target> <name>|--clear [--output table|json]");
    eprintln!("  herdr agent focus <target> [--output table|json]");
    eprintln!("  herdr agent wait <target> --status <idle|working|blocked|unknown> [--timeout MS]");
    eprintln!("  herdr agent attach <target> [--takeover]");
    eprintln!("  herdr agent start <name> [--cwd PATH] [--workspace ID] [--tab ID] [--split right|down] [--env KEY=VALUE] [--focus|--no-focus] [--output table|json] -- <argv...>");
    eprintln!("  herdr agent explain <target> [--json]");
    eprintln!("  herdr agent explain --file PATH --agent LABEL [--json]");
    eprintln!("  targets accept terminal ids, unique agent names, detected/reported agent labels, and legacy pane ids");
    eprintln!(
        "  agent send writes literal text; use pane run when you want command text plus Enter"
    );
    super::print_session_targeting_help();
}

fn parse_agent_list_output(args: &[String]) -> Result<AgentListOutput, i32> {
    let mut output = AgentListOutput::Table;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--output" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --output");
                    return Err(2);
                };
                output = match value.as_str() {
                    "table" => AgentListOutput::Table,
                    "json" => AgentListOutput::Json,
                    other => {
                        eprintln!("invalid --output: {other} (expected table or json)");
                        return Err(2);
                    }
                };
                index += 2;
            }
            "help" | "--help" | "-h" => {
                eprintln!("usage: herdr agent list [--output table|json]");
                super::print_session_targeting_help();
                return Err(0);
            }
            value if value.starts_with('-') => {
                eprintln!("unknown option: {value}");
                return Err(2);
            }
            _ => {
                eprintln!("usage: herdr agent list [--output table|json]");
                return Err(2);
            }
        }
    }
    Ok(output)
}

fn parse_agent_info_output(value: &str) -> Result<AgentInfoOutput, String> {
    match value {
        "table" => Ok(AgentInfoOutput::Table),
        "json" => Ok(AgentInfoOutput::Json),
        other => Err(format!(
            "invalid --output: {other} (expected table or json)"
        )),
    }
}

fn parse_agent_info_output_args(args: &[String], usage: &str) -> Result<AgentInfoOutput, i32> {
    let mut output = AgentInfoOutput::Table;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--output" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --output");
                    return Err(2);
                };
                output = match parse_agent_info_output(value) {
                    Ok(output) => output,
                    Err(message) => {
                        eprintln!("{message}");
                        return Err(2);
                    }
                };
                index += 2;
            }
            "help" | "--help" | "-h" => {
                eprintln!("{usage}");
                super::print_session_targeting_help();
                return Err(0);
            }
            value if value.starts_with('-') => {
                eprintln!("unknown option: {value}");
                return Err(2);
            }
            _ => {
                eprintln!("{usage}");
                return Err(2);
            }
        }
    }
    Ok(output)
}

fn parse_agent_read_output(value: &str) -> Result<AgentReadOutput, String> {
    match value {
        "text" => Ok(AgentReadOutput::Text),
        "json" => Ok(AgentReadOutput::Json),
        other => Err(format!("invalid --output: {other} (expected text or json)")),
    }
}

fn parse_agent_ok_output(value: &str) -> Result<AgentOkOutput, String> {
    match value {
        "json" => Ok(AgentOkOutput::Json),
        other => Err(format!("invalid --output: {other} (expected json)")),
    }
}

fn parse_agent_rename_args(args: &[String]) -> Result<(Option<String>, AgentInfoOutput), i32> {
    let mut output = AgentInfoOutput::Table;
    let mut clear = false;
    let mut name_parts = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--output" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --output");
                    return Err(2);
                };
                output = match parse_agent_info_output(value) {
                    Ok(output) => output,
                    Err(message) => {
                        eprintln!("{message}");
                        return Err(2);
                    }
                };
                index += 2;
            }
            "--clear" => {
                clear = true;
                index += 1;
            }
            value => {
                name_parts.push(value.to_string());
                index += 1;
            }
        }
    }

    if clear && !name_parts.is_empty() {
        eprintln!("usage: herdr agent rename <target> <name>|--clear [--output table|json]");
        return Err(2);
    }
    if clear {
        return Ok((None, output));
    }
    if name_parts.is_empty() {
        eprintln!("usage: herdr agent rename <target> <name>|--clear [--output table|json]");
        return Err(2);
    }
    Ok((Some(name_parts.join(" ")), output))
}

fn parse_agent_send_args(args: &[String]) -> Result<(String, AgentOkOutput), i32> {
    let mut output = AgentOkOutput::Quiet;
    let mut text_parts = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--output" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --output");
                    return Err(2);
                };
                output = match parse_agent_ok_output(value) {
                    Ok(output) => output,
                    Err(message) => {
                        eprintln!("{message}");
                        return Err(2);
                    }
                };
                index += 2;
            }
            value => {
                text_parts.push(value.to_string());
                index += 1;
            }
        }
    }

    if text_parts.is_empty() {
        eprintln!("usage: herdr agent send <target> <text> [--output json]");
        return Err(2);
    }
    Ok((text_parts.join(" "), output))
}

fn print_agent_info_response(
    response: &serde_json::Value,
    missing_message: &str,
    output: AgentInfoOutput,
) -> std::io::Result<i32> {
    if matches!(output, AgentInfoOutput::Json) {
        return super::print_response(response);
    }
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(response).unwrap());
        return Ok(1);
    }

    let agent = &response["result"]["agent"];
    if !agent.is_object() {
        eprintln!("{missing_message}: response did not include agent");
        return Ok(1);
    }
    println!("{}", format_agent_list_table(std::slice::from_ref(agent)));
    Ok(0)
}

fn print_agent_read_text_response(response: &serde_json::Value) -> std::io::Result<i32> {
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(response).unwrap());
        return Ok(1);
    }

    let Some(text) = response["result"]["read"]["text"].as_str() else {
        eprintln!("agent read failed: response did not include text");
        return Ok(1);
    };
    print!("{text}");
    Ok(0)
}

fn print_ok_response(response: &serde_json::Value) -> std::io::Result<i32> {
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(response).unwrap());
        return Ok(1);
    }
    Ok(0)
}

fn print_agent_list_table_response(response: &serde_json::Value) -> std::io::Result<i32> {
    if response.get("error").is_some() {
        eprintln!("{}", serde_json::to_string(response).unwrap());
        return Ok(1);
    }

    let Some(agents) = response["result"]["agents"].as_array() else {
        eprintln!("agent list failed: response did not include agents");
        return Ok(1);
    };
    println!("{}", format_agent_list_table(agents));
    Ok(0)
}

fn format_agent_list_table(agents: &[serde_json::Value]) -> String {
    let headers = ["NAME", "AGENT", "STATUS", "PANE", "TAB", "WORKSPACE", "CWD"];
    let rows = agents.iter().map(agent_list_table_row).collect::<Vec<_>>();
    let mut widths = headers.map(|header| header.width());
    for row in &rows {
        for (index, cell) in row.iter().enumerate() {
            widths[index] = widths[index].max(cell.width());
        }
    }

    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(format_agent_list_table_line(&headers, &widths));
    for row in rows {
        lines.push(format_agent_list_table_line(&row, &widths));
    }
    lines.join("\n")
}

fn agent_list_table_row(agent: &serde_json::Value) -> [String; 7] {
    [
        agent_list_cell(agent["name"].as_str()),
        agent_list_cell(
            agent["display_agent"]
                .as_str()
                .or_else(|| agent["agent"].as_str()),
        ),
        agent_list_cell(agent["agent_status"].as_str()),
        agent_list_cell(agent["pane_id"].as_str()),
        agent_list_cell(agent["tab_id"].as_str()),
        agent_list_cell(agent["workspace_id"].as_str()),
        agent_list_cell(
            agent["foreground_cwd"]
                .as_str()
                .or_else(|| agent["cwd"].as_str()),
        ),
    ]
}

fn agent_list_cell(value: Option<&str>) -> String {
    value
        .filter(|value| !value.is_empty())
        .unwrap_or("-")
        .to_string()
}

fn format_agent_list_table_line<const N: usize>(
    cells: &[impl AsRef<str>; N],
    widths: &[usize; N],
) -> String {
    let mut line = String::new();
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            line.push_str("  ");
        }
        let cell = cell.as_ref();
        line.push_str(cell);
        if index + 1 < cells.len() {
            line.push_str(&" ".repeat(widths[index].saturating_sub(cell.width())));
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn agent_list_output_defaults_to_table() {
        assert_eq!(
            parse_agent_list_output(&[]).unwrap(),
            AgentListOutput::Table
        );
        assert_eq!(
            parse_agent_list_output(&["--output".into(), "table".into()]).unwrap(),
            AgentListOutput::Table
        );
        assert_eq!(
            parse_agent_list_output(&["--output".into(), "json".into()]).unwrap(),
            AgentListOutput::Json
        );
    }

    #[test]
    fn agent_info_output_defaults_to_table() {
        assert_eq!(
            parse_agent_info_output_args(
                &[],
                "usage: herdr agent get <target> [--output table|json]"
            )
            .unwrap(),
            AgentInfoOutput::Table
        );
        assert_eq!(
            parse_agent_info_output_args(
                &["--output".into(), "json".into()],
                "usage: herdr agent get <target> [--output table|json]"
            )
            .unwrap(),
            AgentInfoOutput::Json
        );
    }

    #[test]
    fn agent_rename_args_parse_name_clear_and_output() {
        assert_eq!(
            parse_agent_rename_args(&["reviewer".into(), "--output".into(), "json".into()])
                .unwrap(),
            (Some("reviewer".into()), AgentInfoOutput::Json)
        );
        assert_eq!(
            parse_agent_rename_args(&["--clear".into()]).unwrap(),
            (None, AgentInfoOutput::Table)
        );
        assert_eq!(
            parse_agent_rename_args(&["--clear".into(), "--output".into(), "json".into()]).unwrap(),
            (None, AgentInfoOutput::Json)
        );
        assert_eq!(
            parse_agent_rename_args(&["help".into()]).unwrap(),
            (Some("help".into()), AgentInfoOutput::Table)
        );
    }

    #[test]
    fn agent_send_args_default_quiet_with_json_option() {
        assert_eq!(
            parse_agent_send_args(&["hello".into(), "there".into()]).unwrap(),
            ("hello there".into(), AgentOkOutput::Quiet)
        );
        assert_eq!(
            parse_agent_send_args(&["hello".into(), "--output".into(), "json".into()]).unwrap(),
            ("hello".into(), AgentOkOutput::Json)
        );
        assert_eq!(
            parse_agent_send_args(&["help".into()]).unwrap(),
            ("help".into(), AgentOkOutput::Quiet)
        );
    }

    #[test]
    fn agent_list_table_uses_display_and_foreground_fields() {
        let agents = vec![
            json!({
                "name": "api",
                "agent": "codex",
                "agent_status": "working",
                "pane_id": "w1:p1",
                "tab_id": "w1:t1",
                "workspace_id": "w1",
                "cwd": "/repo",
            }),
            json!({
                "agent": "claude",
                "display_agent": "Claude auth",
                "agent_status": "done",
                "pane_id": "w2:p1",
                "tab_id": "w2:t1",
                "workspace_id": "w2",
                "cwd": "/repo/saved",
                "foreground_cwd": "/repo/live",
            }),
        ];

        let table = format_agent_list_table(&agents);

        assert!(table.starts_with("NAME"));
        assert!(table.contains("api"));
        assert!(table.contains("codex"));
        assert!(table.contains("Claude auth"));
        assert!(table.contains("/repo/live"));
        assert!(!table.contains("/repo/saved"));
    }

    #[test]
    fn agent_list_table_renders_empty_cells_as_dashes() {
        let agents = vec![json!({
            "agent_status": "unknown",
            "pane_id": "w1:p1",
            "tab_id": "w1:t1",
            "workspace_id": "w1",
        })];

        let table = format_agent_list_table(&agents);

        assert!(table.contains("-"));
        assert!(table.contains("unknown"));
    }
}
