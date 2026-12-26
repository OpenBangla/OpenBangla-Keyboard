use std::{env, ffi::OsString, path::PathBuf, process};

use openbangla_keyboard::install::{install, install_trusted, InstallOptions};

const USAGE: &str = "Usage: openbangla-keyboard-install [--prefix /usr] [--trusted-destdir DIR]";

fn main() {
    let (options, trusted_destination) = match parse_args(env::args_os().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => return,
        Err(message) => {
            eprintln!("openbangla-keyboard-install: {message}");
            eprintln!("{USAGE}");
            process::exit(2);
        }
    };

    let result = if trusted_destination {
        install_trusted(&options)
    } else {
        install(&options)
    };
    if let Err(error) = result {
        eprintln!("openbangla-keyboard-install: {error}");
        process::exit(1);
    }
}

fn parse_args(
    args: impl Iterator<Item = OsString>,
) -> Result<Option<(InstallOptions, bool)>, String> {
    let mut prefix = PathBuf::from("/usr");
    let mut destdir = None;
    let mut trusted_destination = false;
    let mut args = args;

    while let Some(argument) = args.next() {
        let Some(option) = argument.to_str() else {
            return Err("arguments must be valid UTF-8".to_owned());
        };
        match option {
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
                return Err(
                    "--destdir is rejected; use --trusted-destdir only with external serialization"
                        .to_owned(),
                );
            }
            "--trusted-destdir" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--trusted-destdir requires a directory".to_owned())?;
                destdir = Some(PathBuf::from(value));
                trusted_destination = true;
            }
            _ if option.starts_with("--prefix=") => {
                prefix = PathBuf::from(&option["--prefix=".len()..]);
            }
            _ if option.starts_with("--destdir=") => {
                return Err(
                    "--destdir is rejected; use --trusted-destdir only with external serialization"
                        .to_owned(),
                );
            }
            _ if option.starts_with("--trusted-destdir=") => {
                destdir = Some(PathBuf::from(&option["--trusted-destdir=".len()..]));
                trusted_destination = true;
            }
            _ => return Err(format!("unrecognized argument: {option}")),
        }
    }

    Ok(Some((
        InstallOptions { prefix, destdir },
        trusted_destination,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn rejects_non_utf8_equals_form_instead_of_lossy_path() {
        let mut argument = OsString::from("--trusted-destdir=");
        argument.push(OsString::from_vec(vec![0xff]));

        let error = parse_args(std::iter::once(argument)).unwrap_err();

        assert!(error.contains("UTF-8"), "{error}");
    }
}
