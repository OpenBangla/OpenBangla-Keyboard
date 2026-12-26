use std::{env, ffi::OsString, path::PathBuf, process};

use openbangla_keyboard::install::{install, InstallOptions};

const USAGE: &str = "Usage: openbangla-keyboard-install [--prefix /usr] [--destdir DIR]";

fn main() {
    let options = match parse_args(env::args_os().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => return,
        Err(message) => {
            eprintln!("openbangla-keyboard-install: {message}");
            eprintln!("{USAGE}");
            process::exit(2);
        }
    };

    if let Err(error) = install(&options) {
        eprintln!("openbangla-keyboard-install: {error}");
        process::exit(1);
    }
}

fn parse_args(args: impl Iterator<Item = OsString>) -> Result<Option<InstallOptions>, String> {
    let mut prefix = PathBuf::from("/usr");
    let mut destdir = None;
    let mut args = args;

    while let Some(argument) = args.next() {
        let option = argument.to_string_lossy();
        match option.as_ref() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "--prefix" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--prefix requires a directory".to_owned())?;
                prefix = PathBuf::from(value);
            }
            "--destdir" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--destdir requires a directory".to_owned())?;
                destdir = Some(PathBuf::from(value));
            }
            _ if option.starts_with("--prefix=") => {
                prefix = PathBuf::from(&option["--prefix=".len()..]);
            }
            _ if option.starts_with("--destdir=") => {
                destdir = Some(PathBuf::from(&option["--destdir=".len()..]));
            }
            _ => return Err(format!("unrecognized argument: {option}")),
        }
    }

    Ok(Some(InstallOptions { prefix, destdir }))
}
