use std::process::ExitCode;

use slope_graphique::core::capture::{parse_args, parse_export_args, run_capture, run_export};
use slope_graphique::core::i18n::{tr, Key, Lang};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        attach_parent_console();
    }
    let lang = args
        .windows(2)
        .find(|w| w[0] == "--lang")
        .and_then(|w| Lang::from_code(&w[1]))
        .unwrap_or_default();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", tr(lang, Key::CliUsage));
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--export") {
        return match parse_export_args(&args) {
            Ok(Some(e)) => {
                let date = slope_graphique::clock::note_date(e.lang);
                match run_export(&e, &date) {
                    Ok(msg) => {
                        println!("{msg}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                }
            }
            Ok(None) => window(&args, lang),
            Err(e) => {
                eprintln!("{e}");
                eprintln!("{}", tr(lang, Key::CliUsage));
                ExitCode::from(2)
            }
        };
    }
    if !args.iter().any(|a| a == "--capture") {
        return window(&args, lang);
    }
    match parse_args(&args) {
        Ok(Some(capture)) => match run_capture(&capture) {
            Ok(msg) => {
                println!("{msg}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Ok(None) => window(&args, lang),
        Err(e) => {
            eprintln!("{e}");
            eprintln!("{}", tr(lang, Key::CliUsage));
            ExitCode::from(2)
        }
    }
}

#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;

    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

#[cfg(feature = "window")]
fn window(args: &[String], lang: Lang) -> ExitCode {
    use slope_graphique::core::capture::parse_window_args;
    match parse_window_args(args) {
        Ok(w) => match slope_graphique::gui::run(w) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("{e}");
            eprintln!("{}", tr(lang, Key::CliUsage));
            ExitCode::from(2)
        }
    }
}

#[cfg(not(feature = "window"))]
fn window(_args: &[String], lang: Lang) -> ExitCode {
    println!("{}", tr(lang, Key::CliNoWindow));
    println!("{}", tr(lang, Key::CliUsage));
    ExitCode::SUCCESS
}
